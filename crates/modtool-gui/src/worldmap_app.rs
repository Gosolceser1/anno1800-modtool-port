//! Native World Map / Sessions editor (`WORLDMAPPER`, inventory form F60,
//! AutoIt source 76844–77468).
//!
//! The native runtime creates the generated `form_data_extra::form("F60")`
//! form (1594×858, title "World Map", 47 control specs, 4 ListViews, 1 popup
//! menu `$MSESSIONCONTEXT`, 10 skipped runtime `ListViewItem` rows) and drives
//! the already-ported `modtool_features::worldmap` controller
//! ([`WorldMapEditor`]).
//!
//! # 1:1 mapping to the AutoIt loop
//!
//! * **Open** (`76844–76971`): `WorldMapEditor::open` copies the bundled
//!   `res/Sessions/[Sessions] ModTool` template when the session mod is
//!   missing, snapshots `.last` backups, converts `world_map_01.fc` to
//!   `world_map_01.xml` in-process (FileDBReader `fctohex` equivalent), writes
//!   `modtool.tag`, reads `assets.xml`/texts and parses the model. The app
//!   fills both session lists (`$WMFLAGS1` known sessions, `$WMFLAGS2` "other"
//!   sessions), loads the Crown Falls flag from the asset, creates the static
//!   map-flag slots and populates `$CONNECTS`/`$WMLIST`.
//! * **Session list click** (`77173–77209`): `$WMFLAGS` (known or other list,
//!   follows `$BTFLAGSTOGGLE`) → `WorldMapEditor::select_session` → refresh
//!   `$CONNECTS`, clear the route list, update the delete/rename button icons
//!   (`bt_delete.bmp`/`bt_delete_d.bmp`, `bt_rename.bmp`/`bt_rename_d.bmp`) and
//!   the selected map flag.
//! * **Route list click** (`77132–77166`): `$CONNECTS` row (columns 1/3) →
//!   `WorldMapEditor::select_connection` (in-process `AssetFix -l` +
//!   `$G_REDUCE_SPLINES` reduction) → `$WMLIST` rows and `$BTCLEAR` enabled.
//! * **Route editing**: `$BTREDUCE` → `reduce_route`; `$BTDELETE` →
//!   `delete_route_points`; `$BTCLEAR` → `clear_route`; `$BTSAVE` /
//!   `$BTSAVEQUIET` → `save_route` (in-process `AssetFix -s`; the backend fix
//!   creates a missing reverse spline instead of crashing); selecting a
//!   `$WMLIST` row sets the selected waypoint marker.
//! * **Context menu** (`77053–77091`): right click inside the map picture sets
//!   `$ADDX/$ADDY` (picture-relative), hit-tests the visible flag buttons and
//!   selects the matching session, then opens `$MSESSIONCONTEXT`
//!   (`$M_BM_ADDMODERATE`, `$M_BM_ADDCOLONY`, `$M_BM_ADDARCTIC`,
//!   `$M_BM_ADDAFRICA` disabled, `$M_BM_DELETE`, `$M_BM_RENAME`) with the four
//!   32×32 region flag bitmaps from `LOADGLOBALIMAGES` (`$ICO_FLAG0..3`,
//!   `SESSIONMENUS` 76775–76781, `SCALEFILETOHBITMAP` 43330–43352) applied
//!   through `NativeForm::show_menu_var_with_bitmaps` (`SetMenuItemBitmaps`;
//!   the handles are cleared and deleted after the popup closes).
//! * **Add / rename / delete / reset**: `WorldMapEditor::add_session` (GUID
//!   allocation through `GuidRegistry`, registered `--creator` range when
//!   configured, in-process `AssetFix -w` + `CREATESESSION`), `rename_session`,
//!   `delete_session` (in-process `AssetFix -d` + `REMOVESESSION`),
//!   `reset_all_custom_sessions` (`$BTRESET`).
//! * **Toggles**: `$WMAUTOBACK` (`auto_reverse`), `$AUTOSAVE`, `$WMSHOWALL`
//!   (`show_all`), `$BTFLAGSTOGGLE` (`show_other` + `$WMFLAGS1`/`$WMFLAGS2` +
//!   expedition marker), `$WMREPLACETRELAWNEY`
//!   (`set_replace_trelawney`), `$DETECTEMPTY` (`connections(true)`).
//! * **Close/Save** (`77405–77457`): `$BTCLOSE`/window close discards
//!   (restoring `.fc.last`/`assets.xml.last`/texts/session files through
//!   `WorldMapEditor::close(false)` after confirmation when `$CHANGED`),
//!   `$BTSAVECLOSE` writes `world_map_01.fc` via `close(true)`. F10/Ctrl+S
//!   converts the working XML to `.fc` and exports the session mod's
//!   `assets.xml` ModOps XML (validated with `packaging::validate_export_modops`;
//!   `--auto-save` bypasses the Save-As dialog and confirmation box).
//! * **Keys/menus**: F1–F6 switch editors, F7 rebuilds the form in the other
//!   language preserving the session/route/selection state, F8 opens the
//!   native FILTERXML search (its search result selects a matching session,
//!   hands a GUID whose `_tAll` template belongs to a main editor over through
//!   `app::request_load_guid` + editor switch, or reports an honest notice;
//!   `FilterXmlResult::ImportObject` runs the import
//!   picker), F9/Ctrl+O/`$DEFIMPORT` run the blocking `IMPORTOBJECT` picker
//!   (`quickload::pick_import_object`, `QUICKLOAD("", "*", 2, 0, ...)`), the
//!   chosen GUID selects a matching session, hands off cross-editor GUIDs or
//!   reports an honest notice,
//!   F10/Ctrl+S export, `$BTHELPREPLACETRELAWNEY` opens the in-process native
//!   help panel (`html_ui::HtmlPanel`) at anchor `#trelawney`, minimize/close
//!   work as in the source. The tools menu's `$M_DEFICONLIB` (`GENICONLIB`)
//!   uses `icon_ui::select_and_generate_icon_library` over an `IconLibrary`
//!   built from the discovered ModTool caches.
//!
//! # Fixed legacy defects (inherited from `modtool_features::worldmap`)
//!
//! * In-process `fctohex`/`hextofc`/`AssetFix -w/-d/-l/-s` instead of spawning
//!   external tools; exact GUID matching, reverse-spline creation, empty-route
//!   rejection, validated coordinates, waypoint reduction keeping endpoints,
//!   complete discard/rollback (files/texts restored), session-name collision
//!   rejection, all-language text updates, rename updating the key label,
//!   Enbesa `SessionSouthAmerica` template, and no mutation of `res/`.
//! * Selecting a session clears the stale route list together with the backend
//!   state (legacy left stale `$WMLIST` rows); `$BTRESET` reloads the base
//!   state in place instead of deleting/recreating the GUI; `$BTFLAGSTOGGLE`
//!   refreshes `$CONNECTS` immediately; `$BTCLOSE` discard goes through the
//!   complete backend rollback.
//!
//! # Deliberate deviations / remaining gaps (honest)
//!
//! 1. **No runtime control creation in `NativeForm`.** AutoIt created one flag
//!    button+label per known session and one expedition button+label per
//!    unknown session inside the load loop. The generated F60 table contains
//!    two static flag slots (`$FLAGS[0]`/`$FLAGLABELS[0]` and
//!    `$FLAGS[$FLAGCOUNT]`/`$FLAGLABELS[$FLAGCOUNT]`) and one expedition slot
//!    (`$WMEXPEDITIONS[0]`/`$WMEXPEDITIONLABELS[0]`). The app maps the selected
//!    (or first) known session to slot 0, the next known session to slot 1 and
//!    the first unknown session to the expedition slot (visible only with
//!    "Show other"); all sessions are always available in `$WMFLAGS1`/
//!    `$WMFLAGS2`. Flag/label rectangles, images and texts are updated through
//!    `NativeForm::set_rect`/`set_image`/`set_text`, and clicking a mapped flag
//!    selects its session.
//! 2. **`WMDRAW` painting is ported; Ctrl+drag is not.** `WMDRAW($LIST, $GUI,
//!    $PIC, $ERASE)` (76740–76770) is reproduced natively: the base picture is
//!    `res/WorldMap.jpg` decoded once into RGBA (`icon_ui::decode_image`), the
//!    `$WMLIST` rows are mapped through `RECALCX`/`RECALCZ` + `(10, 50)` by
//!    `worldmap_route_points`, the route polyline and the selected-node 4×4
//!    ellipse are rasterised by `draw_worldmap_routes` (same ARGB pens
//!    `0x80FFFFFF` width 2 and `0xFF80FF80` width 2) and uploaded through
//!    `NativeForm::set_image_rgba("$WMPIC", ...)`. Every `WMDRAW(..., 1)` call
//!    site (initial load/refresh, session/connection selection, row edits,
//!    `$BTREDUCE`/`$BTCLEAR`/`$BTDELETE`, `$WMLIST` `NM_CLICK`/
//!    `LVN_ITEMCHANGED`, `$WMPIC` click) restores the base map and re-shows
//!    the mapped flag/label slots before drawing; an empty `$WMLIST` leaves
//!    the plain base image. `WMDRAW(..., 0)` (erase-free incremental draw) is
//!    the same renderer without the erase step. The message pump still does
//!    not deliver mouse-move/drag events, so interactive Ctrl+drag on the map
//!    is not wired; route waypoints are fully editable through the backend
//!    (and the test helper `test_add_route_point(pixel)`), and
//!    `build_draw_plan` data is included in `--dump-report`.
//!    `$BTSAVE`/`$BTDELETE`/`$BTREDUCE`/`$BTCLEAR` work exactly on the
//!    waypoint list; `test_add_route_point`/`test_save_route` cover the
//!    drag/autosave path.
//! 3. **Dynamic menu enable/disable and per-row/per-label colours.** The
//!    native popup menu is built once (`FormData` spec); `$M_BM_DELETE`/
//!    `$M_BM_RENAME` are therefore always clickable and guarded in the handler
//!    (custom sessions only, with an honest notice), and `$BTFLAGSTOGGLE`'s
//!    static `$M_BM_ADDAFRICA` stays greyed by the spec. The `$ICO_FLAG0..3`
//!    menu-item bitmaps (76775–76781) are wired through
//!    `global_menu_bitmap_pairs` + `NativeForm::show_menu_var_with_bitmaps`
//!    (created per popup and freed after it closes). ListView custom row
//!    colours (custom sessions green, missing approximation red) and the
//!    yellow selected flag label cannot be set through the current
//!    `NativeForm` API; selection is shown by the ListView highlight.
//! 4. **`GETSESSIONNAME` / `CROPSESSIONSHOT` / `CREATENEWMENU` /
//!    `CREATENEWPRODCHAIN`.** Adding a session uses the native `GETUSERVALUE`
//!    prompt (`build_prompt`) for the name and the region of the clicked menu
//!    entry, with the default layout, no traders and the default key
//!    `Keypad 7`; the layout-preview/trader/key dialog and `CROPSESSIONSHOT`
//!    screen capture are not ported. `$M_BM_ADDAFRICA` keeps the source's
//!    disabled state. `$BTLOADSET`/`$BTSAVESET` 7-Zip session-set packaging is
//!    not ported (`$BTSAVESET` still saves the `.fc` first, like the source);
//!    creating/selecting custom menus/production chains is not part of this
//!    editor form and shows a not-ported notice if invoked through shared
//!    menu variables. F9/Ctrl+O/`$DEFIMPORT` (and F8's Import button) call
//!    `quickload::pick_import_object`; because the World Map editor has no
//!    retail catalog loader, the chosen GUID selects the matching session row,
//!    is handed to the owning main editor (`app::request_load_guid` + editor
//!    switch) when its `_tAll` template maps to one, or shows an honest
//!    "not a session" notice. `$M_DEFICONLIB` uses the
//!    shared `icon_ui::select_and_generate_icon_library` (folder picker over
//!    `<app>/Icons` + `GENICONLIB`) and passes the editor window as parent,
//!    so the F38 `ProgressOverlay` ("Creating icon library..." / "in .\Icons")
//!    is shown owned by the editor and closed on both success and error.
//! 5. **`CHECKALIENSESSIONS`** asks with a native Yes/No message box before
//!    opening when other session mods are found, then calls
//!    `disable_alien_sessions`; it is skipped when test dialogs are suppressed.
//! 6. **Window title** is the source literal `"World Map"` (pinned by the F60
//!    generator table), not `APP_TITLE`; the source `GUICreate("World Map",
//!    ...)` passes a constant title.
//! 7. **Sandbox fallback for `$GGANNOPATH`.** [`LaunchOptions`] has no game-dir
//!    field; the app uses `MODTOOL_GAME_DIR` when set, otherwise a writable
//!    sandbox under `<workspace>/target/worldmap-game` (the bundled
//!    `res/Sessions/[Sessions] ModTool` template is copied there on first open
//!    by `WorldMapEditor::open`). Tests pass explicit temporary layouts via
//!    [`WorldMapApp::new_with_layout`].
//! 8. **Synchronous open instead of `CatalogLoader`.** The world-map editor
//!    needs only the game `TEXTFORID` table and its own `.fc`/`assets.xml`; it
//!    does not load the 289 MB retail catalog, so the form opens the editor
//!    synchronously (`--no-load` leaves it unbound with empty lists).
//! 9. **Report/text loading.** Base names are parsed directly from
//!    `texts_<lang>.xml` into `NameTable` (the `GameTexts` wrapper exposes no
//!    iterator); when no texts file exists the five base-session names are
//!    seeded so the editor still distinguishes known/other sessions.
//! 10. **Help viewer (`INFOBOX`)** uses the in-process native `HtmlPanel`
//!     (`html_ui.rs`, F49) instead of opening `html/<lang>/modtool.htm` in the
//!     external browser; the missing-file fallback is the panel's plain-text
//!     notice and the panel is closed on language switch/editor close.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use quick_xml::Reader;
use quick_xml::events::Event as XmlEvent;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetCursorPos, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, IsWindowVisible,
};

use image::RgbaImage;
use modtool_features::buildmenu::NameTable;
use modtool_features::worldmap::{
    AddSessionReport, CloseReport, ConnectionRow, DEFAULT_SESSION_KEY, DEFAULT_SESSION_NAME,
    DeleteSessionReport, LoadedRoute, MAP_PICTURE_FILE, MAP_PICTURE_OFFSET_X, MAP_PICTURE_OFFSET_Y,
    MapPixel, NewSessionSelection, RenameSessionReport, ResetSessionsReport, RoutePoint,
    RouteSaveReport, SessionNameCatalog, SessionRegion, SessionRow, WorldMapEditor, WorldMapLayout,
    build_draw_plan, disable_alien_sessions, draw_worldmap_routes, find_alien_sessions,
    worldmap_route_points, xml_to_fc_bytes,
};
use modtool_mods::{ANNO_1800, GuidRangeRegistry, GuidRegistry};

use crate::app::{
    APP_TITLE, EditorKind, LaunchOptions, Prompt, build_prompt, guid_allocator_from_options,
    save_file_dialog,
};
use crate::form::{Kind, Lang, translate};
use crate::form_data_extra;
use crate::html_ui::{HtmlCommand, HtmlPanel, HtmlPanelOptions};
use crate::native::{
    CreateOptions, NativeForm, SESSION_MENU_BITMAP_FILES, UiEvent, drain_events,
    global_menu_bitmap_pairs, message_box, pump_messages,
};
use crate::product::GuidAllocator;
use crate::resources::Resources;
use crate::texts::GameTexts;

