//! Adding, renaming and deleting sessions; replacing Trelawney.

use super::*;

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

impl WorldMapEditor {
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
}
