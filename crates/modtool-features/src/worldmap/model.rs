//! Sessions, routes and positions.

use super::*;

/// The four session regions supported by the editor (radio buttons 0–3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionRegion {
    /// Old World / `Moderate`.
    Moderate,
    /// New World / `Colony01`.
    Colony01,
    /// Arctic.
    Arctic,
    /// Enbesa / `Africa`.
    Africa,
}

impl SessionRegion {
    /// Radio order (`GETSESSIONNAME` default-region switch, source 78047–78064).
    pub const ALL: [SessionRegion; 4] =
        [Self::Moderate, Self::Colony01, Self::Arctic, Self::Africa];

    /// Case-normalised folder name under `res/Sessions` and the
    /// `GETSESSIONNAME` return string (`"Moderate"`, `"Colony01"`, `"Arctic"`,
    /// `"Africa"`).
    pub const fn dir_name(self) -> &'static str {
        match self {
            Self::Moderate => "Moderate",
            Self::Colony01 => "Colony01",
            Self::Arctic => "Arctic",
            Self::Africa => "Africa",
        }
    }

    /// Lower-case key used by `GETSESSIONREGION` callers.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Moderate => "moderate",
            Self::Colony01 => "colony01",
            Self::Arctic => "arctic",
            Self::Africa => "africa",
        }
    }

    /// Radio label (`GT("Moderate")`, `GT("Colony01")`, `GT("Arctic")`,
    /// `GT("Africa")`).
    pub const fn label(self) -> &'static str {
        self.dir_name()
    }

    /// Session asset template (`CREATESESSION` source 77623–77631 with the
    /// Enbesa fix: `SessionSouthAmerica`, matching retail session 112132).
    pub const fn template_name(self) -> &'static str {
        match self {
            Self::Moderate => "SessionModerate",
            Self::Colony01 => "SessionSouthAmerica",
            Self::Arctic => "SessionArctic",
            Self::Africa => "SessionSouthAmerica",
        }
    }

    /// `WorldMapAsset` CFG path (source 77664–77672).
    pub const fn world_map_asset(self) -> &'static str {
        match self {
            Self::Moderate => "data/graphics/ui/3d_objects/world_map/clickable_moderate_01.cfg",
            Self::Colony01 => {
                "data/graphics/ui/3d_objects/world_map/clickable_south_america_01.cfg"
            }
            Self::Arctic => "data/graphics/ui/3d_objects/world_map/clickable_colony_03.cfg",
            Self::Africa => "data/graphics/ui/3d_objects/world_map/clickable_africa_01.cfg",
        }
    }

    /// Explicit `Session/Region` asset GUID, when the session writes one
    /// (Arctic `160001`, Enbesa `114327`; source 77642–77646).
    pub const fn region_asset_guid(self) -> Option<&'static str> {
        match self {
            Self::Arctic => Some(ARCTIC_REGION_GUID),
            Self::Africa => Some(AFRICA_REGION_GUID),
            Self::Moderate | Self::Colony01 => None,
        }
    }

    /// Flag image for the region.
    pub const fn flag_icon(self) -> &'static str {
        match self {
            Self::Moderate => "flag_moderate.bmp",
            Self::Colony01 => "flag_colony01.bmp",
            Self::Arctic => "flag_arctic.bmp",
            Self::Africa => "flag_africa.bmp",
        }
    }

    /// Radio index `0..=3` (`GETSESSIONNAME($DEFREGION)`).
    pub const fn index(self) -> usize {
        match self {
            Self::Moderate => 0,
            Self::Colony01 => 1,
            Self::Arctic => 2,
            Self::Africa => 3,
        }
    }

    /// Parse the radio index (`$DEFREGION`).
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Moderate),
            1 => Some(Self::Colony01),
            2 => Some(Self::Arctic),
            3 => Some(Self::Africa),
            _ => None,
        }
    }

    /// Parse a region key or label case-insensitively.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "moderate" => Some(Self::Moderate),
            "colony01" => Some(Self::Colony01),
            "arctic" => Some(Self::Arctic),
            "africa" => Some(Self::Africa),
            _ => None,
        }
    }
}

/// One session dummy row (`$WMFLAGS1` / `$WMFLAGS2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    /// Dummy `<Name>` as stored (for example `180023_0`).
    pub raw_name: String,
    /// Session GUID after removing the `_0` dummy suffix.
    pub guid: String,
    /// `TEXTFORID(guid)`; equal to `guid` when no name is known.
    pub display_name: String,
    /// Dummy `Position/x`.
    pub x: String,
    /// Dummy `Position/y` (read but unused by the map maths).
    pub y: String,
    /// Dummy `Position/z`.
    pub z: String,
    /// `true` when `TEXTFORID` resolved a name other than the GUID (the
    /// original `WMFLAGS1` list).
    pub known: bool,
    /// `true` when the GUID is in the mod range (`>= 1,400,000,000`).
    pub custom: bool,
}