const FORM_ID: &str = "F60";
const WINDOW_TITLE: &str = "World Map";
const ICON_DELETE_ENABLED: &str = "bt_delete.bmp";
const ICON_DELETE_DISABLED: &str = "bt_delete_d.bmp";
const ICON_RENAME_ENABLED: &str = "bt_rename.bmp";
const ICON_RENAME_DISABLED: &str = "bt_rename_d.bmp";
const FLAG_SLOT_DEFS: [(&str, &str); 2] = [
    ("$FLAGS[0]", "$FLAGLABELS[0]"),
    ("$FLAGS[$FLAGCOUNT]", "$FLAGLABELS[$FLAGCOUNT]"),
];
const EXPEDITION_BUTTON: &str = "$WMEXPEDITIONS[0]";
const EXPEDITION_LABEL: &str = "$WMEXPEDITIONLABELS[0]";

#[derive(Debug, Clone, PartialEq, Eq)]
enum PromptAction {
    RenameSession {
        guid: String,
    },
    AddSession {
        region: SessionRegion,
        pixel: MapPixel,
    },
}

/// Snapshot of one static map-flag slot for integration tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagSlotSnapshot {
    pub button_var: &'static str,
    pub label_var: &'static str,
    pub guid: Option<String>,
    pub visible: bool,
    pub window_pos: Option<(i32, i32)>,
}

#[derive(Debug, Clone, Default)]
struct FlagSlot {
    button_var: &'static str,
    label_var: &'static str,
    guid: Option<String>,
    visible: bool,
    window_pos: Option<(i32, i32)>,
}

#[derive(Debug, Clone, Default)]
struct ExpeditionSlot {
    button_var: &'static str,
    label_var: &'static str,
    guid: Option<String>,
    visible: bool,
    window_pos: Option<(i32, i32)>,
}

