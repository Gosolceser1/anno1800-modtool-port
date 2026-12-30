//! The state behind the World Map window.

use super::*;

/// Reference to the currently loaded route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionRef {
    /// From GUID.
    pub from_guid: String,
    /// To GUID.
    pub to_guid: String,
    /// Spline name.
    pub spline_name: String,
}

/// Result of [`WorldMapEditor::select_connection`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedRoute {
    /// From GUID.
    pub from_guid: String,
    /// To GUID.
    pub to_guid: String,
    /// Spline name.
    pub spline_name: String,
    /// Waypoints loaded from `ApproximationPoints` (world coordinates).
    pub points: Vec<RoutePoint>,
    /// Number of points before the optional `>64` reduction.
    pub original_count: usize,
    /// `true` when [`reduce_route_to_max`] was applied.
    pub reduced: bool,
}

/// Result of [`WorldMapEditor::save_route`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RouteSaveReport {
    /// From GUID.
    pub from_guid: String,
    /// To GUID.
    pub to_guid: String,
    /// Forward spline name.
    pub forward_name: String,
    /// Reverse spline name.
    pub reverse_name: String,
    /// `$WMAUTOBACK`.
    pub auto_reverse: bool,
    /// `true` when a missing reverse spline was created (fix).
    pub reverse_created: bool,
    /// Forward spline was updated.
    pub forward_updated: bool,
    /// Reverse spline was updated.
    pub reverse_updated: bool,
    /// Waypoints written.
    pub points_written: usize,
    /// Control points appended by the spline writer.
    pub control_points_appended: usize,
    /// Approximation points appended by the spline writer.
    pub approximation_points_appended: usize,
    /// Non-fatal notes (for example a missing reverse spline that could not be
    /// created).
    pub warnings: Vec<String>,
}

/// Result of [`WorldMapEditor::close`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CloseReport {
    /// `true` when the edited XML was converted back to `world_map_01.fc`.
    pub saved: bool,
    /// `true` when `.last` backups were restored because changes were
    /// discarded.
    pub restored: bool,
    /// `world_map_01.xml` removed.
    pub xml_removed: bool,
    /// Non-fatal problems (missing backups).
    pub warnings: Vec<String>,
}

/// Result of [`WorldMapEditor::add_session`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddSessionReport {
    /// Allocated session GUID.
    pub guid: String,
    /// Chosen display name.
    pub name: String,
    /// Clean folder/icon stem.
    pub clean_name: String,
    /// Picture position that was clicked.
    pub map_pixel: MapPixel,
    /// World coordinates stored in the dummy (`6` decimals).
    pub world_x: String,
    /// World Z stored in the dummy.
    pub world_z: String,
    /// `AssetFix -w` (`fixWorldMap`) report.
    pub world_map: FixWorldMapReport,
    /// `CREATESESSION` report.
    pub session: SessionCreateReport,
    /// Non-fatal notes.
    pub warnings: Vec<String>,
}

/// Result of [`WorldMapEditor::delete_session`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteSessionReport {
    /// Deleted GUID.
    pub guid: String,
    /// `AssetFix -d` (`deleteWorldMap`) report.
    pub world_map: DeleteWorldMapReport,
    /// `REMOVESESSION` report.
    pub session: SessionRemoveReport,
    /// Obsolete per-session mod folders (`mods/[Session] <clean>`) removed by
    /// the `WORLDMAPPER` delete handler (source 77390–77395).
    pub removed_legacy_mods: Vec<PathBuf>,
}

/// Result of [`WorldMapEditor::rename_session`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameSessionReport {
    /// Renamed GUID.
    pub guid: String,
    /// Previous display name.
    pub old_name: String,
    /// New display name.
    pub new_name: String,
    /// `CLEANSTRING` of the new name (file/asset paths stay at their original
    /// clean names).
    pub clean_name: String,
    /// Key-map text GUID updated alongside the session label.
    pub keymap_guid: Option<String>,
    /// Text files rewritten.
    pub text_files: Vec<PathBuf>,
    /// Non-fatal notes.
    pub warnings: Vec<String>,
}

/// Result of [`WorldMapEditor::reset_all_custom_sessions`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResetSessionsReport {
    /// Custom GUIDs that were present before the reset.
    pub removed_custom_sessions: Vec<String>,
    /// Folders removed (`data/config`, `data/modgraphics`, `data/sessions`).
    pub removed_paths: Vec<PathBuf>,
    /// `world_map_01.ok` copied over `world_map_01.fc`.
    pub restored_fc: bool,
    /// Non-fatal notes.
    pub warnings: Vec<String>,
}

/// Result of [`WorldMapEditor::set_replace_trelawney`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplaceTrelawneyReport {
    /// New `$G_REPLACE_TRELAWNEY` state.
    pub enabled: bool,
    /// Files copied to `data/dlc01/...` when enabling.
    pub copied_files: Vec<PathBuf>,
    /// ModOp appended in the asset.
    pub modop_appended: bool,
    /// Non-fatal notes.
    pub warnings: Vec<String>,
}

fn source_fc_path(layout: &WorldMapLayout) -> Result<PathBuf, WorldMapError> {
    let mod_fc = layout.fc_path();
    if mod_fc.is_file() {
        return Ok(mod_fc);
    }
    let bundled = layout.res_session_mod_dir();
    if !bundled.is_dir() {
        return Err(WorldMapError::MissingFile(bundled));
    }
    let target = layout.session_mod_dir();
    copy_tree(&bundled, &target, false, true)?;
    if layout.fc_path().is_file() {
        Ok(layout.fc_path())
    } else {
        Err(WorldMapError::MissingFile(layout.fc_path()))
    }
}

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

