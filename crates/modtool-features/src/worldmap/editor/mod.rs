//! The state behind the World Map window.

use super::*;

mod close;
mod open;
mod route;
mod sessions;

pub use close::*;
pub use route::*;
pub use sessions::*;

/// GUI-ready controller for the world-map / Sessions editor (`WORLDMAPPER`).
///
/// It owns the working files, the parsed model, the selected session/route and
/// implements every AutoIt button handler as a method. All edits are written
/// immediately (atomic asset/text writes; `AssetFix`-equivalent spline writes);
/// `world_map_01.fc` is only rewritten by [`WorldMapEditor::close`] with
/// `save_changes = true`, exactly like `BTSAVECLOSE`/`BTSAVE`.
///
/// Opening converts `world_map_01.fc` → `world_map_01.xml` and keeps
/// `.fc.last`/`assets.xml.last` backups for the discard path. Use
/// [`WorldMapEditor::open`], then drive the GUI with
/// [`WorldMapEditor::select_session`], [`WorldMapEditor::connections`], etc.
#[derive(Debug, Clone)]
pub struct WorldMapEditor {
    /// Layout/paths.
    pub layout: WorldMapLayout,
    base_names: NameTable,
    mod_texts: BTreeMap<String, String>,
    names: NameTable,
    /// Converted XML file currently being edited.
    pub xml_path: PathBuf,
    /// Effective name table (base names plus session-mod texts).
    pub asset: Document,
    /// Parsed world-map model (refreshed after every structural edit).
    pub model: WorldMapModel,
    /// `$CHANGED`: unsaved world-map/asset edits exist.
    pub changed: bool,
    /// `$G_REPLACE_TRELAWNEY`.
    pub replace_trelawney: bool,
    /// `$WMAUTOBACK` (checked by default).
    pub auto_reverse: bool,
    /// `$WMSHOWALL`.
    pub show_all: bool,
    /// `$BTFLAGSTOGGLE` ("Show other").
    pub show_other: bool,
    /// `$G_REDUCE_SPLINES` (default 1): reduce loaded routes to 64 points.
    pub reduce_splines: bool,
    /// `$AUTOSAVE` checkbox (checked by default): the GUI calls
    /// [`WorldMapEditor::save_route`] after a drag when this is set
    /// (`BTSAVEQUIET`).
    pub autosave: bool,
    /// Selected session GUID.
    pub selected_session: Option<String>,
    /// Selected route connection.
    pub selected_connection: Option<ConnectionRef>,
    /// Current route waypoints (`$WMLIST`).
    pub route: Vec<RoutePoint>,
    /// Whether the session-mod asset file existed when the editor opened.
    asset_existed_at_open: bool,
    /// Last route-save report.
    pub last_save: Option<RouteSaveReport>,
    /// Files touched by create/delete/replace operations: the bytes they had
    /// when first touched, or `None` when they did not exist. Restored by
    /// [`WorldMapEditor::close`] with `save_changes = false` so discarding
    /// changes cannot lose deleted maps or leave orphaned created files.
    file_backups: BTreeMap<PathBuf, Option<Vec<u8>>>,
    /// Contents of every `texts_*.xml` file when the editor opened.
    text_backups: BTreeMap<PathBuf, Option<Vec<u8>>>,
    /// Session-mod text entries when the editor opened.
    mod_texts_at_open: BTreeMap<String, String>,
}
