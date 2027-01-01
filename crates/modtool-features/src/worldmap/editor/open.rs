//! Opening the editor and the choice of session and route.

use super::*;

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
        // A text file of another language that lies there (a copy the
        // original made) is rewritten too, so it is put back with the others.
        let others = layout
            .texts_path("german")
            .parent()
            .map(crate::translation::other_text_files)
            .unwrap_or_default();
        for path in others {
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

    pub(super) fn rebuild_names(&mut self) {
        let mut names = self.base_names.clone();
        for (guid, text) in &self.mod_texts {
            names.insert(guid.clone(), text.clone());
        }
        self.names = names;
    }

    /// Snapshot files that an operation may create, overwrite or delete.
    /// Entries already captured by an earlier operation are kept.
    pub(super) fn snapshot_files(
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

    pub(super) fn snapshot_dlc01_files(&self) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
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
}