impl WorldMapEditor {
    /// Open the editor over `layout`, using `base_names` as the global
    /// `TEXTFORID` dictionary (base-game names) and overlaying the name entries
    /// from the session mod's text files.
    ///
    /// Steps mirror `WORLDMAPPER` up to the message loop:
    /// 1. copy `res/Sessions/[Sessions] ModTool` when the mod's `.fc` is
    ///    missing;
    /// 2. copy `world_map_01.fc` and `assets.xml` to `.last`;
    /// 3. convert `.fc` → `world_map_01.xml` (in-process `fctohex`);
    /// 4. write `modtool.tag` (`[ModTool]` / `Sessions`);
    /// 5. load the asset, the Crown Falls replacement flag, the texts and the
    ///    model.
    ///
    /// `CHECKALIENSESSIONS` is not called automatically because its
    /// confirmation prompt is GUI-owned; call [`find_alien_sessions`] /
    /// [`disable_alien_sessions`] before opening.
    pub fn open(layout: WorldMapLayout, base_names: NameTable) -> Result<Self, WorldMapError> {
        let fc_path = source_fc_path(&layout)?;
        let xml_path = layout.xml_path();
        fs::create_dir_all(layout.world_map_dir())
            .map_err(|source| io_error(&layout.world_map_dir(), source))?;
        // Backups used by the discard/close path.
        fs::copy(&fc_path, layout.fc_backup_path())
            .map_err(|source| io_error(&layout.fc_backup_path(), source))?;
        let asset_path = layout.asset_path();
        let asset_existed = asset_path.is_file();
        if asset_existed {
            fs::copy(&asset_path, layout.asset_backup_path())
                .map_err(|source| io_error(&layout.asset_backup_path(), source))?;
        }
        let fc_bytes = fs::read(&fc_path).map_err(|source| io_error(&fc_path, source))?;
        let xml_bytes = fc_to_xml_bytes(&fc_bytes)?;
        write_atomic(&xml_path, &xml_bytes)?;
        let tag_path = layout.session_mod_dir().join(MODTOOL_TAG);
        write_atomic(&tag_path, b"[ModTool]\r\nSessions\r\n")?;

        let (asset, _) = load_asset_document(&layout)?;
        let replace_xpath = format!(
            "//ModOp[Asset/Values/Standard/GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\"]/Asset/Template"
        );
        let replace_trelawney = xml_select_value(&asset, &replace_xpath)?.is_some();

        let mod_texts = load_session_texts(&layout)?;
        let mod_texts_at_open = mod_texts.clone();
        let mut text_backups = BTreeMap::new();
        for language in std::iter::once("german").chain(TEXT_LANGUAGES) {
            let path = layout.texts_path(language);
            let bytes = fs::read(&path).ok();
            text_backups.insert(path, bytes);
        }
        let mut names = base_names.clone();
        for (guid, text) in &mod_texts {
            names.insert(guid.clone(), text.clone());
        }
        let document = read_document(&xml_path)?;
        let model = build_world_map_model(&document, &names)?;
        Ok(Self {
            layout,
            base_names,
            mod_texts,
            names,
            xml_path,
            asset,
            model,
            changed: false,
            replace_trelawney,
            auto_reverse: true,
            show_all: false,
            show_other: false,
            reduce_splines: true,
            autosave: true,
            selected_session: None,
            selected_connection: None,
            route: Vec::new(),
            asset_existed_at_open: asset_existed,
            last_save: None,
            file_backups: BTreeMap::new(),
            text_backups,
            mod_texts_at_open,
        })
    }

    /// Effective `TEXTFORID` table (base names + session-mod texts).
    pub fn names(&self) -> &NameTable {
        &self.names
    }

    /// Replace the base name table (for example after the GUI reloads the
    /// cache), keeping the session-mod text overlay.
    pub fn set_base_names(&mut self, base_names: NameTable) {
        self.base_names = base_names;
        self.rebuild_names();
    }

    fn rebuild_names(&mut self) {
        let mut names = self.base_names.clone();
        for (guid, text) in &self.mod_texts {
            names.insert(guid.clone(), text.clone());
        }
        self.names = names;
    }