impl SessionRow {
    /// X/Z coordinates as numbers with a structured error on malformed text.
    pub fn coordinates(&self) -> Result<(f64, f64), WorldMapError> {
        let x = parse_coordinate(&self.x, &format!("session {} x", self.guid))?;
        let z = parse_coordinate(&self.z, &format!("session {} z", self.guid))?;
        Ok((x, z))
    }

    /// Position on the map picture; add [`MAP_PICTURE_OFFSET_X`] and
    /// [`MAP_PICTURE_OFFSET_Y`] for the window.
    pub fn map_point(&self) -> Result<(f64, f64), WorldMapError> {
        let (x, z) = self.coordinates()?;
        Ok((recalc_x(x), recalc_z(z)))
    }
}

/// One `SplineData` key/value pair (`<k>` followed by `<v>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplineInfo {
    /// Spline name (`FROM_TO`).
    pub name: String,
    /// GUID before the underscore.
    pub from_guid: String,
    /// GUID after the underscore.
    pub to_guid: String,
    /// `TEXTFORID(from_guid)`.
    pub from_name: String,
    /// `TEXTFORID(to_guid)`.
    pub to_name: String,
    /// `true` when a matching `<v>` record exists.
    pub has_record: bool,
    /// `ApproximationPoints/i` in document order (the points `readSplines`
    /// reads and `WMDRAW` draws).
    pub approximation_points: Vec<RoutePoint>,
}

/// Parsed world-map model: session dummies, spline connections and warnings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldMapModel {
    /// All session dummy rows in XML order.
    pub sessions: Vec<SessionRow>,
    /// All spline keys in XML order.
    pub splines: Vec<SplineInfo>,
    /// Non-fatal parse notes (skipped incomplete dummies/splines).
    pub warnings: Vec<String>,
}

pub(super) fn first_child_text(document: &Document, node: NodeId, name: &str) -> Option<String> {
    document
        .child(node, name)
        .map(|child| csharp_inner_text(document, child))
}

fn parse_route_points(document: &Document, container: NodeId) -> Vec<RoutePoint> {
    let mut points = Vec::new();
    for item in document.children_named(container, "i") {
        let Some(x) = first_child_text(document, item, "x") else {
            continue;
        };
        let Some(z) = first_child_text(document, item, "z") else {
            continue;
        };
        points.push(RoutePoint::new(x.trim(), z.trim()));
    }
    points
}