pub struct WorldMapApp {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    texts: GameTexts,
    layout: WorldMapLayout,
    editor: Option<WorldMapEditor>,
    load_error: Option<String>,
    load_error_reported: bool,
    allocator: Option<GuidAllocator>,
    guid_registry: GuidRegistry,
    prompt: Option<Prompt>,
    prompt_action: Option<PromptAction>,
    /// Test/automation seam: canned result for the next import picker call.
    import_pick: Option<String>,
    /// In-process native help panel (`INFOBOX` → `HtmlPanel`, F49).
    html: Option<HtmlPanel>,
    known_sessions: Vec<SessionRow>,
    other_sessions: Vec<SessionRow>,
    connections: Vec<ConnectionRow>,
    flag_slots: [FlagSlot; 2],
    expedition_slot: ExpeditionSlot,
    detect_empty: bool,
    closed: bool,
    quit: bool,
    next_editor: Option<EditorKind>,
    started: Instant,
    bound_once: bool,
    report_written: bool,
    export_status: Option<String>,
    last_notice: Option<String>,
    /// Decoded `res/WorldMap.jpg` base picture for `WMDRAW` (cached after the
    /// first paint; `picture_load_failed` stops repeated decode attempts when
    /// the shipped resource is unavailable).
    base_picture: Option<RgbaImage>,
    picture_load_failed: bool,
    /// Last RGBA image uploaded to `$WMPIC` (test/evidence snapshot).
    painted_picture: Option<RgbaImage>,
    /// Number of `WMDRAW(..., 1)` erase paints performed.
    picture_erase_count: u64,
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

fn init_flag_slots() -> [FlagSlot; 2] {
    FLAG_SLOT_DEFS.map(|(button_var, label_var)| FlagSlot {
        button_var,
        label_var,
        guid: None,
        visible: false,
        window_pos: None,
    })
}

fn init_expedition_slot() -> ExpeditionSlot {
    ExpeditionSlot {
        button_var: EXPEDITION_BUTTON,
        label_var: EXPEDITION_LABEL,
        guid: None,
        visible: false,
        window_pos: None,
    }
}

/// `IconLibrary` constructor for `$M_DEFICONLIB` (`GENICONLIB`): loads the
/// ModTool `Temp` caches and `modgraphics` placeholder paths from the
/// discovered app directory, falling back to its parent (`EditorFiles`/`res`)
/// or `IconLibrary::new` when no app directory is known.
fn icon_library_from_resources(resources: &Resources) -> modtool_features::icons::IconLibrary {
    let compatibility = modtool_features::modmanager::CompatibilityList::default();
    let app_dir = resources
        .modtool_dir
        .clone()
        .or_else(|| {
            resources
                .editor_files
                .as_ref()
                .and_then(|path| path.parent().map(Path::to_path_buf))
        })
        .or_else(|| {
            resources
                .res_dir
                .as_ref()
                .and_then(|path| path.parent().map(Path::to_path_buf))
        })
        .or_else(|| {
            resources
                .workspace_root
                .as_ref()
                .map(|root| root.join("ModTool_5.5").join("ModTool"))
        });
    match app_dir {
        Some(dir) => {
            modtool_features::icons::IconLibrary::load_modtool_caches(&dir, &compatibility)
        }
        None => modtool_features::icons::IconLibrary::new(),
    }
}

/// Compose the `$WMPIC` image for one `WMDRAW` paint: clone the base
/// `WorldMap.jpg` RGBA picture and rasterise the `$WMLIST` route rows onto it
/// with [`draw_worldmap_routes`] (polyline between consecutive points +
/// selected-node 4×4 ellipse).
///
/// Rows are converted through [`worldmap_route_points`] (`RECALCX`/`RECALCZ`
/// with the picture offset `(10, 50)`). A row with unparsable/non-finite
/// coordinate text is skipped instead of aborting the whole paint (the editor
/// validates coordinates on load/add, so this is a safety net); out-of-range
/// numeric coordinates are clipped by the renderer and an out-of-range
/// `selected` index draws no ellipse. Pure and panic-free for any base image
/// (including 0-sized or single-pixel pictures) and any route content.
pub fn compose_worldmap_picture(
    base: &RgbaImage,
    route: &[RoutePoint],
    selected: Option<usize>,
) -> RgbaImage {
    let mut image = base.clone();
    if route.is_empty() || image.width() == 0 || image.height() == 0 {
        return image;
    }
    let points = match worldmap_route_points(route) {
        Ok(points) => points,
        Err(_) => {
            let valid: Vec<RoutePoint> = route
                .iter()
                .filter(|row| row.values().is_ok())
                .cloned()
                .collect();
            worldmap_route_points(&valid).unwrap_or_default()
        }
    };
    let (width, height) = image.dimensions();
    draw_worldmap_routes(image.as_mut(), width, height, &points, selected);
    image
}

impl WorldMapApp {
    /// Resolve the `$GGANNOPATH`-equivalent layout and create the editor.
    pub fn new(opts: LaunchOptions) -> Result<Self, String> {
        let resources = Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        );
        let app_dir = resources
            .modtool_dir
            .clone()
            .or_else(|| {
                resources
                    .res_dir
                    .as_ref()
                    .and_then(|res| res.parent().map(Path::to_path_buf))
            })
            .or_else(|| {
                resources
                    .workspace_root
                    .as_ref()
                    .map(|root| root.join("ModTool_5.5").join("ModTool"))
            })
            .unwrap_or_else(|| PathBuf::from("."));
        let game_dir = std::env::var_os("MODTOOL_GAME_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                resources
                    .workspace_root
                    .as_ref()
                    .map(|root| root.join("target").join("worldmap-game"))
            })
            .unwrap_or_else(|| PathBuf::from("target").join("worldmap-game"));
        let layout = WorldMapLayout::new(game_dir, app_dir);
        Self::new_with_layout(opts, layout)
    }

    /// Create the editor with an explicit game/app layout (tests use temporary
    /// `mods` directories so the repository stays read-only).
    pub fn new_with_layout(opts: LaunchOptions, layout: WorldMapLayout) -> Result<Self, String> {
        let resources = Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        );
        let lang = opts.lang;
        let spec = form_data_extra::form(FORM_ID)
            .ok_or_else(|| format!("generated form {FORM_ID} (WORLDMAPPER) is missing"))?;
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            &resources,
            lang,
            CreateOptions {
                position: match (opts.x, opts.y) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => None,
                },
                owner: None,
                manual_guid: opts.manual_guid,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        let allocator = guid_allocator_from_options(&opts)?;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let mut app = Self {
            opts,
            resources,
            lang,
            form,
            texts,
            layout,
            editor: None,
            load_error: None,
            load_error_reported: false,
            allocator,
            guid_registry: GuidRegistry::new(),
            prompt: None,
            prompt_action: None,
            import_pick: None,
            html: None,
            known_sessions: Vec::new(),
            other_sessions: Vec::new(),
            connections: Vec::new(),
            flag_slots: init_flag_slots(),
            expedition_slot: init_expedition_slot(),
            detect_empty: false,
            closed: false,
            quit: false,
            next_editor: None,
            started: Instant::now(),
            bound_once: false,
            report_written: false,
            export_status: None,
            last_notice: None,
            base_picture: None,
            picture_load_failed: false,
            painted_picture: None,
            picture_erase_count: 0,
        };
        app.initialise_controls();
        if !app.opts.no_load {
            app.open_editor();
        }
        app.form.show();
        Ok(app)
    }

    /// Whether interactive modal message boxes are suppressed (test options
    /// `--auto-close-ms`, `--exit-after-bind` or `--auto-save`).
    fn dialog_suppressed(&self) -> bool {
        self.opts.auto_close_ms.is_some()
            || self.opts.exit_after_bind
            || self.opts.auto_save.is_some()
    }

    /// Initial control state before/without a loaded world map (`WORLDMAPPER`
    /// 76877–76970 defaults): list columns, checkbox defaults, empty lists,
    /// hidden runtime flag/expedition slots, hidden `$WMFLAGS2`/`$DETECTEMPTY`.
    fn initialise_controls(&self) {
        let form = &self.form;
        form.listview_set_column_width("$WMLIST", 0, 95);
        form.listview_set_column_width("$WMLIST", 1, 95);
        form.listview_set_column_width("$WMFLAGS1", 0, 195);
        form.listview_set_column_width("$WMFLAGS1", 1, 105);
        form.listview_set_column_width("$WMFLAGS2", 0, 195);
        form.listview_set_column_width("$WMFLAGS2", 1, 105);
        form.set_checked("$WMAUTOBACK", true);
        form.set_checked("$AUTOSAVE", true);
        form.set_checked("$WMSHOWALL", false);
        form.set_checked("$WMREPLACETRELAWNEY", false);
        form.set_checked("$BTFLAGSTOGGLE", false);
        form.set_visible_var("$WMFLAGS1", true);
        form.set_visible_var("$WMFLAGS2", false);
        form.set_visible_var("$DETECTEMPTY", false);
        form.set_enabled_var("$BTCLEAR", false);
        for (button_var, label_var) in FLAG_SLOT_DEFS {
            form.set_visible_var(button_var, false);
            form.set_visible_var(label_var, false);
        }
        form.set_visible_var(EXPEDITION_BUTTON, false);
        form.set_visible_var(EXPEDITION_LABEL, false);
        form.listview_clear("$WMLIST");
        form.listview_clear("$CONNECTS");
        form.listview_clear("$WMFLAGS1");
        form.listview_clear("$WMFLAGS2");
        form.set_image("$WMPIC", &self.resources, MAP_PICTURE_FILE);
        for var in ["$LMX", "$LMY", "$LCX", "$LCZ"] {
            form.set_text(var, "");
        }
    }

    /// `WORLDMAPPER` pre-loop setup: `CHECKALIENSESSIONS`, session-mod copy,
    /// `.fc` → `.xml`, `modtool.tag`, model/asset/text load.
    fn open_editor(&mut self) {
        if let Ok(aliens) = find_alien_sessions(&self.layout)
            && !aliens.is_empty()
        {
            let mut proceed = true;
            if !self.dialog_suppressed() {
                let text = format!(
                    "Other session mods were found:\n{}\n\nDisable them (rename to -<name>) before opening the Sessions editor?",
                    aliens.join("\n")
                );
                proceed = message_box(self.form.hwnd, &text, APP_TITLE, 0x24) == 6;
            }
            if proceed {
                if let Err(error) = disable_alien_sessions(&self.layout, &aliens) {
                    self.load_error =
                        Some(format!("could not disable other session mods: {error}"));
                }
            }
        }
        let _ = std::fs::create_dir_all(self.layout.mods_dir());
        let names = base_names(&self.resources, self.lang);
        match WorldMapEditor::open(self.layout.clone(), names) {
            Ok(editor) => {
                self.editor = Some(editor);
                self.rebuild_guid_registry();
                self.bound_once = true;
                self.load_error = None;
                self.detect_empty = false;
                self.sync_all_from_editor();
            }
            Err(error) => {
                self.editor = None;
                self.load_error = Some(error.to_string());
                self.bound_once = true;
                self.sync_all_from_editor();
            }
        }
    }

    /// Rebuild the GUID registry used by `WorldMapEditor::add_session`:
    /// legacy ModTool 5.5 base `1400000000` (`GETFREEGUID("1999807000")`), or
    /// the registered `--creator` range when configured; existing asset/session
    /// GUIDs are reserved so reopened projects never collide.
    fn rebuild_guid_registry(&mut self) {
        let mut registry = GuidRegistry::new();
        if let Some(allocator) = &self.allocator {
            if let Some(path) = &self.opts.guid_registry {
                if let Ok(ranges) = GuidRangeRegistry::load_markdown(path, ANNO_1800) {
                    if let Some(range) = ranges.ranges_for_owner(allocator.owner()).first() {
                        registry = GuidRegistry::with_range(range.start, range.end);
                    }
                }
            }
        }
        if let Some(editor) = &self.editor {
            let asset_path = editor.layout.asset_path();
            if asset_path.is_file() {
                let _ = registry.collect_mod_file(&asset_path);
            }
            for row in editor.sessions() {
                let _ = registry.insert_str(&row.guid, "existing session");
            }
        }
        self.guid_registry = registry;
    }

    fn sessions_snapshot(&mut self) {
        if let Some(editor) = &self.editor {
            self.known_sessions = editor
                .sessions()
                .iter()
                .filter(|row| row.known)
                .cloned()
                .collect();
            self.other_sessions = editor
                .sessions()
                .iter()
                .filter(|row| !row.known)
                .cloned()
                .collect();
        } else {
            self.known_sessions.clear();
            self.other_sessions.clear();
        }
    }

    /// Refresh every control from the backend editor state.
    fn sync_all_from_editor(&mut self) {
        let Some((auto_reverse, autosave, show_all, show_other, replace_trelawney, connections)) =
            self.editor.as_ref().map(|editor| {
                (
                    editor.auto_reverse,
                    editor.autosave,
                    editor.show_all,
                    editor.show_other,
                    editor.replace_trelawney,
                    editor.connections(self.detect_empty),
                )
            })
        else {
            self.known_sessions.clear();
            self.other_sessions.clear();
            self.connections.clear();
            self.flag_slots = init_flag_slots();
            self.expedition_slot = init_expedition_slot();
            self.form.listview_clear("$WMLIST");
            self.form.listview_clear("$CONNECTS");
            self.form.listview_clear("$WMFLAGS1");
            self.form.listview_clear("$WMFLAGS2");
            self.form.set_enabled_var("$BTCLEAR", false);
            return;
        };
        self.form.set_checked("$WMAUTOBACK", auto_reverse);
        self.form.set_checked("$AUTOSAVE", autosave);
        self.form.set_checked("$WMSHOWALL", show_all);
        self.form.set_checked("$BTFLAGSTOGGLE", show_other);
        self.form
            .set_checked("$WMREPLACETRELAWNEY", replace_trelawney);
        self.form.set_visible_var("$WMFLAGS1", !show_other);
        self.form.set_visible_var("$WMFLAGS2", show_other);
        self.sessions_snapshot();
        self.connections = connections;
        self.populate_session_lists();
        self.populate_connections();
        self.populate_route_list();
        self.update_buttons_from_editor();
        self.update_flag_slots();
        self.redraw_map_picture(true);
    }

    fn populate_session_lists(&self) {
        let form = &self.form;
        form.listview_clear("$WMFLAGS1");
        for row in &self.known_sessions {
            form.listview_add_row(
                "$WMFLAGS1",
                &[
                    row.display_name.clone(),
                    row.guid.clone(),
                    row.x.clone(),
                    row.y.clone(),
                    row.z.clone(),
                ],
            );
        }
        form.listview_clear("$WMFLAGS2");
        for row in &self.other_sessions {
            form.listview_add_row(
                "$WMFLAGS2",
                &[
                    row.display_name.clone(),
                    row.guid.clone(),
                    row.x.clone(),
                    row.y.clone(),
                    row.z.clone(),
                ],
            );
        }
        let selected = self
            .editor
            .as_ref()
            .and_then(|editor| editor.selected_session.clone());
        if let Some(selected) = selected {
            if let Some(index) = self
                .known_sessions
                .iter()
                .position(|row| row.guid == selected)
            {
                form.listview_select("$WMFLAGS1", index);
            }
            if let Some(index) = self
                .other_sessions
                .iter()
                .position(|row| row.guid == selected)
            {
                form.listview_select("$WMFLAGS2", index);
            }
        }
    }

    fn populate_connections(&self) {
        let form = &self.form;
        form.listview_clear("$CONNECTS");
        for row in &self.connections {
            form.listview_add_row(
                "$CONNECTS",
                &[
                    row.from_name.clone(),
                    row.from_guid.clone(),
                    row.to_name.clone(),
                    row.to_guid.clone(),
                ],
            );
        }
        let selected = self
            .editor
            .as_ref()
            .and_then(|editor| editor.selected_connection.as_ref())
            .map(|connection| connection.spline_name.clone());
        if let Some(spline) = selected {
            if let Some(index) = self
                .connections
                .iter()
                .position(|row| row.spline_name == spline)
            {
                form.listview_select("$CONNECTS", index);
            }
        }
    }

    fn populate_route_list(&self) {
        let form = &self.form;
        form.listview_clear("$WMLIST");
        let Some(editor) = &self.editor else {
            return;
        };
        for point in &editor.route {
            form.listview_add_row("$WMLIST", &[point.x.clone(), point.z.clone()]);
        }
        if let Some(index) = editor.selected_route_point
            && index < editor.route.len()
        {
            form.listview_select("$WMLIST", index);
        }
    }

    fn update_buttons_from_editor(&self) {
        let Some(editor) = &self.editor else {
            self.form.set_enabled_var("$BTCLEAR", false);
            return;
        };
        self.form
            .set_enabled_var("$BTCLEAR", editor.selected_connection.is_some());
        let custom_selected = editor
            .selected_session
            .as_deref()
            .and_then(|guid| {
                editor
                    .sessions()
                    .iter()
                    .find(|row| row.guid == guid)
                    .map(|row| row.custom)
            })
            .unwrap_or(false);
        let (delete_icon, rename_icon) = if custom_selected {
            (ICON_DELETE_ENABLED, ICON_RENAME_ENABLED)
        } else {
            (ICON_DELETE_DISABLED, ICON_RENAME_DISABLED)
        };
        self.form
            .set_image("$BTDELSESSION", &self.resources, delete_icon);
        self.form
            .set_image("$BTRENAME", &self.resources, rename_icon);
    }

    /// `WMDRAW($LIST, $GUI, $PIC, $ERASE = 1)` (76740–76770).
    ///
    /// `erase` mirrors `$ERASE <> 0` (76744–76750): restore the base
    /// `WorldMap.jpg` picture, clear the transient coordinate labels and show
    /// every mapped flag button/label slot before the route is drawn. The
    /// `$WMLIST` rows (column 0 = world X, column 1 = world Z) are mapped by
    /// `worldmap_route_points` (`RECALCX`/`RECALCZ` + `(10, 50)`) and painted
    /// onto the cached base RGBA by `draw_worldmap_routes` (polyline with
    /// `$WMPEN` `0x80FFFFFF` width 2, selected node 4×4 ellipse with `$WMPEN2`
    /// `0xFF80FF80` width 2); the selected index is the `$WMLIST` selection
    /// (`_LVGETSELINDEX($LIST)`, 76762). An empty list uploads the plain base
    /// map. When the JPEG cannot be decoded the static `res/` bitmap is set
    /// instead (best-effort fallback, no panic).
    fn redraw_map_picture(&mut self, erase: bool) {
        if erase {
            for var in ["$LMX", "$LMY", "$LCX", "$LCZ"] {
                self.form.set_text(var, "");
            }
            // 76745–76749: `GUICtrlSetState($FLAGS[$T]/$FLAGLABELS[$T],
            // $GUI_SHOW)`. The generated F60 form has static flag slots (see
            // deviation 1), so each slot is shown when it maps a session.
            for slot in &self.flag_slots {
                self.form.set_visible_var(slot.button_var, slot.visible);
                self.form.set_visible_var(slot.label_var, slot.visible);
            }
            self.form
                .set_visible_var(EXPEDITION_BUTTON, self.expedition_slot.visible);
            self.form
                .set_visible_var(EXPEDITION_LABEL, self.expedition_slot.visible);
            self.picture_erase_count = self.picture_erase_count.saturating_add(1);
        }
        if self.base_picture.is_none() && !self.picture_load_failed {
            match self
                .resources
                .res_file(MAP_PICTURE_FILE)
                .ok_or_else(|| format!("{MAP_PICTURE_FILE} is missing from res/"))
                .and_then(|path| {
                    crate::icon_ui::decode_image(&path)
                        .map_err(|error| format!("could not decode {}: {error}", path.display()))
                }) {
                Ok(image) => self.base_picture = Some(image),
                Err(error) => {
                    self.picture_load_failed = true;
                    eprintln!("warning: WMDRAW base picture unavailable: {error}");
                }
            }
        }
        let Some(base) = self.base_picture.as_ref() else {
            if erase {
                self.form
                    .set_image("$WMPIC", &self.resources, MAP_PICTURE_FILE);
            }
            return;
        };
        let (route, selected) = match &self.editor {
            Some(editor) => {
                // `_LVGETSELINDEX($WMLIST)` (76762): the list selection wins;
                // fall back to the controller selection when the list has no
                // selected row while the controller still tracks one.
                let selected = self
                    .form
                    .listview_selected("$WMLIST")
                    .or(editor.selected_route_point);
                (editor.route.clone(), selected)
            }
            None => (Vec::new(), None),
        };
        let image = compose_worldmap_picture(base, &route, selected);
        if !self.form.set_image_rgba("$WMPIC", &image) && erase {
            self.form
                .set_image("$WMPIC", &self.resources, MAP_PICTURE_FILE);
        }
        self.painted_picture = Some(image);
    }

    /// Update the two static flag slots and the static expedition slot
    /// (deviation 1: the generated form has fixed slots instead of the
    /// per-session controls AutoIt created in its load loop).
    fn update_flag_slots(&mut self) {
        let mut slots = init_flag_slots();
        let mut expedition = init_expedition_slot();
        if let Some(editor) = &self.editor {
            let selected = editor.selected_session.clone();
            let mut chosen: [Option<SessionRow>; 2] = [None, None];
            if let Some(selected) = selected.as_deref()
                && let Some(row) = self.known_sessions.iter().find(|row| row.guid == selected)
            {
                chosen[0] = Some(row.clone());
            }
            if chosen[0].is_none() {
                chosen[0] = self.known_sessions.first().cloned();
            }
            chosen[1] = self
                .known_sessions
                .iter()
                .find(|row| {
                    chosen[0]
                        .as_ref()
                        .is_none_or(|first| first.guid != row.guid)
                })
                .cloned();
            for (index, row) in chosen.iter().enumerate() {
                let (button_var, label_var) = FLAG_SLOT_DEFS[index];
                if let Some(row) = row {
                    let position = row.map_point().ok().map(|(x, z)| (x as i32, z as i32));
                    slots[index] = FlagSlot {
                        button_var,
                        label_var,
                        guid: Some(row.guid.clone()),
                        visible: position.is_some(),
                        window_pos: position,
                    };
                } else {
                    slots[index] = FlagSlot {
                        button_var,
                        label_var,
                        guid: None,
                        visible: false,
                        window_pos: None,
                    };
                }
            }
            if let Some(row) = self.other_sessions.first() {
                let position = row.map_point().ok().map(|(x, z)| (x as i32, z as i32));
                expedition = ExpeditionSlot {
                    button_var: EXPEDITION_BUTTON,
                    label_var: EXPEDITION_LABEL,
                    guid: Some(row.guid.clone()),
                    visible: editor.show_other && position.is_some(),
                    window_pos: position,
                };
            }
        }
        let form = &self.form;
        for slot in &slots {
            if slot.visible {
                if let Some((wx, wy)) = slot.window_pos {
                    if let Some(hwnd) = form.hwnd_by_var(slot.button_var) {
                        form.set_rect(hwnd, wx - 18, wy - 40, 36, 40);
                    }
                    if let Some(hwnd) = form.hwnd_by_var(slot.label_var) {
                        form.set_rect(hwnd, wx - 70, wy, 140, 20);
                    }
                }
                if let Some(guid) = &slot.guid {
                    if let Some(editor) = &self.editor {
                        let icon = editor.flag_icon(guid);
                        form.set_image(slot.button_var, &self.resources, icon);
                    }
                    if let Some(row) = self
                        .known_sessions
                        .iter()
                        .find(|row| Some(&row.guid) == slot.guid.as_ref())
                    {
                        form.set_text(slot.label_var, &row.display_name);
                    }
                }
            }
            form.set_visible_var(slot.button_var, slot.visible);
            form.set_visible_var(slot.label_var, slot.visible);
        }
        if expedition.visible {
            if let Some((wx, wy)) = expedition.window_pos {
                if let Some(hwnd) = form.hwnd_by_var(expedition.button_var) {
                    form.set_rect(hwnd, wx - 8, wy - 8, 16, 16);
                }
                if let Some(hwnd) = form.hwnd_by_var(expedition.label_var) {
                    form.set_rect(hwnd, wx - 70, wy, 140, 20);
                }
            }
            if let Some(row) = self
                .other_sessions
                .iter()
                .find(|row| Some(&row.guid) == expedition.guid.as_ref())
            {
                form.set_text(expedition.label_var, &row.raw_name);
            }
            form.set_image(expedition.button_var, &self.resources, "flag2.bmp");
        }
        form.set_visible_var(expedition.button_var, expedition.visible);
        form.set_visible_var(expedition.label_var, expedition.visible);
        self.flag_slots = slots;
        self.expedition_slot = expedition;
    }

    // -----------------------------------------------------------------
    // List selections and route actions
    // -----------------------------------------------------------------

    /// Session-list click handler (`$WMFLAGS` branch, source 77173–77209).
    fn select_session_guid(&mut self, guid: &str) -> bool {
        let connections = {
            let Some(editor) = self.editor.as_mut() else {
                return false;
            };
            editor.auto_reverse = self.form.is_checked("$WMAUTOBACK");
            editor.autosave = self.form.is_checked("$AUTOSAVE");
            editor.show_all = self.form.is_checked("$WMSHOWALL");
            editor.show_other = self.form.is_checked("$BTFLAGSTOGGLE");
            editor.select_session(Some(guid))
        };
        self.connections = connections;
        self.detect_empty = false;
        self.sessions_snapshot();
        self.populate_session_lists();
        self.populate_connections();
        self.populate_route_list();
        self.update_buttons_from_editor();
        self.update_flag_slots();
        self.redraw_map_picture(true);
        true
    }

    fn select_session_row(&mut self, list_var: &str, row: usize) {
        let guid = match list_var {
            "$WMFLAGS1" => self.known_sessions.get(row).map(|row| row.guid.clone()),
            "$WMFLAGS2" => self.other_sessions.get(row).map(|row| row.guid.clone()),
            _ => None,
        };
        if let Some(guid) = guid {
            self.select_session_guid(&guid);
        }
    }

    /// `$CONNECTS` row click (`AssetFix -l` + route reduction, 77132–77166).
    fn select_connection_row(&mut self, row: usize) -> Result<LoadedRoute, String> {
        let Some(connection) = self.connections.get(row).cloned() else {
            return Err("no route row selected".to_owned());
        };
        if connection.from_guid.is_empty() || connection.to_guid.is_empty() {
            self.form.set_enabled_var("$BTCLEAR", false);
            return Err("route row has no endpoints".to_owned());
        }
        let result = {
            let Some(editor) = self.editor.as_mut() else {
                return Err("world map editor is not open".to_owned());
            };
            editor.select_connection(&connection.from_guid, &connection.to_guid)
        };
        match result {
            Ok(loaded) => {
                self.form.set_enabled_var("$BTCLEAR", true);
                self.populate_route_list();
                self.redraw_map_picture(true);
                self.update_buttons_from_editor();
                self.populate_connections();
                Ok(loaded)
            }
            Err(error) => {
                self.form.set_enabled_var("$BTCLEAR", true);
                self.populate_route_list();
                self.redraw_map_picture(true);
                self.populate_connections();
                Err(error.to_string())
            }
        }
    }

    fn select_route_point_row(&mut self, row: usize) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        if row < editor.route.len() {
            editor.selected_route_point = Some(row);
            if self.form.listview_selected("$WMLIST") != Some(row) {
                self.form.listview_select("$WMLIST", row);
            }
            self.redraw_map_picture(true);
        }
    }

    fn save_route_internal(&mut self, silent: bool) -> Result<RouteSaveReport, String> {
        let (from, to) = {
            let Some(editor) = self.editor.as_mut() else {
                return Err("world map editor is not open".to_owned());
            };
            editor.auto_reverse = self.form.is_checked("$WMAUTOBACK");
            if let Some(connection) = &editor.selected_connection {
                (connection.from_guid.clone(), connection.to_guid.clone())
            } else if let Some(row) = self.form.listview_selected("$CONNECTS") {
                (
                    self.form.listview_cell("$CONNECTS", row, 1),
                    self.form.listview_cell("$CONNECTS", row, 3),
                )
            } else {
                (String::new(), String::new())
            }
        };
        if from.is_empty() || to.is_empty() {
            return Err("Select a route in the Routes list first.".to_owned());
        }
        let result = {
            let Some(editor) = self.editor.as_mut() else {
                return Err("world map editor is not open".to_owned());
            };
            editor.save_route(&from, &to)
        };
        match result {
            Ok(report) => {
                self.detect_empty = false;
                if let Some(editor) = &self.editor {
                    self.connections = editor.connections(false);
                }
                self.populate_session_lists();
                self.populate_connections();
                self.populate_route_list();
                self.update_buttons_from_editor();
                self.update_flag_slots();
                if !silent && !self.dialog_suppressed() {
                    self.show_info_key("Success.");
                }
                Ok(report)
            }
            Err(error) => Err(error.to_string()),
        }
    }

    fn add_route_point_internal(&mut self, pixel: MapPixel) -> Result<RoutePoint, String> {
        let result = {
            let Some(editor) = self.editor.as_mut() else {
                return Err("world map editor is not open".to_owned());
            };
            editor.add_route_point(pixel)
        };
        match result {
            Ok(point) => {
                self.populate_route_list();
                self.update_buttons_from_editor();
                self.redraw_map_picture(true);
                if self.form.is_checked("$AUTOSAVE")
                    && self.editor.as_ref().is_some_and(|e| e.autosave)
                {
                    // `$BTSAVEQUIET` after a Ctrl+drag when Autosave is checked.
                    let _ = self.save_route_internal(true);
                }
                Ok(point)
            }
            Err(error) => Err(error.to_string()),
        }
    }

    fn delete_route_points_internal(&mut self, indices: &[usize]) -> usize {
        let removed = {
            let Some(editor) = self.editor.as_mut() else {
                return 0;
            };
            editor.delete_route_points(indices)
        };
        self.populate_route_list();
        self.update_buttons_from_editor();
        self.redraw_map_picture(true);
        removed
    }

    fn reduce_route_internal(&mut self) -> usize {
        let count = {
            let Some(editor) = self.editor.as_mut() else {
                return 0;
            };
            editor.reduce_route()
        };
        self.populate_route_list();
        self.update_buttons_from_editor();
        self.redraw_map_picture(true);
        count
    }

    fn clear_route_internal(&mut self) {
        if let Some(editor) = self.editor.as_mut() {
            editor.clear_route();
        }
        self.populate_route_list();
        self.update_buttons_from_editor();
        self.redraw_map_picture(true);
    }

    // -----------------------------------------------------------------
    // Session operations
    // -----------------------------------------------------------------

    fn add_session_internal(
        &mut self,
        pixel: MapPixel,
        selection: &NewSessionSelection,
    ) -> Result<AddSessionReport, String> {
        let result = {
            let Some(editor) = self.editor.as_mut() else {
                return Err("world map editor is not open".to_owned());
            };
            editor.add_session(&mut self.guid_registry, pixel, selection)
        };
        match result {
            Ok(report) => {
                self.detect_empty = false;
                let connections = self
                    .editor
                    .as_ref()
                    .map(|editor| editor.connections(false))
                    .unwrap_or_default();
                self.connections = connections;
                self.sessions_snapshot();
                self.populate_session_lists();
                self.populate_connections();
                self.populate_route_list();
                self.update_buttons_from_editor();
                self.update_flag_slots();
                self.redraw_map_picture(true);
                Ok(report)
            }
            Err(error) => Err(error.to_string()),
        }
    }

    fn rename_session_internal(
        &mut self,
        guid: &str,
        name: &str,
    ) -> Result<RenameSessionReport, String> {
        let result = {
            let Some(editor) = self.editor.as_mut() else {
                return Err("world map editor is not open".to_owned());
            };
            editor.rename_session(guid, name)
        };
        match result {
            Ok(report) => {
                let connections = self
                    .editor
                    .as_ref()
                    .map(|editor| editor.connections(self.detect_empty))
                    .unwrap_or_default();
                self.connections = connections;
                self.sessions_snapshot();
                self.populate_session_lists();
                self.populate_connections();
                self.populate_route_list();
                self.update_buttons_from_editor();
                self.update_flag_slots();
                Ok(report)
            }
            Err(error) => Err(error.to_string()),
        }
    }

    fn delete_session_internal(&mut self, guid: &str) -> Result<DeleteSessionReport, String> {
        let result = {
            let Some(editor) = self.editor.as_mut() else {
                return Err("world map editor is not open".to_owned());
            };
            editor.delete_session(guid)
        };
        match result {
            Ok(report) => {
                self.detect_empty = false;
                let connections = self
                    .editor
                    .as_ref()
                    .map(|editor| editor.connections(false))
                    .unwrap_or_default();
                self.connections = connections;
                self.sessions_snapshot();
                self.populate_session_lists();
                self.populate_connections();
                self.populate_route_list();
                self.update_buttons_from_editor();
                self.update_flag_slots();
                self.redraw_map_picture(true);
                Ok(report)
            }
            Err(error) => Err(error.to_string()),
        }
    }

    fn reset_sessions_internal(&mut self) -> Result<ResetSessionsReport, String> {
        let result = {
            let Some(editor) = self.editor.as_mut() else {
                return Err("world map editor is not open".to_owned());
            };
            editor.reset_all_custom_sessions()
        };
        match result {
            Ok(report) => {
                self.detect_empty = false;
                self.sync_all_from_editor();
                Ok(report)
            }
            Err(error) => Err(error.to_string()),
        }
    }

    fn toggle_flag_action(&mut self, var: &str) {
        {
            let Some(editor) = self.editor.as_mut() else {
                return;
            };
            match var {
                "$BTFLAGSTOGGLE" => {
                    let on = self.form.is_checked("$BTFLAGSTOGGLE");
                    editor.show_other = on;
                    self.form.set_visible_var("$WMFLAGS1", !on);
                    self.form.set_visible_var("$WMFLAGS2", on);
                }
                "$WMSHOWALL" => editor.show_all = self.form.is_checked("$WMSHOWALL"),
                "$WMAUTOBACK" => editor.auto_reverse = self.form.is_checked("$WMAUTOBACK"),
                _ => {}
            }
        }
        self.detect_empty = false;
        self.connections = self
            .editor
            .as_ref()
            .map(|editor| editor.connections(false))
            .unwrap_or_default();
        self.populate_session_lists();
        self.populate_connections();
        self.update_flag_slots();
    }

    fn detect_empty_action(&mut self) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        self.detect_empty = true;
        self.connections = editor.connections(true);
        self.populate_connections();
    }

    fn toggle_replace_trelawney(&mut self) {
        let checked = self.form.is_checked("$WMREPLACETRELAWNEY");
        let result = {
            let Some(editor) = self.editor.as_mut() else {
                return;
            };
            editor.set_replace_trelawney(checked)
        };
        match result {
            Ok(report) => {
                if let Some(editor) = &self.editor {
                    self.form
                        .set_checked("$WMREPLACETRELAWNEY", editor.replace_trelawney);
                }
                let _ = report;
            }
            Err(error) => {
                if let Some(editor) = &self.editor {
                    self.form
                        .set_checked("$WMREPLACETRELAWNEY", editor.replace_trelawney);
                }
                self.show_error(&error.to_string());
            }
        }
    }

    fn selected_session_row(&self) -> Option<SessionRow> {
        let editor = self.editor.as_ref()?;
        let guid = editor.selected_session.as_deref()?;
        editor
            .sessions()
            .iter()
            .find(|row| row.guid == guid)
            .cloned()
    }

    fn begin_rename_session(&mut self, guid: &str) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let Some(row) = editor.sessions().iter().find(|row| row.guid == guid) else {
            return;
        };
        if !row.custom {
            self.show_notice("Only custom sessions can be renamed.");
            return;
        }
        let default = row.display_name.clone();
        let title = translate(self.lang, "Session name:");
        match build_prompt(&self.resources, self.lang, self.form.hwnd, &title, &default) {
            Ok(prompt) => {
                self.form.enable(false);
                self.prompt = Some(prompt);
                self.prompt_action = Some(PromptAction::RenameSession {
                    guid: guid.to_owned(),
                });
            }
            Err(error) => {
                self.show_error(&format!("Could not open the Session name prompt: {error}"))
            }
        }
    }

    fn begin_rename_selected(&mut self) {
        let Some(row) = self.selected_session_row() else {
            self.show_notice("Select a custom session first.");
            return;
        };
        self.begin_rename_session(&row.guid);
    }

    fn begin_add_session(&mut self, region: SessionRegion) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let Some(pixel) = editor.add_anchor else {
            self.show_notice(
                "Right-click inside the map picture to choose a position for the new session.",
            );
            return;
        };
        if !pixel.is_inside_picture() {
            self.show_notice(
                "Right-click inside the map picture to choose a position for the new session.",
            );
            return;
        }
        let existing: Vec<String> = editor
            .sessions()
            .iter()
            .map(|row| row.display_name.clone())
            .collect();
        let catalog = SessionNameCatalog::load(&self.layout);
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(1);
        let mut default = catalog.suggest(&existing, seed);
        if default.is_empty() {
            default = DEFAULT_SESSION_NAME.to_owned();
        }
        let title = translate(self.lang, "New session name:");
        match build_prompt(&self.resources, self.lang, self.form.hwnd, &title, &default) {
            Ok(prompt) => {
                self.form.enable(false);
                self.prompt = Some(prompt);
                self.prompt_action = Some(PromptAction::AddSession { region, pixel });
            }
            Err(error) => self.show_error(&format!(
                "Could not open the New session name prompt: {error}"
            )),
        }
    }

    fn delete_selected_session_interactive(&mut self) {
        let Some(row) = self.selected_session_row() else {
            self.show_notice("Select a custom session first.");
            return;
        };
        if !row.custom {
            self.show_notice("Only custom sessions can be deleted.");
            return;
        }
        if !self.dialog_suppressed() {
            let question = translate(self.lang, "Are you sure?");
            if message_box(self.form.hwnd, &question, APP_TITLE, 0x24) != 6 {
                return;
            }
        }
        if let Err(error) = self.delete_session_internal(&row.guid) {
            self.show_error(&error);
        } else if !self.dialog_suppressed() {
            self.show_info_key("Success.");
        }
    }

    fn reset_sessions_interactive(&mut self) {
        if !self.dialog_suppressed() {
            let question = translate(self.lang, "Are you sure?");
            if message_box(self.form.hwnd, &question, APP_TITLE, 0x24) != 6 {
                return;
            }
        }
        if let Err(error) = self.reset_sessions_internal() {
            self.show_error(&error);
        }
    }

    fn finish_prompt(&mut self, action: Option<PromptAction>, value: String) {
        match action {
            Some(PromptAction::RenameSession { guid }) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    return;
                }
                if let Err(error) = self.rename_session_internal(&guid, trimmed) {
                    self.show_error(&error);
                }
            }
            Some(PromptAction::AddSession { region, pixel }) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    return;
                }
                let selection = NewSessionSelection {
                    name: trimmed.to_owned(),
                    region,
                    traders: [false; 6],
                    keyboard_shortcut: DEFAULT_SESSION_KEY.to_owned(),
                    layout: None,
                };
                match self.add_session_internal(pixel, &selection) {
                    Ok(_) => {
                        if !self.dialog_suppressed() {
                            self.show_info_key("Success.");
                        }
                    }
                    Err(error) => self.show_error(&error),
                }
            }
            None => {}
        }
    }

    // -----------------------------------------------------------------
    // Save / export / close
    // -----------------------------------------------------------------

    /// Convert the working `world_map_01.xml` back to `world_map_01.fc`
    /// (in-process FileDBReader `hextofc`), keeping the editor open.
    fn save_fc_now(&mut self) -> Result<(bool, PathBuf), String> {
        let Some(editor) = self.editor.as_ref() else {
            return Err("world map editor is not open".to_owned());
        };
        let xml_path = editor.xml_path.clone();
        let fc_path = editor.layout.fc_path();
        if !xml_path.is_file() {
            return Ok((false, fc_path));
        }
        let xml = std::fs::read(&xml_path)
            .map_err(|error| format!("could not read {}: {error}", xml_path.display()))?;
        let fc = xml_to_fc_bytes(&xml).map_err(|error| error.to_string())?;
        std::fs::write(&fc_path, fc)
            .map_err(|error| format!("could not write {}: {error}", fc_path.display()))?;
        Ok((true, fc_path))
    }

    /// F10 / Ctrl+S: save the world map `.fc` and export the session mod's
    /// `assets.xml` ModOps document (validated with
    /// `packaging::validate_export_modops`); `--auto-save` bypasses the Save-As
    /// dialog and confirmation box.
    fn export(&mut self) {
        let Some((asset_path, is_new, default_fc_path)) = self.editor.as_ref().map(|editor| {
            (
                editor.layout.asset_path(),
                editor.sessions().iter().any(|row| row.custom),
                editor.layout.fc_path(),
            )
        }) else {
            self.show_error("World map editor is not open.");
            return;
        };
        let (fc_saved, fc_path, fc_note) = match self.save_fc_now() {
            Ok((saved, path)) => (saved, path, None),
            Err(error) => (false, default_fc_path, Some(error)),
        };
        let assets_xml = if asset_path.is_file() {
            match std::fs::read_to_string(&asset_path) {
                Ok(text) => text,
                Err(error) => {
                    let message = format!("could not read {}: {error}", asset_path.display());
                    self.record_export_error(&message);
                    return;
                }
            }
        } else {
            "<ModOps></ModOps>".to_owned()
        };
        let mut notes = match crate::packaging::validate_export_modops(&assets_xml) {
            Ok(notes) => notes,
            Err(error) => {
                self.record_export_error(&error);
                return;
            }
        };
        if let Some(note) = fc_note {
            notes.push(format!("world map .fc was not saved: {note}"));
        }
        let auto_save = self.opts.auto_save.clone();
        let path = match auto_save.clone() {
            Some(path) => path,
            None => match save_file_dialog(self.form.hwnd, "assets.xml") {
                Some(path) => path,
                None => return,
            },
        };
        match std::fs::write(&path, assets_xml.as_bytes()) {
            Ok(()) => {
                self.export_status = Some(format!(
                    "export_path: {}\nexport_ok: true\nexport_is_new: {is_new}\nexport_fc_saved: {fc_saved}\nexport_fc_path: {}\nexport_notes: {:?}\n",
                    path.display(),
                    fc_path.display(),
                    notes
                ));
                if auto_save.is_some() {
                    return;
                }
                let mut message = format!(
                    "Saved world map export:\n{}\n\nWorld map .fc: {}{}\n",
                    path.display(),
                    fc_path.display(),
                    if fc_saved {
                        " (saved)"
                    } else {
                        " (not rewritten)"
                    }
                );
                if !notes.is_empty() {
                    message.push_str("\nNotes:\n");
                    for note in &notes {
                        message.push_str(&format!("- {note}\n"));
                    }
                }
                message.push_str(
                    "\nMOD packaging, text XML export and 7-Zip session sets are not ported.\n",
                );
                message_box(self.form.hwnd, &message, APP_TITLE, 0x40);
            }
            Err(error) => {
                self.record_export_error(&format!("could not write {}: {error}", path.display()));
            }
        }
    }

    fn record_export_error(&mut self, error: &str) {
        self.export_status = Some(format!("export_ok: false\nexport_error: {error}\n"));
        if self.opts.auto_save.is_none() {
            self.show_error(&format!("Export failed: {error}"));
        }
    }

    fn close_action(&mut self, save_changes: bool) {
        if self.editor.is_none() {
            self.quit = true;
            return;
        }
        if save_changes {
            let _ = self.finish_close(true);
            return;
        }
        let changed = self.editor.as_ref().is_some_and(|editor| editor.changed);
        if changed && !self.dialog_suppressed() {
            let warning = translate(self.lang, "Warning");
            let question = translate(self.lang, "Unsaved changes. Close anyway?");
            if message_box(self.form.hwnd, &question, &warning, 0x24) != 6 {
                return;
            }
        }
        let _ = self.finish_close(false);
    }

    fn finish_close(&mut self, save_changes: bool) -> Result<CloseReport, String> {
        let result = {
            let Some(editor) = self.editor.as_mut() else {
                self.quit = true;
                return Ok(CloseReport::default());
            };
            editor.close(save_changes)
        };
        match result {
            Ok(report) => {
                self.closed = true;
                self.sessions_snapshot();
                self.quit = true;
                if !self.dialog_suppressed() {
                    self.show_info_key("Success.");
                }
                Ok(report)
            }
            Err(error) => {
                self.show_error(&error.to_string());
                Err(error.to_string())
            }
        }
    }

    fn save_set_action(&mut self) {
        // Source 77425–77439: `hextofc` + save `.fc` first, then prompt and
        // `ZIPPACK` the session mod folder. The 7-Zip packaging is not ported.
        if let Err(error) = self.save_fc_now() {
            self.show_error(&format!("Could not save world_map_01.fc: {error}"));
            return;
        }
        self.not_ported("Saving a session set (.7z, ZIPPACK)");
    }

    // -----------------------------------------------------------------
    // Event dispatch
    // -----------------------------------------------------------------

    fn handle_command(&mut self, id: u32, code: u16) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        if self.form.kind_by_control_id(id) == Some(Kind::Tab) {
            return;
        }
        match code {
            0x0300 | 1 => {
                // F60 has no text inputs or combo boxes.
            }
            0 => self.handle_click(var),
            _ => {}
        }
    }

    fn handle_notify(&mut self, id: u32, code: u32) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        let code = code as i32;
        const NM_CLICK: i32 = -2;
        // `LVN_ITEMCHANGED` (0xFFFFFF9B): `$IDHITLIST = $HWNDFROM` in the
        // shared WM_NOTIFY handler; for `$WMLIST` the loop calls
        // `WMDRAW($WMLIST, $WORLDMAPPERGUI, $WMPIC, 1)` (77165–77172), which
        // paints the selected-node ellipse for the new list selection.
        const LVN_ITEMCHANGED: i32 = -101;
        if code == LVN_ITEMCHANGED && var == "$WMLIST" {
            let selected = self.form.listview_selected("$WMLIST");
            let changed = match &mut self.editor {
                Some(editor) => {
                    let clipped = selected.filter(|&row| row < editor.route.len());
                    if editor.selected_route_point != clipped {
                        editor.selected_route_point = clipped;
                        true
                    } else {
                        false
                    }
                }
                None => false,
            };
            if changed {
                self.redraw_map_picture(true);
            }
            return;
        }
        if code != NM_CLICK {
            return;
        }
        match var {
            "$WMFLAGS1" | "$WMFLAGS2" => {
                if let Some(row) = self.form.listview_selected(var) {
                    self.select_session_row(var, row);
                }
            }
            "$CONNECTS" => {
                if let Some(row) = self.form.listview_selected("$CONNECTS") {
                    if let Err(error) = self.select_connection_row(row) {
                        self.show_notice(&error);
                    }
                }
            }
            "$WMLIST" => {
                if let Some(row) = self.form.listview_selected("$WMLIST") {
                    self.select_route_point_row(row);
                }
            }
            _ => {}
        }
    }

    /// Tools menu `$M_DEFGLOBAL`: native `CREATEGLOBALGUI` (F43, 65044–65471).
    fn open_global_settings_dialog(&mut self) {
        let app_dir = crate::settings_ui::settings_app_root(&self.resources);
        let game_dir = modtool_features::settings::Settings::load(&app_dir)
            .map(|load| load.settings.game_path)
            .unwrap_or_default();
        let options = crate::settings_ui::GlobalSettingsOptions::new(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &app_dir,
            &game_dir,
        );
        if let Err(error) = crate::settings_ui::open_global_settings(options) {
            message_box(
                self.form.hwnd,
                &format!("Could not open the start options: {error}"),
                APP_TITLE,
                0x30,
            );
        }
    }

    /// Tools menu `$M_DEFSETTINGS`: native `CREATEABOUTGUI` (F44, 65472–65743).
    fn open_about_dialog(&mut self) {
        let app_dir = crate::settings_ui::settings_app_root(&self.resources);
        let options = crate::settings_ui::AboutOptions::new(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &app_dir,
        );
        if let Err(error) = crate::settings_ui::open_about(options) {
            message_box(
                self.form.hwnd,
                &format!("Could not open the configuration: {error}"),
                APP_TITLE,
                0x30,
            );
        }
    }

    /// Writable sandbox root for the tool dialogs (`@ScriptDir` equivalent;
    /// never the read-only shipped `ModTool_5.5/ModTool` tree).
    fn tool_sandbox_root(&self) -> std::path::PathBuf {
        crate::settings_ui::settings_app_root(&self.resources)
    }

    /// Tools menu `$M_DEFSPLITTER`: native `CREATESPLITASSETSGUI` (F50,
    /// 68571–68690). The dialog gets a writable sandbox `app_dir`
    /// (`<settings-app-root>/split-app`) seeded with the shipped
    /// `bin/assetsplit.txt`, `bin/assetsplit.Backup` and
    /// `bin/used_templates.txt`, so "Edit…" and "Standard" work without
    /// touching the read-only original `bin/`. `source_xml/` inputs are read
    /// from the sandbox when prepared, else read-only from the shipped
    /// `source_xml/` or the live retail extraction (see
    /// `splitter_readonly_source`).
    fn open_splitter_dialog(&mut self) {
        let sandbox = self.tool_sandbox_root().join("split-app");
        let bin = sandbox.join("bin");
        if let Some(shipped) = &self.resources.modtool_dir {
            let source_bin = shipped.join("bin");
            for name in ["assetsplit.txt", "assetsplit.Backup", "used_templates.txt"] {
                let target = bin.join(name);
                let source = source_bin.join(name);
                if !target.exists() && source.is_file() {
                    if std::fs::create_dir_all(&bin).is_ok() {
                        let _ = std::fs::copy(&source, &target);
                    }
                }
            }
        }
        let mut options = crate::split_ui::SplitOptions::new().with_app_dir(&sandbox);
        if !sandbox.join("source_xml").join("assets.xml").is_file() {
            if let Some(source) = splitter_readonly_source(&self.resources, self.lang) {
                options = options.with_source(source);
            }
        }
        let _ =
            crate::split_ui::open_split_assets(self.form.hwnd, self.lang, &self.resources, options);
    }

    /// Tools menu `$M_DEFEMERGENCY`: native `CREATEEMERGENCYGUI` (F41,
    /// 64325–64453). Reads `res/` (`zzzTrigger` template), `EditorFiles/` and
    /// `html/` read-only from the resources; the generated
    /// `<sorter>zzzTrigger` mod is written to the game `mods` folder
    /// ([`crate::paths::game_mods_dir`]), as in the original.
    fn open_emergency_dialog(&mut self) {
        let mods_dir = crate::paths::game_mods_dir(&self.resources);
        let mut options = crate::emergency_ui::EmergencyOptions::new().with_mods_dir(&mods_dir);
        if let Some(res_dir) = &self.resources.res_dir {
            options = options.with_res_dir(res_dir);
        }
        if let Some(editor_files) = &self.resources.editor_files {
            options = options.with_editor_files_dir(editor_files);
        }
        let _ = crate::emergency_ui::open_emergency(
            self.form.hwnd,
            self.lang,
            &self.resources,
            options,
        );
    }

    /// Tools menu `$M_DEFMODMAN` / `$M_DEFCOMPOSE`: native `CREATEMODMANGUI`
    /// (F42, 64454–64892) and `CREATEJOINGUI` (F40, 63742–64170). The dialogs
    /// jump to each other (`$BTJUMPCOMPOSER` / `$BTJUMPMODMAN`), so they are
    /// looped here until one closes. `ModManager` paths live in the writable
    /// sandbox `<settings-app-root>/mod-tools` (game dir `anno/`), never in
    /// the shipped `ModTool_5.5/ModTool/new_mods` or the game `mods` folder
    /// (deviation: read-only original tree).
    fn open_mod_tools_dialog(&mut self, start_manager: bool) {
        seed_sandbox_bonus_mods(&self.resources);
        let manager = mod_tools_manager(&self.resources, self.lang);
        let mut manager_page = start_manager;
        loop {
            if manager_page {
                let options = crate::modman_ui::ModManOptions::new(manager.clone());
                match crate::modman_ui::mod_manager(
                    self.form.hwnd,
                    self.lang,
                    &self.resources,
                    options,
                ) {
                    Some(crate::modman_ui::ModManExit::Composer) => manager_page = false,
                    _ => break,
                }
            } else {
                let options = crate::modman_ui::ComposerOptions::new(manager.clone());
                match crate::modman_ui::mod_composer(
                    self.form.hwnd,
                    self.lang,
                    &self.resources,
                    options,
                ) {
                    Some(crate::modman_ui::ComposerExit::ModManager) => manager_page = true,
                    _ => break,
                }
            }
        }
    }

    /// Tools menu `$M_DEFICONLIB`: native `GENICONLIB` (52234-52237).
    fn open_icon_library_dialog(&mut self) {
        let library = icon_library_from_resources(&self.resources);
        if let Some(report) = crate::icon_ui::select_and_generate_icon_library(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &library,
        ) {
            let message = format!(
                "Icon library written: {} icons copied ({} DDS converted); skipped: {} without text, {} without template, {} unclassified, {} missing source; {} failed.",
                report.copied.len(),
                report
                    .copied
                    .iter()
                    .filter(|icon| icon.converted_dds)
                    .count(),
                report.skipped_no_text.len(),
                report.skipped_no_template.len(),
                report.skipped_unclassified.len(),
                report.skipped_missing_source.len(),
                report.failed.len(),
            );
            self.show_notice(&message);
        }
    }

    /// Tools menu `$M_DEFGUIDMGR`: native `CREATEGUIDMGR` (F47, 67854–67975).
    fn open_guid_manager_dialog(&mut self) {
        let options = guid_manager_options(self.form.hwnd, self.lang, &self.resources);
        crate::guid_ui::create_guid_manager(options, &self.resources);
    }

    /// Tools menu `$M_DEFFERTILITY`: native `CREATEFERTILITYGUI` (F29,
    /// 58707–58795).
    fn open_fertility_dialog(&mut self) {
        let options = fertility_options(self.form.hwnd, self.lang, &self.resources);
        if let Err(error) = crate::fertility_ui::create_fertility_gui(options, &self.resources) {
            message_box(
                self.form.hwnd,
                &format!("Could not open the Fertility Editor: {error}"),
                APP_TITLE,
                0x30,
            );
        }
    }

    /// Tools menu `$M_IGNOREMODS` / `$BTSHOWIGNORE`: native `CREATEIGNOREGUI`
    /// (F27, 58370–58471; 67592–67593). On OK the caller refreshes the build
    /// menu (`UPDATEMENUPREVIEW`, 58463).
    fn open_ignore_mods_dialog(&mut self) {
        let options = crate::ignore_ui::IgnoreModsOptions::sandbox(
            self.form.hwnd,
            self.lang,
            &self.resources,
        );
        if crate::ignore_ui::create_ignore_gui(options, &self.resources) {
            self.refresh_after_build_menu_change();
        }
    }

    fn build_menu_writable_context(&self) -> crate::buildmenu_ui::BuildMenuContext {
        // Writable work root `target/tmp/buildmenu-ui` from `from_resources`;
        // reads use the shipped EditorFiles read-only.
        crate::buildmenu_ui::BuildMenuContext::from_resources(&self.resources, self.lang)
    }

    fn build_menu_current_guid(&self) -> String {
        self.form.text("$IGUID").trim().to_owned()
    }

    fn build_menu_current_name(&self) -> String {
        self.form.text("$INAME").trim().to_owned()
    }

    /// `$IBUILDMENUGUID`, `$MENUARR[$LASTBUTTONPRESSED]` (`$HLASTBUTTON`) and
    /// `_ISCHECKED($CMENUPOSITION)` (`0` before, `1` after, `2` replace).
    fn build_menu_host_state(&self) -> (String, String, modtool_features::buildmenu::InsertMode) {
        let host_menu = self.form.text("$IBUILDMENUGUID").trim().to_owned();
        let host_item = self.form.text("$HLASTBUTTON").trim().to_owned();
        let insert_mode = modtool_features::buildmenu::InsertMode::from_flag(i64::from(
            self.form.check_state("$CMENUPOSITION"),
        ));
        (host_menu, host_item, insert_mode)
    }

    fn refresh_after_build_menu_change(&mut self) {
        // The World Map editor has no live build-menu list/preview
        // (`UPDATEBUILDMENUS`/`UPDATEMENUPREVIEW` are Farm/Factory/Public
        // widgets in the source).
    }

    fn after_new_menu(&mut self, outcome: crate::buildmenu_ui::NewMenuOutcome) {
        // The blocking wrapper does not expose `$HASCHANGED`; refresh unless
        // the dialog refused to load the object (`NoGuid`).
        if outcome.needs_refresh(true) {
            self.refresh_after_build_menu_change();
        }
    }

    fn after_new_prod_chain(&mut self, outcome: crate::buildmenu_ui::NewProdChainOutcome) {
        if outcome.needs_refresh(true) {
            self.refresh_after_build_menu_change();
        }
    }

    /// Tools menu `$M_DEFBUILDMENU`: native `CREATEBUILDMENUGUI` (F63,
    /// 78249–78546; 52250–52251).
    fn open_build_menu_pager(&mut self) {
        let options = crate::buildmenu_ui::BuildMenuPagerOptions {
            parent: Some(self.form.hwnd),
            current_guid: self.build_menu_current_guid(),
            ..Default::default()
        };
        let _ = crate::buildmenu_ui::create_build_menu_gui(
            &self.resources,
            self.lang,
            self.build_menu_writable_context(),
            options,
        );
    }

    /// Tools menu `$M_BM_ADDSUBMENU`: `CREATENEWMENU(parent, hostMenu,
    /// hostItem, currentGuid, 0)` (71769–71770).
    fn open_build_menu_add_submenu(&mut self) {
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        let current_guid = self.build_menu_current_guid();
        let options = crate::buildmenu_ui::NewMenuOptions {
            parent: Some(self.form.hwnd),
            host_menu,
            host_item,
            force_guid: (!current_guid.is_empty()).then(|| current_guid.clone()),
            exclusive: false,
            new: false,
            current_guid,
            current_name: self.build_menu_current_name(),
            insert_mode,
            ..Default::default()
        };
        let outcome = crate::buildmenu_ui::create_new_menu(
            &self.resources,
            self.lang,
            self.build_menu_writable_context(),
            options,
        );
        self.after_new_menu(outcome);
    }

    /// Tools menu `$M_BM_ADDPRODCHAIN`: `CREATENEWPRODCHAIN(parent, hostMenu,
    /// hostItem, currentGuid, 0)` (71771–71772).
    fn open_build_menu_add_prod_chain(&mut self) {
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        let current_guid = self.build_menu_current_guid();
        let options = crate::buildmenu_ui::NewProdChainOptions {
            parent: Some(self.form.hwnd),
            host_menu,
            host_item,
            force_guid: (!current_guid.is_empty()).then(|| current_guid.clone()),
            exclusive: false,
            new: false,
            current_guid,
            current_name: self.build_menu_current_name(),
            insert_mode,
            ..Default::default()
        };
        let outcome = crate::buildmenu_ui::create_new_prod_chain(
            &self.resources,
            self.lang,
            self.build_menu_writable_context(),
            options,
        );
        self.after_new_prod_chain(outcome);
    }

    /// Tools menu `$M_BM_EDITMENU`: "Clone this menu object..." (71773–71780)
    /// → `CREATENEWPRODCHAIN(parent, host, sel, sel, 0)` for a `ProductionChain`
    /// or `CREATENEWMENU(parent, host, sel, sel, 0)` for a
    /// `ConstructionCategory` selected in the build-menu preview.
    fn open_build_menu_edit_menu(&mut self) {
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        if host_item.is_empty() {
            message_box(
                self.form.hwnd,
                "Select a custom menu or production-chain entry first.",
                APP_TITLE,
                0x40,
            );
            return;
        }
        let context = self.build_menu_writable_context();
        let template = context
            .assets
            .template(&host_item)
            .ok()
            .flatten()
            .unwrap_or_default();
        let current_guid = self.build_menu_current_guid();
        let current_name = self.build_menu_current_name();
        match template.as_str() {
            "ProductionChain" => {
                let options = crate::buildmenu_ui::NewProdChainOptions {
                    parent: Some(self.form.hwnd),
                    host_menu,
                    host_item: host_item.clone(),
                    force_guid: Some(host_item.clone()),
                    exclusive: false,
                    new: false,
                    current_guid,
                    current_name,
                    insert_mode,
                    ..Default::default()
                };
                let outcome = crate::buildmenu_ui::create_new_prod_chain(
                    &self.resources,
                    self.lang,
                    context,
                    options,
                );
                self.after_new_prod_chain(outcome);
            }
            "ConstructionCategory" => {
                let options = crate::buildmenu_ui::NewMenuOptions {
                    parent: Some(self.form.hwnd),
                    host_menu,
                    host_item: host_item.clone(),
                    force_guid: Some(host_item.clone()),
                    exclusive: false,
                    new: false,
                    current_guid,
                    current_name,
                    insert_mode,
                    ..Default::default()
                };
                let outcome = crate::buildmenu_ui::create_new_menu(
                    &self.resources,
                    self.lang,
                    context,
                    options,
                );
                self.after_new_menu(outcome);
            }
            _ => {}
        }
    }

    /// Tools menu `$M_BM_SUBMENUS`: `CREATENEWMENU(..., NEW = 0)` when custom
    /// menus exist, else `NEW = 1` (71781–71786; `NEWMENU_GETMODS(..., 1)`).
    fn open_build_menu_custom_submenus(&mut self) {
        let context = self.build_menu_writable_context();
        let has_custom = modtool_features::buildmenu::new_menu_get_mods(
            &context.layout,
            &context.names,
            None,
            true,
        )
        .map(|list| list.count() > 0)
        .unwrap_or(false);
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        let current_guid = self.build_menu_current_guid();
        let options = crate::buildmenu_ui::NewMenuOptions {
            parent: Some(self.form.hwnd),
            host_menu,
            host_item,
            force_guid: None,
            exclusive: false,
            new: !has_custom,
            current_guid,
            current_name: self.build_menu_current_name(),
            insert_mode,
            ..Default::default()
        };
        let outcome =
            crate::buildmenu_ui::create_new_menu(&self.resources, self.lang, context, options);
        self.after_new_menu(outcome);
    }

    /// Tools menu `$M_BM_PRODCHAINS`: `CREATENEWPRODCHAIN(..., NEW = 0)` when
    /// custom chains exist, else `NEW = 1` (71787–71792).
    fn open_build_menu_custom_prod_chains(&mut self) {
        let context = self.build_menu_writable_context();
        let has_custom = modtool_features::buildmenu::new_prodchains_get_mods(
            &context.layout,
            &context.names,
            None,
            true,
        )
        .map(|list| list.count() > 0)
        .unwrap_or(false);
        let (host_menu, host_item, insert_mode) = self.build_menu_host_state();
        let current_guid = self.build_menu_current_guid();
        let options = crate::buildmenu_ui::NewProdChainOptions {
            parent: Some(self.form.hwnd),
            host_menu,
            host_item,
            force_guid: None,
            exclusive: false,
            new: !has_custom,
            current_guid,
            current_name: self.build_menu_current_name(),
            insert_mode,
            ..Default::default()
        };
        let outcome = crate::buildmenu_ui::create_new_prod_chain(
            &self.resources,
            self.lang,
            context,
            options,
        );
        self.after_new_prod_chain(outcome);
    }

    /// Tools menu `$M_BM_DELCUSTOMMENU`: `DELCUSTOMMENU($ID)` (52340–52362,
    /// 71767–71768) removes the selected entry from the custom host menus.
    fn open_build_menu_delete_custom(&mut self) {
        let (host_menu, host_item, _) = self.build_menu_host_state();
        if host_item.is_empty() {
            message_box(
                self.form.hwnd,
                "Select a custom menu entry first.",
                APP_TITLE,
                0x40,
            );
            return;
        }
        let context = self.build_menu_writable_context();
        match modtool_features::buildmenu::delete_custom_menu(
            &context.layout,
            &host_menu,
            &host_item,
        ) {
            Ok(report) => {
                if report.chains_updated || report.menus_updated {
                    self.refresh_after_build_menu_change();
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not remove the custom menu entry: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Tools menu `$DEFXMLSEARCH` / F8: native `FILTERXML` (F54, 70818–71286).
    /// Preset files are writable copies under `<settings-app-root>/filterxml/`
    /// seeded from the shipped `res/filter_all.txt` / `filter_all.Backup`.
    fn open_xml_search_dialog(&mut self) {
        let dir = self.tool_sandbox_root().join("filterxml");
        let presets = dir.join("filter_all.txt");
        let backup = dir.join("filter_all.Backup");
        let result = {
            let options =
                crate::search_ui::FilterXmlOptions::new(&presets, &backup, None, &self.texts);
            crate::search_ui::filter_xml(self.form.hwnd, self.lang, &self.resources, &options)
        };
        match result {
            crate::search_ui::FilterXmlResult::OpenAsset(guid) => {
                self.load_search_result_guid(&guid);
            }
            crate::search_ui::FilterXmlResult::ImportObject => {
                self.import_object_action();
            }
            crate::search_ui::FilterXmlResult::Cancelled => {}
        }
    }

    /// `IMPORTOBJECT()` (49386–49394): `QUICKLOAD("", "*", 2, 0, $PARENT)`
    /// through the shared blocking picker; the chosen GUID runs the
    /// Product-style `LOADOBJECT` path ([`Self::load_search_result_guid`]).
    fn import_object_action(&mut self) {
        let picked = if let Some(guid) = self.import_pick.take() {
            Some(guid)
        } else {
            match crate::quickload::pick_import_object(
                self.form.hwnd,
                self.lang,
                &self.resources,
                self.resources.editor_files.as_deref(),
                None,
                &self.texts,
            ) {
                Ok(guid) => guid,
                Err(error) => {
                    self.show_notice(&format!("Could not open the import picker: {error}"));
                    None
                }
            }
        };
        if let Some(guid) = picked {
            self.load_search_result_guid(&guid);
        }
    }

    /// `LOADOBJECT($RES)` (72105–72174): sessions of the loaded world map are
    /// selected directly. Any other searched/imported GUID whose template
    /// belongs to one of the five main editors is handed off through
    /// `app::request_load_guid` + editor switch (`app::run` passes it as the
    /// next editor's `--guid`); everything else gets an honest notice.
    fn load_search_result_guid(&mut self, guid: &str) {
        let trimmed = guid.trim();
        let known = self
            .known_sessions
            .iter()
            .chain(self.other_sessions.iter())
            .any(|row| row.guid == trimmed);
        if known {
            self.select_session_guid(trimmed);
            return;
        }
        if let Some(kind) = crate::app::cross_editor_kind_for_guid(
            None,
            self.resources.editor_files.as_deref(),
            trimmed,
            EditorKind::WorldMap,
        ) {
            crate::app::request_load_guid(trimmed);
            self.request_editor(kind);
            return;
        }
        self.show_notice(&format!(
            "Asset {trimmed} is not a session of the loaded world map."
        ));
    }

    /// Tools menu `$M_HIST_DEL` / `$M_HIST_SHOW` (58571–58606): native history
    /// panel (`open_history`, F28). Workspace directory is the writable sandbox
    /// `<settings_app_root>/history/Workspace`; the history stack is seeded
    /// with the selected session GUID and the lookup covers the loaded session
    /// rows (the World Map editor does not accumulate a history stack yet —
    /// partial parity). A confirmed row selects the session via
    /// `load_search_result_guid`.
    fn open_history_dialog(&mut self) {
        let guid = self
            .editor
            .as_ref()
            .and_then(|editor| editor.selected_session.clone())
            .unwrap_or_default();
        let mut lookup = crate::history_ui::MemoryLookup::new();
        for row in self.known_sessions.iter().chain(self.other_sessions.iter()) {
            lookup.insert(&row.guid, &row.display_name, "Session", "");
        }
        if !guid.trim().is_empty()
            && self
                .known_sessions
                .iter()
                .chain(self.other_sessions.iter())
                .all(|row| row.guid != guid)
        {
            lookup.insert(&guid, &self.texts.text_for_id(&guid), "Session", "");
        }
        let mut history = modtool_features::history::History::new();
        if !guid.trim().is_empty() {
            history.add(guid.trim());
        }
        let workspace = self.tool_sandbox_root().join("history").join("Workspace");
        let options = crate::history_ui::HistoryOptions::new()
            .with_workspace_dir(workspace)
            .with_current_guid(guid.clone())
            .with_history(history)
            .with_lookup(Box::new(lookup));
        if let Some(result) =
            crate::history_ui::open_history(self.form.hwnd, self.lang, &self.resources, options)
        {
            let load_guid = result.load_guid.trim().to_owned();
            if !load_guid.is_empty() && load_guid != guid {
                self.load_search_result_guid(&load_guid);
            }
        }
    }

    fn handle_menu_command(&mut self, id: u32) {
        let Some(var) = self.form.menu_var_by_id(id) else {
            return;
        };
        match var {
            "$M_BM_ADDMODERATE" => self.begin_add_session(SessionRegion::Moderate),
            "$M_BM_ADDCOLONY" => self.begin_add_session(SessionRegion::Colony01),
            "$M_BM_ADDARCTIC" => self.begin_add_session(SessionRegion::Arctic),
            "$M_BM_ADDAFRICA" => self.not_ported("Add Enbesan session (disabled in source)"),
            "$M_BM_DELETE" => self.delete_selected_session_interactive(),
            "$M_BM_RENAME" => self.begin_rename_selected(),
            "$M_DEFWORLDMAPPER" => {}
            "$M_DEFPRODUCT" | "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$M_HIST_DEL" | "$M_HIST_SHOW" => self.open_history_dialog(),
            "$M_DEFCOMPOSE" => self.open_mod_tools_dialog(false),
            "$M_DEFMODMAN" => self.open_mod_tools_dialog(true),
            "$M_DEFFERTILITY" => self.open_fertility_dialog(),
            "$M_DEFGLOBAL" => self.open_global_settings_dialog(),
            "$M_DEFGUIDMGR" => self.open_guid_manager_dialog(),
            "$M_DEFEMERGENCY" => self.open_emergency_dialog(),
            "$M_IGNOREMODS" => self.open_ignore_mods_dialog(),
            "$M_DEFSPLITTER" => self.open_splitter_dialog(),
            "$M_DEFICONLIB" => self.open_icon_library_dialog(),
            "$M_DEFSETTINGS" => self.open_about_dialog(),
            "$M_DEFBUILDMENU" => self.open_build_menu_pager(),
            "$M_BM_ADDSUBMENU" => self.open_build_menu_add_submenu(),
            "$M_BM_ADDPRODCHAIN" => self.open_build_menu_add_prod_chain(),
            "$M_BM_EDITMENU" => self.open_build_menu_edit_menu(),
            "$M_BM_SUBMENUS" => self.open_build_menu_custom_submenus(),
            "$M_BM_PRODCHAINS" => self.open_build_menu_custom_prod_chains(),
            "$M_BM_DELCUSTOMMENU" => self.open_build_menu_delete_custom(),
            _ => {}
        }
    }

    fn handle_click(&mut self, var: &str) {
        match var {
            "$BTSAVE" => {
                if let Err(error) = self.save_route_internal(false) {
                    self.show_error(&error);
                }
            }
            "$BTSAVEQUIET" => {
                let _ = self.save_route_internal(true);
            }
            "$BTCLOSE" => self.close_action(false),
            "$BTSAVECLOSE" => self.close_action(true),
            "$BTDELETE" => {
                let indices = self.form.listview_selected_rows("$WMLIST");
                if !indices.is_empty() {
                    self.delete_route_points_internal(&indices);
                }
            }
            "$BTREDUCE" => {
                self.reduce_route_internal();
            }
            "$BTCLEAR" => self.clear_route_internal(),
            "$BTRENAME" => self.begin_rename_selected(),
            "$BTDELSESSION" => self.delete_selected_session_interactive(),
            "$BTRESET" => self.reset_sessions_interactive(),
            "$BTSAVESET" => self.save_set_action(),
            "$BTLOADSET" => self.not_ported("Loading a session set (.7z, ZIPUNPACK)"),
            "$BTHELPREPLACETRELAWNEY" => self.open_help("#trelawney"),
            "$BTFLAGSTOGGLE" | "$WMSHOWALL" | "$WMAUTOBACK" => self.toggle_flag_action(var),
            "$WMREPLACETRELAWNEY" => self.toggle_replace_trelawney(),
            "$DETECTEMPTY" => self.detect_empty_action(),
            "$AUTOSAVE" => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.autosave = self.form.is_checked("$AUTOSAVE");
                }
            }
            "$FLAGS[0]" | "$FLAGLABELS[0]" => {
                if let Some(guid) = self.flag_slots[0].guid.clone() {
                    self.select_session_guid(&guid);
                }
            }
            "$FLAGS[$FLAGCOUNT]" | "$FLAGLABELS[$FLAGCOUNT]" => {
                if let Some(guid) = self.flag_slots[1].guid.clone() {
                    self.select_session_guid(&guid);
                }
            }
            "$WMEXPEDITIONS[0]" | "$WMEXPEDITIONLABELS[0]" => {
                if let Some(guid) = self.expedition_slot.guid.clone() {
                    self.select_session_guid(&guid);
                }
            }
            "$WMPIC" => {
                // Source 77120–77130: left click hit-tests the flag buttons.
                // A click on the picture repaints it (`WMDRAW(..., 1)`), so
                // the map is redrawn for the current `$WMLIST` state.
                if let Some((cx, cy)) = self.cursor_client_pos() {
                    if let Some(guid) = self.flag_at_window(cx, cy) {
                        self.select_session_guid(&guid);
                        return;
                    }
                }
                self.redraw_map_picture(true);
            }
            "$BTMINIMIZE" => self.form.minimize(),
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFWORLDMAPPER" => {}
            "$DEFTOOLS" => {
                if let Some(command) = self.form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object_action(),
            _ => {}
        }
    }

    fn handle_context_menu(&mut self, _target: isize) {
        // Source 77053–77091: right click while the window is active sets the
        // add-session anchor from the cursor, hit-tests flags, then shows the
        // session popup menu at the cursor.
        let Some((cx, cy)) = self.cursor_client_pos() else {
            return;
        };
        let pixel = MapPixel::new(cx - MAP_PICTURE_OFFSET_X, cy - MAP_PICTURE_OFFSET_Y);
        if !pixel.is_inside_picture() {
            return;
        }
        if let Some(editor) = self.editor.as_mut() {
            editor.add_anchor = Some(pixel);
        }
        if let Some(guid) = self.flag_at_window(cx, cy) {
            self.select_session_guid(&guid);
        }
        // SESSIONMENUS 76775–76781 / LOADGLOBALIMAGES 43345–43352: the four
        // add-session items carry the 32×32 region flag bitmaps
        // (`$ICO_FLAG0..3`); the popup helper clears and frees them after the
        // menu closes.
        let bitmaps = global_menu_bitmap_pairs(
            &self.resources,
            &self.form,
            &SESSION_MENU_BITMAP_FILES,
            32,
            32,
        );
        if let Some(command) =
            self.form
                .show_menu_var_with_bitmaps("$MSESSIONCONTEXT", true, &bitmaps)
        {
            self.handle_menu_command(command);
        }
    }

    fn handle_key(&mut self, vk: u32, ctrl: bool) {
        // CHECKKEYBOARD 52123–52187 (shared shortcuts) + F7 language switch.
        match vk {
            0x70 /* F1 */ => self.request_editor(EditorKind::Product),
            0x71 /* F2 */ => self.request_editor(EditorKind::Farm),
            0x72 /* F3 */ => self.request_editor(EditorKind::Factory),
            0x73 /* F4 */ => self.request_editor(EditorKind::Item),
            0x74 /* F5 */ => self.request_editor(EditorKind::Vehicle),
            0x75 /* F6 */ => self.request_editor(EditorKind::Public),
            0x76 /* F7 */ => self.switch_language(),
            0x77 /* F8 */ => self.open_xml_search_dialog(),
            0x78 /* F9 */ => self.import_object_action(),
            0x79 /* F10 */ => self.export(),
            0x4F /* O */ if ctrl => {
                self.import_object_action();
            }
            0x53 /* S */ if ctrl => self.export(),
            _ => {}
        }
    }

    fn dispatch(&mut self, event: UiEvent) {
        if self.prompt.is_some() {
            self.dispatch_prompt(event);
            return;
        }
        if self.dispatch_html(event) {
            return;
        }
        self.dispatch_main(event);
    }

    /// Route events for the in-process help panel (`INFOBOX` → `HtmlPanel`):
    /// panel button clicks/close go through `HtmlPanel::handle_event`; `Esc`
    /// while the panel is visible closes it; the panel is dropped when hidden.
    /// Returns `true` when the event was consumed by the panel.
    fn dispatch_html(&mut self, event: UiEvent) -> bool {
        let Some(panel) = self.html.as_mut() else {
            return false;
        };
        let panel_hwnd = panel.hwnd() as isize;
        let belongs = matches!(
            event,
            UiEvent::Command { window, .. }
                | UiEvent::Close { window }
                | UiEvent::Destroyed { window }
                if window == panel_hwnd
        );
        if belongs {
            let command = panel.handle_event(event);
            let website = matches!(command, Some(HtmlCommand::Website));
            let hide = matches!(command, Some(HtmlCommand::Hide))
                || matches!(event, UiEvent::Destroyed { .. });
            if website {
                let _ = panel.open_website();
            }
            if hide && let Some(panel) = self.html.take() {
                panel.close();
            }
            return true;
        }
        if panel.is_visible() && matches!(event, UiEvent::Key { vk, .. } if vk == 0x1B) {
            if let Some(panel) = self.html.take() {
                panel.close();
            }
            return true;
        }
        false
    }

    fn dispatch_prompt(&mut self, event: UiEvent) {
        let Some(prompt) = self.prompt.as_mut() else {
            return;
        };
        prompt.handle_event(event);
        if prompt.done {
            let prompt = self.prompt.take().expect("prompt");
            let accepted = prompt.accepted;
            let value = prompt.value.clone();
            let action = self.prompt_action.take();
            self.form.enable(true);
            self.form.foreground();
            if accepted {
                self.finish_prompt(action, value);
            }
        }
    }

    fn dispatch_main(&mut self, event: UiEvent) {
        match event {
            UiEvent::Close { window } if window == self.form.hwnd as isize => {
                self.close_action(false);
            }
            UiEvent::Destroyed { window } if window == self.form.hwnd as isize => {
                self.quit = true;
            }
            UiEvent::Command { window, id, code } if window == self.form.hwnd as isize => {
                self.handle_command(id, code);
            }
            UiEvent::MenuCommand { window, id } if window == self.form.hwnd as isize => {
                self.handle_menu_command(id);
            }
            UiEvent::Notify { window, id, code } if window == self.form.hwnd as isize => {
                self.handle_notify(id, code);
            }
            UiEvent::ContextMenu { window, target } if window == self.form.hwnd as isize => {
                self.handle_context_menu(target);
            }
            UiEvent::Key { vk, ctrl, .. } => self.handle_key(vk, ctrl),
            _ => {}
        }
    }

    pub fn run_loop(&mut self) -> Option<EditorKind> {
        let deadline = self
            .opts
            .auto_close_ms
            .map(|ms| self.started + Duration::from_millis(ms));
        loop {
            if self.opts.exit_after_bind && self.bound_once && !self.report_written {
                self.write_report();
            }
            if self.opts.exit_after_bind && self.bound_once {
                self.quit = true;
            }
            if self.quit {
                break;
            }
            if let Some(deadline) = deadline {
                if Instant::now() >= deadline {
                    self.write_report();
                    self.quit = true;
                    break;
                }
            }
            if let Some(error) = self.load_error.clone()
                && !self.load_error_reported
                && !self.dialog_suppressed()
            {
                self.load_error_reported = true;
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the world map editor:\n{error}"),
                    APP_TITLE,
                    0x30,
                );
            }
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
        if let Some(prompt) = self.prompt.take() {
            drop(prompt);
        }
        if let Some(panel) = self.html.take() {
            panel.close();
        }
        self.write_report();
        self.next_editor
    }

    // -----------------------------------------------------------------
    // Notices / shell helpers
    // -----------------------------------------------------------------

    fn not_ported(&self, feature: &str) {
        let message = format!("{feature} is not ported yet.");
        if self.dialog_suppressed() {
            eprintln!("{message}");
            return;
        }
        message_box(self.form.hwnd, &message, APP_TITLE, 0x40);
    }

    fn show_notice(&mut self, message: &str) {
        self.last_notice = Some(message.to_owned());
        if self.dialog_suppressed() {
            eprintln!("{message}");
            return;
        }
        message_box(self.form.hwnd, message, APP_TITLE, 0x40);
    }

    fn show_error(&mut self, message: &str) {
        self.last_notice = Some(message.to_owned());
        if self.dialog_suppressed() {
            eprintln!("{message}");
            return;
        }
        message_box(self.form.hwnd, message, APP_TITLE, 0x30);
    }

    fn show_info_key(&mut self, key: &str) {
        let message = translate(self.lang, key);
        self.last_notice = Some(message.clone());
        if self.dialog_suppressed() {
            return;
        }
        message_box(self.form.hwnd, &message, APP_TITLE, 0x40);
    }

    fn request_editor(&mut self, editor: EditorKind) {
        self.next_editor = Some(editor);
        self.quit = true;
    }

    /// `INFOBOX($TAG, $_X, $_Y)` (68268–68274): in-process native `HtmlPanel`
    /// (F49 `html_ui`), opened lazily and reused for later anchors. The panel
    /// renders the shipped `html/<lang>/modtool.htm` (German fallback) as
    /// plain text and keeps its own honest fallback message when the file is
    /// missing; no external browser is launched.
    fn open_help(&mut self, anchor: &str) {
        if self.html.is_none() {
            let options = HtmlPanelOptions {
                lang: self.lang,
                ..HtmlPanelOptions::default()
            };
            match HtmlPanel::open(options, &self.resources) {
                Ok(panel) => self.html = Some(panel),
                Err(error) => {
                    self.show_error(&format!(
                        "Could not open the help viewer (INFOBOX): {error}"
                    ));
                    return;
                }
            }
        }
        if let Some(panel) = self.html.as_mut() {
            panel.info_box(anchor);
        }
    }

    /// Cursor position relative to the top-left of `$WORLDMAPPERGUI`
    /// (`MouseCoordMode = 0`, `MouseGetPos()` 77055 / 77061). The form is a
    /// borderless `WS_POPUP`, so the window rect origin equals the client
    /// origin; `GetCursorPos - GetWindowRect` avoids a GDI import.
    fn cursor_client_pos(&self) -> Option<(i32, i32)> {
        let mut point: POINT = unsafe { std::mem::zeroed() };
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return None;
        }
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        if unsafe { GetWindowRect(self.form.hwnd, &mut rect) } == 0 {
            return None;
        }
        Some((point.x - rect.left, point.y - rect.top))
    }

    fn flag_at_window(&self, client_x: i32, client_y: i32) -> Option<String> {
        for slot in &self.flag_slots {
            if !slot.visible {
                continue;
            }
            let Some((wx, wy)) = slot.window_pos else {
                continue;
            };
            let left = wx - 18;
            let top = wy - 40;
            if client_x > left && client_x < left + 36 && client_y > top && client_y < top + 40 {
                return slot.guid.clone();
            }
        }
        None
    }

    // -----------------------------------------------------------------
    // Language switch
    // -----------------------------------------------------------------

    fn switch_language(&mut self) {
        // The help panel holds translated chrome/content; close it so the
        // next `INFOBOX` reopens it in the new language (source SETLANG).
        if let Some(panel) = self.html.take() {
            panel.close();
        }
        let new_lang = match self.lang {
            Lang::English => Lang::German,
            Lang::German => Lang::English,
        };
        let new_texts = self.resources.load_texts(new_lang).unwrap_or_default();
        let Ok(spec) = form_data_extra::form(FORM_ID).ok_or_else(|| "missing F60".to_owned())
        else {
            return;
        };
        let new_form = match NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            &self.resources,
            new_lang,
            CreateOptions {
                position: match (self.opts.x, self.opts.y) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => None,
                },
                owner: None,
                manual_guid: self.opts.manual_guid,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        ) {
            Ok(form) => form,
            Err(error) => {
                self.show_error(&format!("Language switch failed: {error}"));
                return;
            }
        };
        let old_form = std::mem::replace(&mut self.form, new_form);
        drop(old_form);
        self.lang = new_lang;
        self.texts = new_texts;
        self.initialise_controls();
        if self.editor.is_some() {
            let names = base_names(&self.resources, self.lang);
            if let Some(editor) = self.editor.as_mut() {
                editor.set_base_names(names);
                if editor.xml_path.is_file() {
                    if let Err(error) = editor.reload_model() {
                        self.show_error(&format!("Could not reload the world map: {error}"));
                    }
                }
            }
        }
        self.form.show();
        self.sync_all_from_editor();
    }

    // -----------------------------------------------------------------
    // Inspection report (`--dump-report`)
    // -----------------------------------------------------------------

    fn build_report(&self) -> String {
        let mut out = String::new();
        out.push_str("ModTool native Win32 GUI inspection report\n");
        out.push_str("runtime: Rust + windows-sys (Win32 FFI), no AutoIt/.NET/egui\n");
        out.push_str("editor: World Map (WorldMap)\n");
        out.push_str(&format!("window_title: {WINDOW_TITLE}\n"));
        out.push_str(&format!("language: {:?}\n", self.lang));
        out.push_str(&format!("form_id: {FORM_ID}\n"));
        out.push_str("function: WORLDMAPPER\n");
        out.push_str("inventory_total: 64\n");
        out.push_str("skipped_instances: 10\n");
        out.push_str("skipped_kinds: {\"ListViewItem\": 10}\n");
        out.push_str(&format!("editor_open: {}\n", self.editor.is_some()));
        out.push_str(&format!("closed: {}\n", self.closed));
        out.push_str(&format!(
            "dialog_suppressed: {}\n",
            self.dialog_suppressed()
        ));
        out.push_str(&format!("game_dir: {}\n", self.layout.game_dir().display()));
        out.push_str(&format!("app_dir: {}\n", self.layout.app_dir().display()));
        if let Some(error) = &self.load_error {
            out.push_str(&format!("load_error: {error}\n"));
        }
        out.push_str(&format!("texts_entries: {}\n", self.texts.len()));

        let form = &self.form;
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        let mut client: RECT = unsafe { std::mem::zeroed() };
        unsafe {
            GetWindowRect(form.hwnd, &mut rect);
            GetClientRect(form.hwnd, &mut client);
        }
        let style = unsafe { GetWindowLongPtrW(form.hwnd, GWL_STYLE) as u32 };
        let exstyle = unsafe { GetWindowLongPtrW(form.hwnd, GWL_EXSTYLE) as u32 };
        out.push_str(&format!(
            "main_window: rect=({}, {}, {}, {}) client={}x{} style=0x{style:08X} exstyle=0x{exstyle:08X} visible={}\n",
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            client.right - client.left,
            client.bottom - client.top,
            form.is_visible()
        ));
        let children = crate::native::inspect::children(form.hwnd);
        out.push_str(&format!("main_child_windows: {}\n", children.len()));
        let mut by_class: BTreeMap<String, usize> = BTreeMap::new();
        for child in &children {
            *by_class.entry(child.class.clone()).or_default() += 1;
        }
        out.push_str(&format!("main_classes: {by_class:?}\n"));
        out.push_str("\n# main native controls (HWND order, with AutoIt instance/source line)\n");
        for child in &children {
            let id = child.id as u32;
            let var = form.var_by_control_id(id).unwrap_or("");
            let instance = form.instance_by_control_id(id).unwrap_or("");
            let text = unsafe {
                let hwnd = child.hwnd as HWND;
                let len = GetWindowTextLengthW(hwnd);
                let mut buffer = vec![0u16; len.max(0) as usize + 1];
                let copied = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
                String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
            };
            let font = crate::native::inspect::font_face(child.hwnd as HWND)
                .map(|(face, height)| format!("{face} {height}"))
                .unwrap_or_default();
            let visible = unsafe { IsWindowVisible(child.hwnd as HWND) != 0 };
            out.push_str(&format!(
                "{instance}\t{var}\tclass={}\tid={}\tstyle=0x{:08X}\trect=({},{},{},{})\tvisible={}\ttext={:?}\tfont={:?}\n",
                child.class,
                child.id,
                child.style,
                child.rect.0,
                child.rect.1,
                child.rect.2,
                child.rect.3,
                visible,
                text,
                font
            ));
        }
        if let Some(editor) = &self.editor {
            out.push_str("\n# bound editor state\n");
            out.push_str(&format!(
                "session_mod_dir: {}\n",
                editor.layout.session_mod_dir().display()
            ));
            out.push_str(&format!("fc_path: {}\n", editor.layout.fc_path().display()));
            out.push_str(&format!(
                "xml_path: {}\n",
                editor.layout.xml_path().display()
            ));
            out.push_str(&format!("xml_exists: {}\n", editor.xml_path.is_file()));
            out.push_str(&format!(
                "asset_path: {}\n",
                editor.layout.asset_path().display()
            ));
            out.push_str(&format!("sessions: {}\n", editor.sessions().len()));
            out.push_str(&format!("known_sessions: {}\n", self.known_sessions.len()));
            out.push_str(&format!("other_sessions: {}\n", self.other_sessions.len()));
            out.push_str(&format!("splines: {}\n", editor.model.splines.len()));
            out.push_str(&format!(
                "model_warnings: {}\n",
                editor.model.warnings.len()
            ));
            for (index, row) in editor.sessions().iter().enumerate() {
                let region = editor.session_region(&row.guid).ok().flatten();
                let flag = editor.flag_icon(&row.guid);
                out.push_str(&format!(
                    "session[{index}]: guid={} name={:?} raw={:?} x={} y={} z={} known={} custom={} region={:?} flag={flag}\n",
                    row.guid,
                    row.display_name,
                    row.raw_name,
                    row.x,
                    row.y,
                    row.z,
                    row.known,
                    row.custom,
                    region
                ));
            }
            out.push_str(&format!(
                "selected_session: {:?}\n",
                editor.selected_session
            ));
            let selected_region = editor
                .selected_session
                .as_deref()
                .map(|guid| editor.session_region(guid).ok().flatten());
            out.push_str(&format!("selected_session_region: {selected_region:?}\n"));
            out.push_str(
                "session_dialog_defaults: traders=[false, false, false, false, false, false] keyboard_shortcut=\"Keypad 7\" layout=None (name via GETUSERVALUE prompt; full GETSESSIONNAME dialog not ported)\n",
            );
            if let Some(connection) = &editor.selected_connection {
                out.push_str(&format!(
                    "selected_connection: {} ({} -> {})\n",
                    connection.spline_name, connection.from_guid, connection.to_guid
                ));
            } else {
                out.push_str("selected_connection: None\n");
            }
            out.push_str(&format!("route_points: {}\n", editor.route.len()));
            out.push_str(&format!(
                "selected_route_point: {:?}\n",
                editor.selected_route_point
            ));
            match build_draw_plan(&editor.route, editor.selected_route_point) {
                Ok(plan) => {
                    out.push_str(&format!(
                        "draw_segments: {} marker: {}\n",
                        plan.segments.len(),
                        plan.marker.is_some()
                    ));
                }
                Err(error) => out.push_str(&format!("draw_plan_error: {error}\n")),
            }
            out.push_str(&format!(
                "auto_reverse: {}\nautosave: {}\nshow_all: {}\nshow_other: {}\nreplace_trelawney: {}\nreduce_splines: {}\nchanged: {}\n",
                editor.auto_reverse,
                editor.autosave,
                editor.show_all,
                editor.show_other,
                editor.replace_trelawney,
                editor.reduce_splines,
                editor.changed
            ));
            out.push_str(&format!("last_save: {:?}\n", editor.last_save));
            out.push_str(&format!("add_anchor: {:?}\n", editor.add_anchor));
            out.push_str(&format!("detect_empty: {}\n", self.detect_empty));
            out.push_str(&format!("connections: {}\n", self.connections.len()));
            for (index, row) in self.connections.iter().enumerate() {
                out.push_str(&format!(
                    "connection[{index}]: spline={} from={} to={} from_name={:?} to_name={:?} approx={} missing={}\n",
                    row.spline_name,
                    row.from_guid,
                    row.to_guid,
                    row.from_name,
                    row.to_name,
                    row.approximation_points,
                    row.missing_approximation
                ));
            }
            for (index, slot) in self.flag_slots.iter().enumerate() {
                out.push_str(&format!(
                    "flag_slot[{index}]: button={} label={} guid={:?} visible={} pos={:?}\n",
                    slot.button_var, slot.label_var, slot.guid, slot.visible, slot.window_pos
                ));
            }
            out.push_str(&format!(
                "expedition_slot: button={} label={} guid={:?} visible={} pos={:?}\n",
                self.expedition_slot.button_var,
                self.expedition_slot.label_var,
                self.expedition_slot.guid,
                self.expedition_slot.visible,
                self.expedition_slot.window_pos
            ));
        }
        out.push_str(&format!(
            "list_wmflags1_rows: {}\n",
            form.listview_count("$WMFLAGS1")
        ));
        out.push_str(&format!(
            "list_wmflags2_rows: {}\n",
            form.listview_count("$WMFLAGS2")
        ));
        out.push_str(&format!(
            "list_connections_rows: {}\n",
            form.listview_count("$CONNECTS")
        ));
        out.push_str(&format!(
            "list_route_rows: {}\n",
            form.listview_count("$WMLIST")
        ));
        out.push_str(&format!(
            "selected_route_point_row: {:?}\n",
            form.listview_selected("$WMLIST")
        ));
        out.push_str(&format!(
            "wmdraw_painted: {}\nwmdraw_erase_count: {}\nwmdraw_base_picture: {}\n",
            self.painted_picture.is_some(),
            self.picture_erase_count,
            self.base_picture.is_some()
        ));
        if let Some(status) = &self.export_status {
            out.push_str("\n# export (test helper)\n");
            out.push_str(status);
        }
        if let Some(notice) = &self.last_notice {
            out.push_str(&format!("\n# last notice\nnotice: {notice:?}\n"));
        }
        out
    }

    fn write_report(&mut self) {
        if self.report_written {
            return;
        }
        let Some(path) = self.opts.dump_report.clone() else {
            self.report_written = true;
            return;
        };
        self.report_written = true;
        let report = self.build_report();
        let _ = std::fs::write(&path, report);
    }

    // -----------------------------------------------------------------
    // Test helpers (integration tests use these directly)
    // -----------------------------------------------------------------

    /// The live native form (for reading controls / simulating clicks).
    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    /// Test/evidence instrumentation: the in-process help panel, if open.
    #[doc(hidden)]
    pub fn test_help_panel(&self) -> Option<&HtmlPanel> {
        self.html.as_ref()
    }

    /// Test/evidence instrumentation: dispatch one UI event through the app.
    #[doc(hidden)]
    pub fn test_dispatch(&mut self, event: UiEvent) {
        self.dispatch(event);
    }

    /// The open world-map controller, when loaded.
    pub fn test_editor(&self) -> Option<&WorldMapEditor> {
        self.editor.as_ref()
    }

    /// The same inspection report `--dump-report` writes.
    pub fn test_report(&self) -> String {
        self.build_report()
    }

    /// Last prompted/error informational message (tests avoid modal boxes).
    pub fn test_last_notice(&self) -> Option<&str> {
        self.last_notice.as_deref()
    }

    /// Test/evidence instrumentation: canned result for the next import
    /// picker call (`quickload::pick_import_object`, without opening the
    /// modal dialog).
    #[doc(hidden)]
    pub fn test_set_import_result(&mut self, guid: &str) {
        self.import_pick = Some(guid.to_owned());
    }

    /// `<FLAGS slot>` mapping snapshot.
    pub fn test_flag_slots(&self) -> Vec<FlagSlotSnapshot> {
        self.flag_slots
            .iter()
            .map(|slot| FlagSlotSnapshot {
                button_var: slot.button_var,
                label_var: slot.label_var,
                guid: slot.guid.clone(),
                visible: slot.visible,
                window_pos: slot.window_pos,
            })
            .collect()
    }

    /// `<WMEXPEDITIONS slot>` mapping snapshot.
    pub fn test_expedition_slot(&self) -> (&'static str, Option<String>, bool, Option<(i32, i32)>) {
        (
            self.expedition_slot.button_var,
            self.expedition_slot.guid.clone(),
            self.expedition_slot.visible,
            self.expedition_slot.window_pos,
        )
    }

    /// Current `$CONNECTS` cache.
    pub fn test_connections(&self) -> &[ConnectionRow] {
        &self.connections
    }

    /// Current known / other session caches.
    pub fn test_session_rows(&self) -> (&[SessionRow], &[SessionRow]) {
        (&self.known_sessions, &self.other_sessions)
    }

    /// Re-sync every control from the backend editor.
    pub fn test_refresh(&mut self) {
        self.sync_all_from_editor();
    }

    pub fn test_switch_language(&mut self) {
        self.switch_language();
    }

    pub fn test_click(&mut self, var: &str) {
        self.handle_click(var);
    }

    pub fn test_check(&mut self, var: &str, checked: bool) {
        self.form.set_checked(var, checked);
        self.handle_click(var);
    }

    pub fn test_menu(&mut self, var: &str) {
        if let Some(id) = self.form.menu_items.get(var).copied() {
            self.handle_menu_command(id);
        }
    }

    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }

    pub fn test_context_at(&mut self, pixel: MapPixel) -> Option<String> {
        if !pixel.is_inside_picture() {
            return None;
        }
        if let Some(editor) = self.editor.as_mut() {
            editor.add_anchor = Some(pixel);
        }
        let cx = pixel.x + MAP_PICTURE_OFFSET_X;
        let cy = pixel.z + MAP_PICTURE_OFFSET_Y;
        if let Some(guid) = self.flag_at_window(cx, cy) {
            self.select_session_guid(&guid);
            return Some(guid);
        }
        None
    }

    pub fn test_select_session(&mut self, guid: &str) -> bool {
        let exists = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.sessions().iter().any(|row| row.guid == guid));
        if !exists {
            return false;
        }
        self.select_session_guid(guid)
    }

    pub fn test_select_connection_row(&mut self, row: usize) -> Result<LoadedRoute, String> {
        self.select_connection_row(row)
    }

    pub fn test_select_route_row(&mut self, row: usize) {
        self.select_route_point_row(row);
    }

    pub fn test_add_route_point(&mut self, pixel: MapPixel) -> Result<RoutePoint, String> {
        self.add_route_point_internal(pixel)
    }

    pub fn test_delete_route_points(&mut self, indices: &[usize]) -> usize {
        self.delete_route_points_internal(indices)
    }

    pub fn test_reduce_route(&mut self) -> usize {
        self.reduce_route_internal()
    }

    pub fn test_clear_route(&mut self) {
        self.clear_route_internal();
    }

    pub fn test_save_route(&mut self) -> Result<RouteSaveReport, String> {
        self.save_route_internal(true)
    }

    pub fn test_add_session(
        &mut self,
        name: &str,
        region: SessionRegion,
        pixel: MapPixel,
    ) -> Result<AddSessionReport, String> {
        let selection = NewSessionSelection {
            name: name.to_owned(),
            region,
            traders: [false; 6],
            keyboard_shortcut: DEFAULT_SESSION_KEY.to_owned(),
            layout: None,
        };
        self.test_add_session_with(&selection, pixel)
    }

    pub fn test_add_session_with(
        &mut self,
        selection: &NewSessionSelection,
        pixel: MapPixel,
    ) -> Result<AddSessionReport, String> {
        self.add_session_internal(pixel, selection)
    }

    pub fn test_rename_session(
        &mut self,
        guid: &str,
        name: &str,
    ) -> Result<RenameSessionReport, String> {
        self.rename_session_internal(guid, name)
    }

    pub fn test_delete_session(&mut self, guid: &str) -> Result<DeleteSessionReport, String> {
        self.delete_session_internal(guid)
    }

    pub fn test_reset_sessions(&mut self) -> Result<ResetSessionsReport, String> {
        self.reset_sessions_internal()
    }

    /// Export to `path` bypassing the Save-As dialog; returns `export_status`.
    pub fn test_export_to(&mut self, path: &Path) -> Option<String> {
        let previous = self.opts.auto_save.replace(path.to_path_buf());
        self.export();
        self.opts.auto_save = previous;
        self.export_status.clone()
    }

    /// Close the editor saving (`true`) or discarding (`false`) without a
    /// confirmation box; returns the backend `CloseReport`.
    pub fn test_close(&mut self, save_changes: bool) -> Result<CloseReport, String> {
        self.finish_close(save_changes)
    }

    /// Last RGBA image uploaded to `$WMPIC` by `WMDRAW` (`None` before the
    /// first dynamic paint or when the base JPEG could not be decoded).
    pub fn test_picture_image(&self) -> Option<&RgbaImage> {
        self.painted_picture.as_ref()
    }

    /// Cached decoded `res/WorldMap.jpg` base picture (loaded lazily by the
    /// first `WMDRAW` paint).
    pub fn test_base_picture(&self) -> Option<&RgbaImage> {
        self.base_picture.as_ref()
    }

    /// Number of `WMDRAW(..., 1)` erase paints performed so far.
    pub fn test_picture_erase_count(&self) -> u64 {
        self.picture_erase_count
    }

    /// Test/evidence instrumentation: run `WMDRAW` with an explicit `$ERASE`
    /// flag (`false` = incremental `WMDRAW(..., 0)` from the drag loop).
    pub fn test_redraw_picture(&mut self, erase: bool) {
        self.redraw_map_picture(erase);
    }
}

