//! Integration tests for the AutoIt world-map / Sessions backend port.
//!
//! English-only. Real-data tests use the bundled ModTool resources under
//! `ModTool_5.5/ModTool` read-only and write only beneath a temporary `mods`
//! directory; they skip gracefully when the data is absent.

mod create;
mod cycle;
mod discard;
mod fc;
mod geometry;
mod model;
mod open;
mod route;
mod sessions;
mod trelawney;
mod wmdraw;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_features::buildmenu::NameTable;
use modtool_features::research::xml_select_value;
use modtool_features::worldmap::{
    BASE_SESSION_REGIONS, ConnectOptions, CreateSessionRequest, MapPixel, NewSessionDialog,
    NewSessionSelection, RoutePoint, SESSION_GUID_BASE, SESSION_TRADERS, SessionNameCatalog,
    SessionPeer, SessionRegion, TransferPeer, WMDRAW_LINE_PEN_ARGB, WMDRAW_LINE_PEN_SIGNED,
    WMDRAW_MARKER_DIAMETER, WMDRAW_PEN_WIDTH, WMDRAW_SELECT_PEN_ARGB, WMDRAW_SELECT_PEN_SIGNED,
    WorldMapEditor, WorldMapError, WorldMapLayout, build_world_map_model, calc_x, calc_z,
    create_session, disable_alien_sessions, draw_worldmap_routes, fc_to_xml_bytes,
    find_alien_sessions, flag_icon_for_region, flag_icon_for_session, get_direction, get_distance,
    get_duration, get_session_region, layout_preview, new_session_fill, random_session_name,
    recalc_x, recalc_z, refresh_connects, route_point_from_pixel, thin_route,
    worldmap_route_points, xml_to_fc_bytes,
};
use modtool_mods::GuidRegistry;
use modtool_tools::common::read_document;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn app_root() -> PathBuf {
    repo_root().join("ModTool_5.5/ModTool")
}

fn real_app_available() -> bool {
    app_root()
        .join(
            "res/Sessions/[Sessions] ModTool/data/graphics/ui/3d_objects/world_map/world_map_01.fc",
        )
        .is_file()
        && app_root()
            .join("res/Sessions/Moderate/Bermudas.a7t")
            .is_file()
}

fn fc_path() -> PathBuf {
    app_root().join(
        "res/Sessions/[Sessions] ModTool/data/graphics/ui/3d_objects/world_map/world_map_01.fc",
    )
}

/// A layout writing into a temporary Anno `mods` directory while reading the
/// bundled `res` tree read-only.
fn real_layout() -> Option<(tempfile::TempDir, WorldMapLayout)> {
    if !real_app_available() {
        return None;
    }
    let temp = tempfile::tempdir().expect("tempdir");
    let game = temp.path().join("Anno1800");
    fs::create_dir_all(game.join("mods")).expect("mods dir");
    let layout = WorldMapLayout::new(&game, app_root());
    Some((temp, layout))
}

fn base_names() -> NameTable {
    let mut names = NameTable::new();
    names.insert("180023", "Old World");
    names.insert("180025", "New World");
    names.insert("180045", "Arctic");
    names.insert("112132", "Enbesa");
    names.insert("110934", "Cape Trelawney");
    names
}

fn all_names(editor: &WorldMapEditor) -> NameTable {
    let mut names = editor.names().clone();
    for row in editor.sessions() {
        if !row.known {
            names.insert(row.guid.clone(), format!("Session {}", row.guid));
        }
    }
    names
}

fn select(doc: &Document, xpath: &str) -> String {
    xml_select_value(doc, xpath)
        .expect("xpath")
        .unwrap_or_default()
}

fn read_xml(path: &Path) -> Document {
    read_document(path).expect("read XML")
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).expect("read text file")
}

fn session_names(editor: &WorldMapEditor) -> Vec<String> {
    editor
        .sessions()
        .iter()
        .map(|row| row.guid.clone())
        .collect()
}

fn asset_modop_count(asset: &Document, xpath: &str) -> usize {
    let root = asset.root_element().expect("root");
    modtool_tools::xpath::select_nodes(asset, root, xpath)
        .map(|nodes| nodes.len())
        .unwrap_or(0)
}