/// Parse the FC XML document into a [`WorldMapModel`].
///
/// Dummies without `Name` or `Position/x|y|z` are skipped with a warning (the
/// legacy loop skipped row creation). A spline `<k>` must split into exactly
/// two non-empty parts on `_` and is included even when its `<v>` is missing
/// (so `DETECT` can mark it red). A missing `<SplineData>` is an error, as the
/// editor cannot function without it.
pub fn build_world_map_model(
    document: &Document,
    names: &NameTable,
) -> Result<WorldMapModel, WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("world map XML has no root element".to_owned()))?;
    let mut model = WorldMapModel::default();

    for dummy in xpath::select_nodes(document, root, "//Dummies/i")? {
        let Some(raw_name) = first_child_text(document, dummy, "Name") else {
            model.warnings.push("skipped dummy without Name".to_owned());
            continue;
        };
        let raw_name = raw_name.trim().to_owned();
        if raw_name.is_empty() {
            model
                .warnings
                .push("skipped dummy with empty Name".to_owned());
            continue;
        }
        let position = document.child(dummy, "Position");
        let (x, y, z) = match position {
            Some(position) => (
                first_child_text(document, position, "x"),
                first_child_text(document, position, "y"),
                first_child_text(document, position, "z"),
            ),
            None => (None, None, None),
        };
        let (Some(x), Some(y), Some(z)) = (x, y, z) else {
            model
                .warnings
                .push(format!("skipped dummy {raw_name} with incomplete Position"));
            continue;
        };
        // Fix: only strip the dummy `_0` suffix instead of StringReplace over
        // the whole name (which could delete `_0` inside a custom GUID).
        let guid = raw_name
            .strip_suffix("_0")
            .unwrap_or(raw_name.as_str())
            .to_owned();
        let display_name = names.text_for_id(&guid);
        let known = display_name != guid;
        let custom = guid
            .parse::<u64>()
            .map(|value| value >= u64::from(BASE_GUID_LOWEST))
            .unwrap_or(false);
        model.sessions.push(SessionRow {
            raw_name,
            guid,
            display_name,
            x: x.trim().to_owned(),
            y: y.trim().to_owned(),
            z: z.trim().to_owned(),
            known,
            custom,
        });
    }

    let records: Vec<NodeId> = xpath::select_nodes(document, root, "//SplineData/v")?;
    let mut record_map: BTreeMap<String, (bool, Vec<RoutePoint>)> = BTreeMap::new();
    for record in records {
        let Some(name) = first_child_text(document, record, "Name") else {
            model
                .warnings
                .push("skipped spline <v> without Name".to_owned());
            continue;
        };
        let name = name.trim().to_owned();
        let approximation = document
            .child(record, "ApproximationPoints")
            .map(|container| parse_route_points(document, container))
            .unwrap_or_default();
        if record_map.contains_key(&name) {
            model
                .warnings
                .push(format!("duplicate spline record {name}; first one used"));
            continue;
        }
        record_map.insert(name, (true, approximation));
    }

    let keys: Vec<String> = xpath::select_nodes(document, root, "//SplineData/k")?
        .into_iter()
        .map(|node| csharp_inner_text(document, node).trim().to_owned())
        .collect();
    if !xpath::select_nodes(document, root, "//SplineData")?.is_empty() && keys.is_empty() {
        model
            .warnings
            .push("SplineData has no <k> entries".to_owned());
    }
    if xpath::select_nodes(document, root, "//SplineData")?.is_empty() {
        return Err(WorldMapError::Invalid(
            "world map XML has no SplineData element".to_owned(),
        ));
    }

    for key in keys {
        let parts: Vec<&str> = key.split('_').collect();
        if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
            model
                .warnings
                .push(format!("skipped malformed spline key {key:?}"));
            continue;
        }
        let (has_record, approximation_points) = record_map
            .get(&key)
            .cloned()
            .unwrap_or_else(|| (false, Vec::new()));
        let from_guid = parts[0].to_owned();
        let to_guid = parts[1].to_owned();
        let from_name = names.text_for_id(&from_guid);
        let to_name = names.text_for_id(&to_guid);
        model.splines.push(SplineInfo {
            name: key,
            from_guid,
            to_guid,
            from_name,
            to_name,
            has_record,
            approximation_points,
        });
    }
    Ok(model)
}

/// Options for [`refresh_connects`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectOptions {
    /// `$BTFLAGSTOGGLE` ("Show other"): include connections where at least one
    /// GUID has no name.
    pub show_other: bool,
    /// `$WMSHOWALL`: do not filter by the selected session.
    pub show_all: bool,
    /// `$WMAUTOBACK`: keep only routes whose origin is the selected session.
    pub auto_reverse: bool,
    /// Selected session GUID (`_LVGETSELTEXT($WMFLAGS, 1)`); `None`/empty
    /// filters every row unless `show_all` is set, exactly like the original.
    pub selected_session: Option<String>,
}

/// One row of the "Routes" list (`$CONNECTS`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionRow {
    /// Display name of the from-session.
    pub from_name: String,
    /// From GUID (column 1).
    pub from_guid: String,
    /// Display name of the to-session.
    pub to_name: String,
    /// To GUID (column 3).
    pub to_guid: String,
    /// Spline name (`FROM_TO`).
    pub spline_name: String,
}

/// `REFRESHCONNECTS($CONNECTS, 0, $OTHER)` (source 76690–76739):
/// derive the "Routes" rows from the spline keys.
///
/// * A key is included when both GUIDs resolve to names, or `show_other` is
///   set (the original `$OTHER = 1` branch).
/// * Rows are then filtered by `selected_session` unless `show_all` is set:
///   with `auto_reverse` only routes starting at the selected session remain;
///   otherwise routes touching it in either direction remain.
pub fn refresh_connects(model: &WorldMapModel, options: &ConnectOptions) -> Vec<ConnectionRow> {
    let selected = options.selected_session.as_deref().unwrap_or("");
    let mut rows = Vec::new();
    for spline in &model.splines {
        let both_known = spline.from_name != spline.from_guid && spline.to_name != spline.to_guid;
        if !both_known && !options.show_other {
            continue;
        }
        if !options.show_all {
            let keep = if options.auto_reverse {
                spline.from_guid == selected
            } else {
                spline.from_guid == selected || spline.to_guid == selected
            };
            if !keep {
                continue;
            }
        }
        rows.push(ConnectionRow {
            from_name: spline.from_name.clone(),
            from_guid: spline.from_guid.clone(),
            to_name: spline.to_name.clone(),
            to_guid: spline.to_guid.clone(),
            spline_name: spline.name.clone(),
        });
    }
    rows
}