    /// Snapshot files that an operation may create, overwrite or delete.
    /// Entries already captured by an earlier operation are kept.
    fn snapshot_files(
        &self,
        paths: impl IntoIterator<Item = PathBuf>,
    ) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut backups = BTreeMap::new();
        for path in paths {
            if self.file_backups.contains_key(&path) || backups.contains_key(&path) {
                continue;
            }
            let bytes = fs::read(&path).ok();
            backups.insert(path, bytes);
        }
        backups
    }

    fn snapshot_dlc01_files(&self) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut paths = Vec::new();
        collect_files_under(
            &self.layout.session_mod_dir().join("data/dlc01"),
            &mut paths,
        );
        // The three Crown Falls targets may not exist yet; record explicit
        // `None` entries so discarding removes files created by enabling.
        for name in [
            "moderate_c_01.a7t",
            "moderate_c_01.a7te",
            "moderate_c_01.a7tinfo",
        ] {
            paths.push(
                self.layout
                    .session_mod_dir()
                    .join("data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01")
                    .join(name),
            );
        }
        paths.sort();
        paths.dedup();
        self.snapshot_files(paths)
    }

    /// Re-read `world_map_01.xml` and `assets.xml` and rebuild the model.
    ///
    /// The XML file must exist (i.e. the editor must not have been closed with
    /// [`WorldMapEditor::close`]).
    pub fn reload_model(&mut self) -> Result<(), WorldMapError> {
        let document = read_document(&self.xml_path)?;
        self.model = build_world_map_model(&document, &self.names)?;
        let (asset, _) = load_asset_document(&self.layout)?;
        self.asset = asset;
        let replace_xpath = format!(
            "//ModOp[Asset/Values/Standard/GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\"]/Asset/Template"
        );
        self.replace_trelawney = xml_select_value(&self.asset, &replace_xpath)?.is_some();
        Ok(())
    }

    /// All session rows in XML order.
    pub fn sessions(&self) -> &[SessionRow] {
        &self.model.sessions
    }

    /// `REFRESHCONNECTS` with the editor's current filter state.
    pub fn connections(&self) -> Vec<ConnectionRow> {
        refresh_connects(
            &self.model,
            &ConnectOptions {
                show_other: self.show_other,
                show_all: self.show_all,
                auto_reverse: self.auto_reverse,
                selected_session: self.selected_session.clone(),
            },
        )
    }

    /// Session-list click handler (the `$WMFLAGS` branch, source 77173–77209):
    /// select a session, clear the loaded route and return the filtered
    /// connections.
    pub fn select_session(&mut self, guid: Option<&str>) -> Vec<ConnectionRow> {
        self.selected_session = guid.map(str::to_owned);
        self.selected_connection = None;
        self.route.clear();
        self.connections()
    }

    /// Select a connection row and load its `ApproximationPoints` into the
    /// route list (the `$CONNECTS` click handler + `AssetFix -l` + the
    /// `$G_REDUCE_SPLINES` reduction, source 77132–77166).
    pub fn select_connection(
        &mut self,
        from_guid: &str,
        to_guid: &str,
    ) -> Result<LoadedRoute, WorldMapError> {
        validate_guid_token(from_guid)?;
        validate_guid_token(to_guid)?;
        if from_guid == to_guid {
            return Err(WorldMapError::Invalid(
                "a route cannot connect a session to itself".to_owned(),
            ));
        }
        let spline_name = format!("{from_guid}_{to_guid}");
        if !self
            .model
            .splines
            .iter()
            .any(|spline| spline.name == spline_name)
        {
            return Err(WorldMapError::SplineNotFound(spline_name));
        }
        let xpath = format!("//SplineData/v[Name='{spline_name}']/ApproximationPoints/i");
        let read = read_splines(&self.xml_path, &xpath)?;
        let original_count = read.points.len();
        let points: Vec<RoutePoint> = read
            .points
            .into_iter()
            .map(|(x, z)| RoutePoint::new(x, z))
            .collect();
        let (points, reduced) = if self.reduce_splines && points.len() > 64 {
            (reduce_route_to_max(&points, 64), true)
        } else {
            (points, false)
        };
        self.selected_connection = Some(ConnectionRef {
            from_guid: from_guid.to_owned(),
            to_guid: to_guid.to_owned(),
            spline_name,
        });
        self.route = points.clone();
        Ok(LoadedRoute {
            from_guid: from_guid.to_owned(),
            to_guid: to_guid.to_owned(),
            spline_name: self
                .selected_connection
                .as_ref()
                .map(|connection| connection.spline_name.clone())
                .unwrap_or_default(),
            points,
            original_count,
            reduced,
        })
    }

    /// Add a waypoint at a picture position (Ctrl+drag, source 77106–77114).
    pub fn add_route_point(&mut self, pixel: MapPixel) -> Result<RoutePoint, WorldMapError> {
        let point = route_point_from_pixel(pixel)?;
        self.route.push(point.clone());
        self.changed = true;
        Ok(point)
    }

    /// Delete waypoints (`$BTDELETE`, source 77461–77465). Only saving the
    /// route counts as a change of the map, here and in the next two.
    pub fn delete_route_points(&mut self, indices: &[usize]) {
        let mut index = 0;
        self.route.retain(|_| {
            index += 1;
            !indices.contains(&(index - 1))
        });
    }

    /// `$BTCLEAR`: clear the whole route.
    pub fn clear_route(&mut self) {
        self.route.clear();
    }

    /// `$BTREDUCE`: halve the route, see [`halve_route`].
    pub fn reduce_route(&mut self) {
        self.route = halve_route(&self.route);
    }

    /// `$BTSAVE` / `$BTSAVEQUIET` (source 77405–77423): write the current route
    /// to the selected connection's forward spline (and its reverse spline when
    /// `auto_reverse` is set).
    ///
    /// * At least one waypoint is required; all coordinates are validated.
    /// * The forward spline must exist.
    /// * When `auto_reverse` is on and the reverse spline is missing, a reverse
    ///   record is created (fix for the C# `NullReferenceException` crash).
    /// * The spline text uses the legacy `x;-0.181641;z` lines and the
    ///   `FROM;TO;<0|1>` header.
    /// * The XML is saved atomically; the in-memory model is refreshed.
    ///
    /// `ApproximationMapping`/`SegmentLength` are preserved verbatim like the
    /// legacy writer.
    pub fn save_route(
        &mut self,
        from_guid: &str,
        to_guid: &str,
    ) -> Result<RouteSaveReport, WorldMapError> {
        validate_guid_token(from_guid)?;
        validate_guid_token(to_guid)?;
        if from_guid == to_guid {
            return Err(WorldMapError::Invalid(
                "a route cannot connect a session to itself".to_owned(),
            ));
        }
        if self.route.is_empty() {
            return Err(WorldMapError::Invalid(
                "cannot save an empty route (the spline would lose all points)".to_owned(),
            ));
        }
        let forward_name = format!("{from_guid}_{to_guid}");
        let reverse_name = format!("{to_guid}_{from_guid}");
        let mut splines_text = format!(
            "{from_guid};{to_guid};{}\r\n",
            if self.auto_reverse { "1" } else { "0" }
        );
        for (index, point) in self.route.iter().enumerate() {
            let x = spline_coordinate_text(&point.x, &format!("route point {} x", index + 1))?;
            let z = spline_coordinate_text(&point.z, &format!("route point {} z", index + 1))?;
            splines_text.push_str(&format!("{x};{SPLINE_Y};{z}\r\n"));
        }

        let mut document = read_document(&self.xml_path)?;
        if find_spline_node(&document, &forward_name)?.is_none() {
            return Err(WorldMapError::SplineNotFound(forward_name));
        }
        let mut reverse_created = false;
        if self.auto_reverse && find_spline_node(&document, &reverse_name)?.is_none() {
            create_reverse_spline(&mut document, &forward_name, &reverse_name)?;
            reverse_created = true;
        }
        let replace_report: ReplaceSplinesReport = replace_splines_in_document(
            &mut document,
            &splines_text,
            SplineVariant::AssetFix,
            &self.xml_path,
        )?;
        save_pretty(&document, &self.xml_path)?;

        let mut warnings: Vec<String> = Vec::new();
        if !replace_report.forward_updated {
            warnings.push(format!("forward spline {forward_name} was not updated"));
        }
        if self.auto_reverse && !replace_report.reverse_updated {
            warnings.push(format!("reverse spline {reverse_name} was not updated"));
        }
        if reverse_created {
            warnings.push(format!(
                "reverse spline {reverse_name} was created by cloning the forward record; its ApproximationMapping was copied from the forward spline"
            ));
        }
        self.reload_model()?;
        self.selected_connection = Some(ConnectionRef {
            from_guid: from_guid.to_owned(),
            to_guid: to_guid.to_owned(),
            spline_name: forward_name.clone(),
        });
        self.changed = true;
        let report = RouteSaveReport {
            from_guid: from_guid.to_owned(),
            to_guid: to_guid.to_owned(),
            forward_name,
            reverse_name,
            auto_reverse: self.auto_reverse,
            reverse_created,
            forward_updated: replace_report.forward_updated,
            reverse_updated: replace_report.reverse_updated,
            points_written: self.route.len(),
            control_points_appended: replace_report.control_points_appended,
            approximation_points_appended: replace_report.approximation_points_appended,
            warnings,
        };
        self.last_save = Some(report.clone());
        Ok(report)
    }

    /// `$BTRENAME` / `$M_BM_RENAME` (source 77293–77307): rename a custom
    /// session's display text and key-binding label in every language.
    ///
    /// Asset/file clean names are deliberately left unchanged; the icon and
    /// template paths keep pointing at the creation-time files. Removal
    /// resolves those names from the asset.
    pub fn rename_session(
        &mut self,
        guid: &str,
        new_name: &str,
    ) -> Result<RenameSessionReport, WorldMapError> {
        validate_guid_token(guid)?;
        let row = self
            .model
            .sessions
            .iter()
            .find(|row| row.guid == guid)
            .ok_or_else(|| WorldMapError::SessionNotFound(guid.to_owned()))?;
        if !row.custom {
            return Err(WorldMapError::NotCustomSession(guid.to_owned()));
        }
        let old_name = row.display_name.clone();
        let clean_name = validate_session_name(new_name)?;
        for other in &self.model.sessions {
            if other.guid == guid {
                continue;
            }
            if other.display_name == new_name.trim() {
                return Err(WorldMapError::DuplicateSessionName(format!(
                    "{} is already used by session {}",
                    new_name.trim(),
                    other.guid
                )));
            }
            if clean_string(&other.display_name) == clean_name {
                return Err(WorldMapError::DuplicateSessionName(format!(
                    "clean name {clean_name} collides with session {}",
                    other.guid
                )));
            }
        }
        let keymap = session_keymap_guid(&self.asset, guid)?;
        self.mod_texts
            .insert(guid.to_owned(), new_name.trim().to_owned());
        if let Some(keymap) = &keymap {
            self.mod_texts
                .insert(keymap.clone(), welcome_text(new_name.trim()));
        }
        self.rebuild_names();
        let (mut texts, _language) = find_texts_document(&self.layout)?;
        set_text_entry(&mut texts, guid, new_name.trim())?;
        if let Some(keymap) = &keymap {
            set_text_entry(&mut texts, keymap, &welcome_text(new_name.trim()))?;
        }
        let text_files = write_all_text_languages(&self.layout, &texts)?;
        self.reload_model()?;
        let mut warnings = Vec::new();
        if keymap.is_none() {
            warnings.push(format!(
                "key-binding text GUID not found for session {guid}; only the session label was renamed"
            ));
        }
        Ok(RenameSessionReport {
            guid: guid.to_owned(),
            old_name,
            new_name: new_name.trim().to_owned(),
            clean_name,
            keymap_guid: keymap,
            text_files,
            warnings,
        })
    }

    /// `$BTDELSESSION` / `$M_BM_DELETE` (source 77377–77404): delete a session
    /// from the world map, asset, texts and files. Sessions of the game need
    /// `force` (Shift held); they only exist on the map.
    pub fn delete_session(
        &mut self,
        guid: &str,
        force: bool,
    ) -> Result<DeleteSessionReport, WorldMapError> {
        validate_guid_token(guid)?;
        let row = self
            .model
            .sessions
            .iter()
            .find(|row| row.guid == guid)
            .cloned()
            .ok_or_else(|| WorldMapError::SessionNotFound(guid.to_owned()))?;
        if !row.custom {
            if !force {
                return Err(WorldMapError::NotCustomSession(guid.to_owned()));
            }
            let world_map = delete_world_map(&self.xml_path, guid)?;
            self.after_delete()?;
            return Ok(DeleteSessionReport {
                guid: guid.to_owned(),
                world_map,
                session: SessionRemoveReport::default(),
                removed_legacy_mods: Vec::new(),
            });
        }
        // Remaining custom sessions for the rebuilt SessionSwitch list.
        let remaining: Vec<SessionPeer> = self
            .model
            .sessions
            .iter()
            .filter(|session| session.custom && session.guid != guid)
            .map(|session| SessionPeer {
                guid: session.guid.clone(),
                name: session.display_name.clone(),
            })
            .collect();
        // Snapshots for atomicity if removing the asset entries fails.
        let xml_before =
            fs::read(&self.xml_path).map_err(|source| io_error(&self.xml_path, source))?;
        let asset_before = fs::read(self.layout.asset_path()).ok();
        // Back up every file that belongs to the session, resolved from the
        // asset (so renamed sessions are covered too), for the discard path.
        let used = used_guids_for_session(&self.asset, guid)?;
        let candidates =
            session_clean_name_candidates(&self.asset, guid, used.as_deref(), &row.display_name)?;
        let mut paths = Vec::new();
        for clean in &candidates {
            for extension in ["a7t", "a7te", "a7tinfo"] {
                paths.push(self.layout.session_map_path(clean, extension));
            }
            for file_name in [
                format!("bg_worldcard_{clean}.png"),
                format!("{clean}.png"),
                format!("session_btn_{clean}.png"),
            ] {
                paths.push(
                    self.layout
                        .session_mod_dir()
                        .join(MODGRAPHICS_REL)
                        .join(file_name),
                );
            }
        }
        let file_backups = self.snapshot_files(paths);
        // The handler also deletes obsolete per-session mod folders named
        // `mods/[Session] <clean current display name>` (source 77390–77395).
        let legacy_dir = self
            .layout
            .mods_dir()
            .join(format!("[Session] {}", clean_string(&row.display_name)));
        let mut legacy_backups = BTreeMap::new();
        if legacy_dir.is_dir() {
            let mut legacy_files = Vec::new();
            collect_files_under(&legacy_dir, &mut legacy_files);
            legacy_backups = self.snapshot_files(legacy_files);
        }
        let world_map = match delete_world_map(&self.xml_path, guid) {
            Ok(report) => report,
            Err(error) => return Err(WorldMapError::Tools(error)),
        };
        let session = match remove_session(&self.layout, guid, &self.names, Some(&remaining)) {
            Ok(report) => report,
            Err(error) => {
                // Restore the world map so a failed deletion leaves no
                // half-deleted session.
                let _ = write_atomic(&self.xml_path, &xml_before);
                if let Some(bytes) = asset_before.as_ref() {
                    let _ = write_atomic(&self.layout.asset_path(), bytes);
                }
                let _ = restore_file_backups(&file_backups, &self.layout.session_mod_dir());
                let _ = restore_file_backups(&legacy_backups, &self.layout.mods_dir());
                let _ = self.reload_model();
                return Err(error);
            }
        };
        let mut removed_legacy_mods = Vec::new();
        if legacy_dir.is_dir() {
            if let Err(source) = fs::remove_dir_all(&legacy_dir) {
                // Roll the whole delete back if the legacy-folder cleanup fails.
                let _ = write_atomic(&self.xml_path, &xml_before);
                if let Some(bytes) = asset_before.as_ref() {
                    let _ = write_atomic(&self.layout.asset_path(), bytes);
                }
                let _ = restore_file_backups(&file_backups, &self.layout.session_mod_dir());
                let _ = restore_file_backups(&legacy_backups, &self.layout.mods_dir());
                let _ = self.reload_model();
                return Err(io_error(&legacy_dir, source));
            }
            removed_legacy_mods.push(legacy_dir);
        }
        self.mod_texts.remove(guid);
        for removed_text in &session.removed_texts {
            if removed_text != guid {
                self.mod_texts.remove(removed_text);
            }
        }
        self.rebuild_names();
        self.after_delete()?;
        self.file_backups.extend(file_backups);
        self.file_backups.extend(legacy_backups);
        Ok(DeleteSessionReport {
            guid: guid.to_owned(),
            world_map,
            session,
            removed_legacy_mods,
        })
    }

    fn after_delete(&mut self) -> Result<(), WorldMapError> {
        self.selected_session = None;
        self.selected_connection = None;
        self.route.clear();
        self.changed = true;
        self.reload_model()
    }

    /// `$BTRESET` (source 77308–77318): delete all custom sessions by restoring
    /// `world_map_01.ok`, removing `data/config`, `data/modgraphics` and
    /// `data/sessions`, and reloading the editor in the base state.
    pub fn reset_all_custom_sessions(&mut self) -> Result<ResetSessionsReport, WorldMapError> {
        let removed_custom: Vec<String> = self
            .model
            .sessions
            .iter()
            .filter(|row| row.custom)
            .map(|row| row.guid.clone())
            .collect();
        let ok_path = self.layout.ok_path();
        if !ok_path.is_file() {
            return Err(WorldMapError::MissingFile(ok_path));
        }
        let mut report = ResetSessionsReport {
            removed_custom_sessions: removed_custom,
            ..ResetSessionsReport::default()
        };
        fs::copy(&ok_path, self.layout.fc_path())
            .map_err(|source| io_error(&self.layout.fc_path(), source))?;
        report.restored_fc = true;
        for relative in ["data/config", "data/modgraphics", "data/sessions"] {
            let path = self.layout.session_mod_dir().join(relative);
            if path.exists() {
                fs::remove_dir_all(&path).map_err(|source| io_error(&path, source))?;
                report.removed_paths.push(path);
            }
        }
        let xml_path = self.layout.xml_path();
        if xml_path.exists() {
            fs::remove_file(&xml_path).map_err(|source| io_error(&xml_path, source))?;
        }
        let fc_bytes = fs::read(self.layout.fc_path())
            .map_err(|source| io_error(&self.layout.fc_path(), source))?;
        let xml_bytes = fc_to_xml_bytes(&fc_bytes)?;
        write_atomic(&xml_path, &xml_bytes)?;
        self.mod_texts.clear();
        self.mod_texts_at_open.clear();
        self.file_backups.clear();
        self.text_backups.clear();
        self.rebuild_names();
        self.asset = parse_empty_modops()?;
        self.replace_trelawney = false;
        self.selected_session = None;
        self.selected_connection = None;
        self.route.clear();
        self.changed = false;
        self.reload_model()?;
        Ok(report)
    }

    /// `$WMREPLACETRELAWNEY` handler (source 77241–77286): enable/disable the
    /// Crown Falls replacement.
    ///
    /// Enabling copies `res/Sessions/Trelawney/trelawney.*` into
    /// `data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01/` and
    /// appends the `Replace` ModOp; disabling removes `data/dlc01` and the
    /// ModOp. Source files are validated before any modification.
    pub fn set_replace_trelawney(
        &mut self,
        enabled: bool,
    ) -> Result<ReplaceTrelawneyReport, WorldMapError> {
        if enabled {
            for name in ["trelawney.a7t", "trelawney.a7te", "trelawney.a7tinfo"] {
                ensure_source_file(&self.layout.res_sessions_dir().join("Trelawney").join(name))?;
            }
        }
        let backups = self.snapshot_dlc01_files();
        let (mut asset, _) = load_asset_document(&self.layout)?;
        let replace_xpath =
            format!("//ModOp[Asset/Values/Standard/GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\"]");
        xml_delete_nodes(&mut asset, &replace_xpath)?;
        let mut report = ReplaceTrelawneyReport {
            enabled,
            ..ReplaceTrelawneyReport::default()
        };
        if enabled {
            let trelawney_dir = self
                .layout
                .session_mod_dir()
                .join("data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01");
            let copied = (|| -> Result<Vec<PathBuf>, WorldMapError> {
                fs::create_dir_all(&trelawney_dir)
                    .map_err(|source| io_error(&trelawney_dir, source))?;
                let mut copied = Vec::new();
                for (source_name, destination_name) in [
                    ("trelawney.a7t", "moderate_c_01.a7t"),
                    ("trelawney.a7te", "moderate_c_01.a7te"),
                    ("trelawney.a7tinfo", "moderate_c_01.a7tinfo"),
                ] {
                    let source = self
                        .layout
                        .res_sessions_dir()
                        .join("Trelawney")
                        .join(source_name);
                    let destination = trelawney_dir.join(destination_name);
                    fs::copy(&source, &destination)
                        .map_err(|source| io_error(&destination, source))?;
                    copied.push(destination);
                }
                Ok(copied)
            })();
            match copied {
                Ok(files) => report.copied_files = files,
                Err(error) => {
                    let _ = restore_file_backups(&backups, &self.layout.session_mod_dir());
                    return Err(error);
                }
            }
            match append_fragments(&mut asset, &modop_trelawney()) {
                Ok(count) => report.modop_appended = count > 0,
                Err(error) => {
                    let _ = restore_file_backups(&backups, &self.layout.session_mod_dir());
                    return Err(error);
                }
            }
        } else {
            let dlc01 = self.layout.session_mod_dir().join("data/dlc01");
            if dlc01.exists()
                && let Err(source) = fs::remove_dir_all(&dlc01)
            {
                let _ = restore_file_backups(&backups, &self.layout.session_mod_dir());
                return Err(io_error(&dlc01, source));
            }
        }
        if let Err(error) = save_asset_document(&self.layout, &asset) {
            let _ = restore_file_backups(&backups, &self.layout.session_mod_dir());
            return Err(error);
        }
        self.asset = asset;
        self.replace_trelawney = enabled;
        self.changed = true;
        self.file_backups.extend(backups);
        Ok(report)
    }

    /// Create a new custom session (`$M_BM_ADD*` handler, source 77327–77376):
    /// allocate a GUID, add the dummy group and spline clones (`AssetFix -w`),
    /// then run [`create_session`].
    ///
    /// `pixel` is the picture-relative position clicked when the context menu
    /// was opened (`$ADDX`/`$ADDY`). The new session's dummy coordinates are
    /// stored with six decimals; the transfer durations use the full-precision
    /// `CALCX`/`CALCZ` values. Name collisions, blank names, malformed source
    /// files and coordinates outside the picture are rejected before any write;
    /// on a failure after `fixWorldMap`, the world-map XML and asset are rolled
    /// back.
    pub fn add_session(
        &mut self,
        registry: &mut GuidRegistry,
        pixel: MapPixel,
        selection: &NewSessionSelection,
    ) -> Result<AddSessionReport, WorldMapError> {
        if !pixel.is_inside_picture() {
            return Err(WorldMapError::OutsideMap {
                x: pixel.x,
                z: pixel.z,
                width: MAP_PICTURE_WIDTH,
                height: MAP_PICTURE_HEIGHT,
            });
        }
        let name = selection.name.trim();
        let clean_name = validate_session_name(name)?;
        if self
            .model
            .sessions
            .iter()
            .any(|row| row.display_name == name || clean_string(&row.display_name) == clean_name)
        {
            return Err(WorldMapError::DuplicateSessionName(name.to_owned()));
        }
        if let Some(layout_name) = &selection.layout {
            validate_layout_name(layout_name)?;
            let preview = layout_preview(&self.layout, selection.region, Some(layout_name))?;
            ensure_source_file(&preview.a7tinfo)?;
        }
        let world_x = calc_x(f64::from(pixel.x));
        let world_z = calc_z(f64::from(pixel.z));
        let x_text = format!("{world_x:.6}");
        let z_text = format!("{world_z:.6}");
        let allocated = registry.allocate_from(Guid::new(SESSION_GUID_BASE), "session")?;
        let guid = allocated.to_string();

        // Existing known sessions drive TransferData; all custom sessions
        // (existing + the new one) drive the SessionSwitch list.
        let mut transfer_peers = Vec::new();
        for row in &self.model.sessions {
            if row.known && row.guid != guid {
                transfer_peers.push(TransferPeer {
                    guid: row.guid.clone(),
                    name: row.display_name.clone(),
                    x: row.x.clone(),
                    z: row.z.clone(),
                });
            }
        }
        let mut custom_sessions: Vec<SessionPeer> = self
            .model
            .sessions
            .iter()
            .filter(|row| row.custom)
            .map(|row| SessionPeer {
                guid: row.guid.clone(),
                name: row.display_name.clone(),
            })
            .collect();
        custom_sessions.push(SessionPeer {
            guid: guid.clone(),
            name: name.to_owned(),
        });

        // Snapshots for rollback.
        let xml_before =
            fs::read(&self.xml_path).map_err(|source| io_error(&self.xml_path, source))?;
        let asset_before = fs::read(self.layout.asset_path()).ok();
        // Files that the create may touch: the new session's map/icons and the
        // Crown Falls/dlc01 tree (which `create_session` may overwrite or
        // remove). Restored on failure and on a later discard.
        let mut backup_paths: Vec<PathBuf> = Vec::new();
        for extension in ["a7t", "a7te", "a7tinfo"] {
            backup_paths.push(self.layout.session_map_path(&clean_name, extension));
        }
        for file_name in [
            format!("bg_worldcard_{clean_name}.png"),
            format!("{clean_name}.png"),
            format!("session_btn_{clean_name}.png"),
        ] {
            backup_paths.push(
                self.layout
                    .session_mod_dir()
                    .join(MODGRAPHICS_REL)
                    .join(file_name),
            );
        }
        let mut file_backups = self.snapshot_files(backup_paths);
        file_backups.extend(self.snapshot_dlc01_files());
        let created = (|| -> Result<(FixWorldMapReport, SessionCreateReport), WorldMapError> {
            let fix = fix_world_map(&self.xml_path, &guid, &x_text, &z_text)?;
            if fix.groups_appended == 0 {
                return Err(WorldMapError::Invalid(format!(
                    "base session group 180023 not found; cannot create session {guid}"
                )));
            }
            let request = CreateSessionRequest {
                session_guid: &guid,
                session_name: name,
                region: selection.region,
                layout: selection.layout.as_deref(),
                traders: selection.traders,
                keyboard_shortcut: &selection.keyboard_shortcut,
                world_x,
                world_z,
                transfer_peers: &transfer_peers,
                custom_sessions: &custom_sessions,
                replace_trelawney: self.replace_trelawney,
            };
            let session = create_session(&self.layout, &request, registry)?;
            Ok((fix, session))
        })();
        let (world_map, session) = match created {
            Ok(value) => value,
            Err(error) => {
                let _ = write_atomic(&self.xml_path, &xml_before);
                match asset_before {
                    Some(bytes) => {
                        let _ = write_atomic(&self.layout.asset_path(), &bytes);
                    }
                    None => {
                        let asset = self.layout.asset_path();
                        if asset.exists() {
                            let _ = fs::remove_file(asset);
                        }
                    }
                }
                let _ = restore_file_backups(&file_backups, &self.layout.session_mod_dir());
                let _ = self.reload_model();
                return Err(error);
            }
        };
        self.mod_texts.insert(guid.clone(), name.to_owned());
        self.rebuild_names();
        self.reload_model()?;
        self.selected_session = Some(guid.clone());
        self.selected_connection = None;
        self.route.clear();
        self.changed = true;
        self.file_backups.extend(file_backups);
        let mut warnings = Vec::new();
        if world_map.spline_clones_appended == 0 {
            warnings.push(
                "no 180023 spline was cloned; the new session has no prepopulated routes"
                    .to_owned(),
            );
        }
        warnings.extend(world_map.warnings.clone());
        warnings.extend(session.warnings.clone());
        Ok(AddSessionReport {
            guid,
            name: name.to_owned(),
            clean_name,
            map_pixel: pixel,
            world_x: x_text,
            world_z: z_text,
            world_map,
            session,
            warnings,
        })
    }

    /// `GETSESSIONREGION` for a session in the current asset.
    pub fn session_region(&self, session_guid: &str) -> Result<Option<String>, WorldMapError> {
        get_session_region(&self.asset, session_guid)
    }

    /// Flag image for a session row using its `GETSESSIONREGION` result and
    /// the legacy base-session fallback.
    pub fn flag_icon(&self, session_guid: &str) -> &'static str {
        let region = self.session_region(session_guid).ok().flatten();
        flag_icon_for_session(session_guid, region.as_deref())
    }

    /// Write the edited map to `world_map_01.fc` (`hextofc`).
    pub fn save_fc(&self) -> Result<(), WorldMapError> {
        let xml = fs::read(&self.xml_path).map_err(|source| io_error(&self.xml_path, source))?;
        write_atomic(&self.layout.fc_path(), &xml_to_fc_bytes(&xml)?)?;
        Ok(())
    }

    /// `$BTCLOSE` / `$BTSAVECLOSE` / `$GUI_EVENT_CLOSE` (source 77424–77457):
    /// finish editing the world map.
    ///
    /// * With `save_changes = true` and pending edits, the XML is converted
    ///   back to `world_map_01.fc` (in-process `hextofc`) and saved
    ///   atomically; the working `.xml` is removed.
    /// * With `save_changes = false` and pending edits, the `.fc.last` and
    ///   `assets.xml.last` backups are restored (when they exist), the
    ///   pre-open contents of every `texts_*.xml` are restored, files created
    ///   by the session operations are removed, files deleted by them are
    ///   written back, and the `.xml` is removed.
    /// * With no pending edits the `.xml` is simply removed.
    ///
    /// The asset, texts and session files are written as each operation runs;
    /// the snapshots taken on open/at the first touch are what roll those
    /// writes back when the user discards. This fixes the legacy discard path,
    /// which only restored `.fc`/`assets.xml` and could leave a deleted
    /// session's files missing or a created session's files orphaned. If the
    /// asset did not exist when the editor opened, a newly created asset is
    /// deleted on discard.
    pub fn close(&mut self, save_changes: bool) -> Result<CloseReport, WorldMapError> {
        let mut report = CloseReport::default();
        let xml_path = self.xml_path.clone();
        if self.changed && save_changes {
            self.save_fc()?;
            report.saved = true;
            self.file_backups.clear();
            self.text_backups.clear();
        } else if self.changed && !save_changes {
            let fc_backup = self.layout.fc_backup_path();
            let mut fc_restored = false;
            if fc_backup.is_file() {
                fs::copy(&fc_backup, self.layout.fc_path())
                    .map_err(|source| io_error(&self.layout.fc_path(), source))?;
                report.restored = true;
                fc_restored = true;
            } else {
                report.warnings.push(format!(
                    "backup {} not found; world_map_01.fc left unchanged",
                    fc_backup.display()
                ));
            }
            let asset_backup = self.layout.asset_backup_path();
            if asset_backup.is_file() {
                fs::copy(&asset_backup, self.layout.asset_path())
                    .map_err(|source| io_error(&self.layout.asset_path(), source))?;
                report.restored = true;
            } else if self.asset_existed_at_open {
                report.warnings.push(format!(
                    "backup {} not found; assets.xml left unchanged",
                    asset_backup.display()
                ));
            } else if self.layout.asset_path().exists() {
                fs::remove_file(self.layout.asset_path())
                    .map_err(|source| io_error(&self.layout.asset_path(), source))?;
                // The asset was created during this session; remove the empty
                // export/main/asset directories it introduced as well.
                let asset_path = self.layout.asset_path();
                if let Some(parent) = asset_path.parent() {
                    prune_empty_dirs(parent.to_path_buf(), &self.layout.session_mod_dir());
                }
                report.restored = true;
            }
            // Restore created/overwritten/deleted session files and preview
            // images.
            if !self.file_backups.is_empty() {
                restore_file_backups(&self.file_backups, &self.layout.session_mod_dir())?;
                report.restored = true;
            }
            if !self.text_backups.is_empty() {
                restore_file_backups(&self.text_backups, &self.layout.session_mod_dir())?;
                report.restored = true;
            }
            self.file_backups.clear();
            self.text_backups.clear();
            self.mod_texts = self.mod_texts_at_open.clone();
            self.rebuild_names();
            self.selected_session = None;
            self.selected_connection = None;
            self.route.clear();
            if fc_restored {
                // Rebuild the working XML from the restored .fc so the model
                // reflects the discarded state before the XML is removed.
                let fc_bytes = fs::read(self.layout.fc_path())
                    .map_err(|source| io_error(&self.layout.fc_path(), source))?;
                let xml_bytes = fc_to_xml_bytes(&fc_bytes)?;
                write_atomic(&xml_path, &xml_bytes)?;
            }
            let _ = self.reload_model();
            self.changed = false;
        }
        self.file_backups.clear();
        self.text_backups.clear();
        if xml_path.exists() {
            fs::remove_file(&xml_path).map_err(|source| io_error(&xml_path, source))?;
            report.xml_removed = true;
        }
        self.changed = false;
        Ok(report)
    }
}