/// Read-only `SOURCE_XML` inputs for the Asset Splitter when the sandbox has no
/// prepared `source_xml/`: prefer the shipped `source_xml/`, else the live
/// retail extraction (`target/retail-current`, `extract-latest` layout).
/// Mirrors `split_ui::derive_split_source` (including the `texts_german.xml`
/// fallback) and never writes to these locations.
fn splitter_readonly_source(
    resources: &Resources,
    lang: Lang,
) -> Option<modtool_anno::legacy_split::LocalSource> {
    let language = match lang {
        Lang::English => "english",
        Lang::German => "german",
    };
    if let Some(dir) = &resources.modtool_dir {
        let root = dir.join("source_xml");
        if root.join("assets.xml").is_file() {
            let mut texts = root.join(format!("texts_{language}.xml"));
            if !texts.is_file() {
                let german = root.join("texts_german.xml");
                if german.is_file() {
                    texts = german;
                }
            }
            let texts = if texts.is_file() { Some(texts) } else { None };
            return Some(modtool_anno::legacy_split::LocalSource {
                assets: root.join("assets.xml"),
                templates: root.join("templates.xml"),
                properties: root.join("properties.xml"),
                texts,
            });
        }
    }
    if let Some(workspace) = &resources.workspace_root {
        let retail = workspace.join("target").join("retail-current");
        let assets = retail.join("data33/data/config/export/main/asset/assets.xml");
        if assets.is_file() {
            let mut texts = retail.join(format!("data33/data/config/gui/texts_{language}.xml"));
            if !texts.is_file() {
                let german = retail.join("data33/data/config/gui/texts_german.xml");
                if german.is_file() {
                    texts = german;
                }
            }
            let texts = if texts.is_file() { Some(texts) } else { None };
            return Some(modtool_anno::legacy_split::LocalSource {
                assets,
                templates: retail.join("data27/data/config/export/main/asset/templates.xml"),
                properties: retail.join("data31/data/config/export/main/asset/properties.xml"),
                texts,
            });
        }
    }
    None
}