/// Paths used by the world-map / Sessions editor.
///
/// `game_dir` is the Anno 1800 install (`$GGANNOPATH`; its `mods` directory is
/// edited). `app_dir` is the extracted ModTool directory (`@ScriptDir`; `res`
/// and the session-set folder live there). The sorter prefix is `"_"` unless
/// `$G_MODTOOL_FIRST` is disabled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldMapLayout {
    /// Anno install directory (`$GGANNOPATH`).
    game_dir: PathBuf,
    /// Extracted ModTool directory (`@ScriptDir`).
    app_dir: PathBuf,
    sorter_prefix: String,
}

impl WorldMapLayout {
    /// Build the layout from explicit game and app roots.
    pub fn new(game_dir: impl Into<PathBuf>, app_dir: impl Into<PathBuf>) -> Self {
        Self {
            game_dir: game_dir.into(),
            app_dir: app_dir.into(),
            sorter_prefix: "_".to_owned(),
        }
    }

    /// Override `SORTER()` (`"_"` or `""`).
    pub fn with_sorter(mut self, sorter_prefix: impl Into<String>) -> Self {
        self.sorter_prefix = sorter_prefix.into();
        self
    }

    /// Anno install directory (`$GGANNOPATH`).
    pub fn game_dir(&self) -> &Path {
        &self.game_dir
    }

    /// Extracted ModTool directory (`@ScriptDir`).
    pub fn app_dir(&self) -> &Path {
        &self.app_dir
    }

    /// `$G_MODTOOL_FIRST` sorter prefix.
    pub fn sorter_prefix(&self) -> &str {
        &self.sorter_prefix
    }

    /// `<game>/mods`.
    pub fn mods_dir(&self) -> PathBuf {
        self.game_dir.join("mods")
    }

    /// `<game>/mods/[Sessions] ModTool`.
    pub fn session_mod_dir(&self) -> PathBuf {
        self.mods_dir().join(SESSIONS_MOD_FOLDER)
    }

    /// The session mod's `assets.xml`.
    pub fn asset_path(&self) -> PathBuf {
        self.session_mod_dir().join(ASSET_XML_REL)
    }

    /// World-map directory inside the session mod.
    pub fn world_map_dir(&self) -> PathBuf {
        self.session_mod_dir().join(WORLD_MAP_DIR_REL)
    }

    /// `world_map_01.fc` path.
    pub fn fc_path(&self) -> PathBuf {
        self.world_map_dir().join(WORLD_MAP_FC)
    }

    /// `world_map_01.xml` path (created while editing).
    pub fn xml_path(&self) -> PathBuf {
        self.world_map_dir().join(WORLD_MAP_XML)
    }

    /// `world_map_01.ok` path (pristine copy).
    pub fn ok_path(&self) -> PathBuf {
        self.world_map_dir().join(WORLD_MAP_OK)
    }

    /// `world_map_01.fc.last` backup path.
    pub fn fc_backup_path(&self) -> PathBuf {
        self.world_map_dir().join(format!("{WORLD_MAP_FC}.last"))
    }

    /// `assets.xml.last` backup path.
    pub fn asset_backup_path(&self) -> PathBuf {
        self.asset_path().with_extension("xml.last")
    }

    /// `res/Sessions`.
    pub fn res_sessions_dir(&self) -> PathBuf {
        self.app_dir.join(RES_SESSIONS_REL)
    }

    /// `res/Sessions/[Sessions] ModTool` (bundled session mod template).
    pub fn res_session_mod_dir(&self) -> PathBuf {
        self.res_sessions_dir().join(SESSIONS_MOD_FOLDER)
    }

    /// `res/Sessions/names.txt`.
    pub fn session_names_file(&self) -> PathBuf {
        self.res_sessions_dir().join(SESSION_NAMES_FILE)
    }

    /// `res` directory.
    pub fn res_dir(&self) -> PathBuf {
        self.app_dir.join("res")
    }

    /// `data/config/gui/texts_<language>.xml` inside the session mod.
    pub fn texts_path(&self, language: &str) -> PathBuf {
        self.session_mod_dir()
            .join("data/config/gui")
            .join(format!("texts_{language}.xml"))
    }

    /// `data/sessions/maps/<clean>/<clean>.<extension>` inside the session mod.
    pub fn session_map_path(&self, clean: &str, extension: &str) -> PathBuf {
        self.session_mod_dir()
            .join(SESSIONS_MAPS_REL)
            .join(clean)
            .join(format!("{clean}.{extension}"))
    }
}