fn collect_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files_under(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

fn prune_empty_dirs(mut dir: PathBuf, stop: &Path) {
    while dir != stop && dir.starts_with(stop) {
        if fs::remove_dir(&dir).is_err() {
            break;
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            None => break,
        }
    }
}

/// Restore a file-backup map: write back saved bytes, remove files that did
/// not exist before, and prune directories emptied by those removals.
fn restore_file_backups(
    backups: &BTreeMap<PathBuf, Option<Vec<u8>>>,
    stop_dir: &Path,
) -> Result<(), WorldMapError> {
    for (path, bytes) in backups {
        match bytes {
            Some(bytes) => write_atomic(path, bytes)?,
            None => {
                if path.exists() {
                    fs::remove_file(path).map_err(|source| io_error(path, source))?;
                }
                if let Some(parent) = path.parent() {
                    prune_empty_dirs(parent.to_path_buf(), stop_dir);
                }
            }
        }
    }
    Ok(())
}

fn find_spline_node(
    document: &Document,
    spline_name: &str,
) -> Result<Option<NodeId>, WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("world map XML has no root".to_owned()))?;
    for record in xpath::select_nodes(document, root, "//SplineData/v")? {
        let matches = document
            .child(record, "Name")
            .map(|name| csharp_inner_text(document, name).trim() == spline_name)
            .unwrap_or(false);
        if matches {
            return Ok(Some(record));
        }
    }
    Ok(None)
}