/// `ModManager` rooted in the writable tool sandbox
/// (`<settings-app-root>/mod-tools`, game dir `anno/`), never the shipped
/// `ModTool_5.5/ModTool/new_mods` or the user's game `mods` folder (deviation:
/// keeps the read-only original tree hash-identical).
fn mod_tools_manager(
    resources: &Resources,
    lang: Lang,
) -> modtool_features::modmanager::ModManager {
    let root = crate::settings_ui::settings_app_root(resources).join("mod-tools");
    let anno = crate::paths::game_dir(resources);
    let language = match lang {
        Lang::English => "english",
        Lang::German => "german",
    };
    let mut manager =
        modtool_features::modmanager::ModManager::new(&root, &anno).with_language(language);
    // The folder every editor exports to, so new mods show up in the manager.
    manager.new_mods_dir = crate::paths::new_mods_dir(resources);
    manager
}

/// Seed the shipped bundled `res/BonusMods` into the writable `mod-tools`
/// sandbox once, so source mode 3 of the MOD manager lists the bundled bonus
/// mods without reading or writing the read-only shipped tree.
fn seed_sandbox_bonus_mods(resources: &Resources) {
    let sandbox = crate::settings_ui::settings_app_root(resources)
        .join("mod-tools")
        .join("res")
        .join("BonusMods");
    if sandbox.exists() {
        return;
    }
    let Some(shipped) = &resources.modtool_dir else {
        return;
    };
    let source = shipped.join("res").join("BonusMods");
    if source.is_dir() {
        let _ = copy_sandbox_tree(&source, &sandbox);
    }
}

/// Recursive copy used to seed the writable tool sandbox from read-only
/// shipped resources. Never overwrites existing sandbox files.
fn copy_sandbox_tree(source: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_sandbox_tree(&from, &to)?;
        } else if entry.file_type()?.is_file() && !to.exists() {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Opening options for `CREATEGUIDMGR` (F47) in the writable MOD-tools
/// sandbox: `new_mods` is shared with the MOD composer (`$M_DEFMODMAN` /
/// `$M_DEFCOMPOSE`) and the fertility editor, and `guids.cache` lives in the
/// sandbox `Temp/` — never the shipped `ModTool_5.5/ModTool` tree.
fn guid_manager_options(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> crate::guid_ui::GuidManagerOptions {
    let root = crate::settings_ui::settings_app_root(resources).join("mod-tools");
    crate::guid_ui::GuidManagerOptions {
        parent,
        lang,
        new_mods_dir: root.join("new_mods"),
        cache_path: root.join("Temp").join("guids.cache"),
        suppress_dialogs: false,
    }
}

/// Opening options for `CREATEFERTILITYGUI` (F29): the module's sandbox
/// layout keeps the pristine `EditorFiles/Fertility` template read-only from
/// the resources, while the working copy, `new_mods` and the auto-install game
/// `mods` folder live in the writable `<settings-app-root>/mod-tools` sandbox
/// (deviation: the original installed into `$GGANNOPATH\mods`; the shipped
/// tree and the user's game folder stay untouched).
fn fertility_options(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> crate::fertility_ui::FertilityOptions {
    let root = crate::settings_ui::settings_app_root(resources).join("mod-tools");
    let mut options = crate::fertility_ui::FertilityOptions::sandbox(parent, lang, resources);
    options.layout.work_dir = root.join("Temp").join("Fertility");
    options.layout.new_mods_dir = crate::paths::new_mods_dir(resources);
    options.layout.game_mods_dir = Some(crate::paths::game_mods_dir(resources));
    // `$G_AUTOINSTALL` (38377, default 1) from the settings INI.
    options.auto_install = modtool_features::settings::Settings::load(
        &crate::settings_ui::settings_app_root(resources),
    )
    .map(|load| load.settings.auto_install)
    .unwrap_or(true);
    options
}