fn set_direct_child_text(
    document: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> Result<(), WorldMapError> {
    if let Some(child) = document.child(parent, name) {
        document.set_text_content(child, value)?;
        return Ok(());
    }
    let child = document.new_element(name)?;
    document.set_text_content(child, value)?;
    document.append_child(parent, child)?;
    Ok(())
}

fn next_spline_id(document: &mut Document) -> Result<u64, WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("world map XML has no root".to_owned()))?;
    if let Some(counter) = xpath::select_single(document, root, "//IdCounter")? {
        let current = autoit_int(&csharp_inner_text(document, counter)).max(0) as u64;
        let next = current.saturating_add(1);
        document.set_text_content(counter, &next.to_string())?;
        return Ok(next);
    }
    // Fallback for a map without IdCounter: one past the highest existing
    // spline id.
    let mut maximum = 0u64;
    for record in xpath::select_nodes(document, root, "//SplineData/v")? {
        if let Some(id) = document.child(record, "Id") {
            let value = autoit_int(&csharp_inner_text(document, id));
            if value > 0 {
                maximum = maximum.max(value as u64);
            }
        }
    }
    Ok(maximum.saturating_add(1))
}

/// Create the reverse `<k>`/`<v>` spline record by cloning the forward `<v>`
/// (fix for the legacy `Auto-reverse route` crash on one-directional splines).
///
/// The clone keeps `SegmentLength` and `ApproximationMapping`; `Name` and `Id`
/// are replaced and `IdCounter` is advanced. The spline writer then clears and
/// refills both point containers in reverse order.
fn create_reverse_spline(
    document: &mut Document,
    forward_name: &str,
    reverse_name: &str,
) -> Result<(), WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("world map XML has no root".to_owned()))?;
    let forward = find_spline_node(document, forward_name)?
        .ok_or_else(|| WorldMapError::SplineNotFound(forward_name.to_owned()))?;
    let spline_data = xpath::select_single(document, root, "//SplineData")?
        .ok_or_else(|| WorldMapError::Invalid("SplineData element missing".to_owned()))?;
    let new_id = next_spline_id(document)?;
    let reverse = document.clone_subtree(forward)?;
    set_direct_child_text(document, reverse, "Name", reverse_name)?;
    set_direct_child_text(document, reverse, "Id", &new_id.to_string())?;
    let key = document.new_element("k")?;
    document.set_text_content(key, reverse_name)?;
    document.append_child(spline_data, key)?;
    document.append_child(spline_data, reverse)?;
    Ok(())
}
