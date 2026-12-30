//! Creating, renaming and removing a session.

use super::*;

/// `CHECKALIENSESSIONS` (source 76808–76831), detection half: list mod folders
/// (other than `[Sessions] ModTool`) that ship a `world_map_01.fc`, ignoring
/// folders already disabled with `-`/`.` prefixes.
///
/// The GUI asks the "Mandatory step" question when this list is non-empty and
/// then calls [`disable_alien_sessions`]. A missing `mods` directory yields an
/// empty list instead of a hard error.
pub fn find_alien_sessions(layout: &WorldMapLayout) -> Result<Vec<String>, WorldMapError> {
    let mods_dir = layout.mods_dir();
    if !mods_dir.is_dir() {
        return Ok(Vec::new());
    }
    let fc_relative = Path::new(WORLD_MAP_DIR_REL).join(WORLD_MAP_FC);
    let mut sessions = Vec::new();
    for entry in fs::read_dir(&mods_dir).map_err(|source| io_error(&mods_dir, source))? {
        let entry = entry.map_err(|source| io_error(&mods_dir, source))?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.starts_with('-') || name.starts_with('.') || name == SESSIONS_MOD_FOLDER {
            continue;
        }
        if path.join(&fc_relative).is_file() {
            sessions.push(name);
        }
    }
    sessions.sort_by_key(|name| name.to_ascii_lowercase());
    Ok(sessions)
}

/// Result of [`disable_alien_sessions`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisableAlienReport {
    /// `(old name, new name)` for every renamed mod folder.
    pub moved: Vec<(String, String)>,
    /// Mods that were listed but had no session maps (left untouched).
    pub skipped_without_session_maps: Vec<String>,
    /// Non-fatal problems.
    pub warnings: Vec<String>,
}

fn validate_mod_folder_name(name: &str) -> Result<(), WorldMapError> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name == SESSIONS_MOD_FOLDER
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name.contains('\0')
    {
        return Err(WorldMapError::Invalid(format!(
            "invalid mod folder name: {name:?}"
        )));
    }
    Ok(())
}

/// `CHECKALIENSESSIONS` (source 76808–76831), action half: disable other
/// session mods by renaming them to `-<name>` after the user confirmed.
///
/// A mod is only renamed when `data/sessions/maps/<subfolder>/*.a7t*` exists,
/// matching the original nested loops. The original called `DirMove` inside the
/// innermost file loop; the port moves once. If `-<name>` already exists, the
/// next free `-<name>.<NNNN>` suffix is used so no other mod is overwritten.
pub fn disable_alien_sessions(
    layout: &WorldMapLayout,
    sessions: &[String],
) -> Result<DisableAlienReport, WorldMapError> {
    let mods_dir = layout.mods_dir();
    let mut report = DisableAlienReport::default();
    for name in sessions {
        validate_mod_folder_name(name)?;
        let source = mods_dir.join(name);
        if !source.is_dir() {
            report
                .warnings
                .push(format!("listed mod folder no longer exists: {name}"));
            continue;
        }
        let maps_dir = source.join(SESSIONS_MAPS_REL);
        let mut has_session_maps = false;
        if maps_dir.is_dir() {
            'outer: for map_entry in
                fs::read_dir(&maps_dir).map_err(|source| io_error(&maps_dir, source))?
            {
                let map_entry = map_entry.map_err(|source| io_error(&maps_dir, source))?;
                let map_path = map_entry.path();
                if !map_path.is_dir() {
                    continue;
                }
                for file_entry in
                    fs::read_dir(&map_path).map_err(|source| io_error(&map_path, source))?
                {
                    let file_entry = file_entry.map_err(|source| io_error(&map_path, source))?;
                    let file_name = file_entry.file_name();
                    let file_name = file_name.to_string_lossy();
                    let lower = file_name.to_ascii_lowercase();
                    if file_entry.path().is_file() && lower.contains(".a7t") {
                        has_session_maps = true;
                        break 'outer;
                    }
                }
            }
        }
        if !has_session_maps {
            report.skipped_without_session_maps.push(name.clone());
            continue;
        }
        let mut destination_name = format!("-{name}");
        let mut counter = 1u32;
        while mods_dir.join(&destination_name).exists() {
            destination_name = format!("-{name}.{counter:04}");
            counter += 1;
            if counter > 9999 {
                return Err(WorldMapError::Invalid(format!(
                    "no free disabled-folder name for {name}"
                )));
            }
        }
        let destination = mods_dir.join(&destination_name);
        fs::rename(&source, &destination).map_err(|error| io_error(&source, error))?;
        report.moved.push((name.clone(), destination_name));
    }
    Ok(report)
}

/// `GETSESSIONREGION($GUID)` (source 76832–76843): resolve a session GUID to
/// its map template's `TemplateRegion`.
///
/// Follows `Session/MapTemplate` → `MapTemplate/TemplateRegion` in the
/// `[Sessions] ModTool` mod asset. Returns `Ok(None)` when the session or its
/// template asset is not represented there (base-game sessions need the
/// fallback map in [`flag_icon_for_session`]).
pub fn get_session_region(
    asset: &Document,
    session_guid: &str,
) -> Result<Option<String>, WorldMapError> {
    validate_guid_token(session_guid)?;
    let session_xpath =
        format!("//ModOp/Asset/Values[Standard/GUID=\"{session_guid}\"]/Session/MapTemplate");
    let Some(template) = xml_select_value(asset, &session_xpath)? else {
        return Ok(None);
    };
    let template = template.trim();
    if template.is_empty() {
        return Ok(None);
    }
    validate_guid_token(template)?;
    let template_xpath =
        format!("//ModOp/Asset/Values[Standard/GUID=\"{template}\"]/MapTemplate/TemplateRegion");
    Ok(xml_select_value(asset, &template_xpath)?
        .map(|region| region.trim().to_owned())
        .filter(|region| !region.is_empty()))
}

pub(super) fn validate_guid_token(guid: &str) -> Result<(), WorldMapError> {
    if guid.is_empty() || !guid.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(WorldMapError::Invalid(format!(
            "expected a decimal GUID, got {guid:?}"
        )));
    }
    Ok(())
}

/// The map layout names offered by `NEWSESSIONFILL` (source 77867–77878):
/// every `*.a7tinfo` in `res/Sessions/<Region>` whose stem is not the region's
/// own `<Region>.a7tinfo`, sorted case-insensitively. A missing region folder
/// yields an empty list.
pub fn new_session_fill(
    layout: &WorldMapLayout,
    region: SessionRegion,
) -> Result<Vec<String>, WorldMapError> {
    let dir = layout.res_sessions_dir().join(region.dir_name());
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut layouts = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|source| io_error(&dir, source))? {
        let entry = entry.map_err(|source| io_error(&dir, source))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let Some(stem) = lower.strip_suffix(".a7tinfo") else {
            continue;
        };
        if stem == region.dir_name().to_ascii_lowercase() {
            continue;
        }
        // Preserve the original file stem's case for the list label.
        let original_stem = &name[..name.len() - ".a7tinfo".len()];
        layouts.push(original_stem.to_owned());
    }
    layouts.sort_by_key(|name| name.to_ascii_lowercase());
    Ok(layouts)
}

/// File paths of one selectable layout (`GETSESSIONNAME` preview + the files
/// `CREATESESSION` copies).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutPreview {
    /// Region of the layout.
    pub region: SessionRegion,
    /// Layout stem, or `None` for the region's default layout.
    pub layout: Option<String>,
    /// Preview PNG (`<layout>.png`; may not exist for some layouts).
    pub png: PathBuf,
    /// `a7t` map file.
    pub a7t: PathBuf,
    /// `a7te` editor header.
    pub a7te: PathBuf,
    /// `a7tinfo` template info.
    pub a7tinfo: PathBuf,
}

/// Build the source paths for a region layout. `layout = None` selects the
/// default `<Region>.*` files; `Some(stem)` selects `<stem>.*`.
pub fn layout_preview(
    layout: &WorldMapLayout,
    region: SessionRegion,
    layout_name: Option<&str>,
) -> Result<LayoutPreview, WorldMapError> {
    let stem = match layout_name {
        Some(name) => {
            validate_layout_name(name)?;
            name.to_owned()
        }
        None => region.dir_name().to_owned(),
    };
    let dir = layout.res_sessions_dir().join(region.dir_name());
    Ok(LayoutPreview {
        region,
        layout: layout_name.map(str::to_owned),
        png: dir.join(format!("{stem}.png")),
        a7t: dir.join(format!("{stem}.a7t")),
        a7te: dir.join(format!("{stem}.a7te")),
        a7tinfo: dir.join(format!("{stem}.a7tinfo")),
    })
}

pub(super) fn validate_layout_name(name: &str) -> Result<(), WorldMapError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.contains('\0')
    {
        return Err(WorldMapError::Invalid(format!(
            "invalid session layout name: {name:?}"
        )));
    }
    Ok(())
}

/// `names.txt` plus the default name, used by `GETSESSIONNAME`'s random-name
/// chooser (source 43066–43071).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionNameCatalog {
    /// Candidate names (`"Pogobuckel's Paradise"` first, then non-empty lines
    /// of `res/Sessions/names.txt`).
    pub names: Vec<String>,
}

impl SessionNameCatalog {
    /// Load the catalog from `res/Sessions/names.txt`; a missing file leaves
    /// only [`DEFAULT_SESSION_NAME`], mirroring the startup code.
    pub fn load(layout: &WorldMapLayout) -> Self {
        let mut names = vec![DEFAULT_SESSION_NAME.to_owned()];
        if let Ok(text) = fs::read_to_string(layout.session_names_file()) {
            for line in text.lines() {
                let name = line.trim_end_matches('\r');
                if !name.is_empty() {
                    names.push(name.to_owned());
                }
            }
        }
        Self { names }
    }

    /// Pick an unused name using [`random_session_name`].
    pub fn suggest(&self, existing: &[String], seed: u64) -> String {
        random_session_name(&self.names, existing, seed)
    }
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

/// Random unused session name, matching `GETSESSIONNAME`'s retry loop
/// (source 77995–78013): pick a random entry from `names`, retry while it is
/// already used by an existing session, give up after a bounded number of
/// attempts (the original gave up after one second).
///
/// `seed` makes the choice reproducible for tests; the GUI passes a changing
/// seed (for example the current time). An empty candidate list returns `""`.
pub fn random_session_name(names: &[String], existing: &[String], seed: u64) -> String {
    if names.is_empty() {
        return String::new();
    }
    let used: BTreeSet<&str> = existing.iter().map(String::as_str).collect();
    let mut state = if seed == 0 {
        0x5EED_1234_ABCD_9876
    } else {
        seed
    };
    let attempts = names.len().saturating_mul(3).max(16);
    for _ in 0..attempts {
        let index = (splitmix64(&mut state) % names.len() as u64) as usize;
        let candidate = &names[index];
        if !used.contains(candidate.as_str()) {
            return candidate.clone();
        }
    }
    String::new()
}

/// `GETSESSIONNAME` defaults and current dialog state (source 77987–78155).
///
/// The GUI dialog owns the input boxes and preview images; this struct holds
/// the name, region, layout list, trader checkboxes and key-binding shortcut.
/// It never copies layout files over `res/` (see deviation 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSessionDialog {
    /// Dialog caption/info text (`$INFO`).
    pub info: String,
    /// Current name input (`$INPUT`).
    pub name: String,
    /// Selected region radio (`$RETARR[1]`).
    pub region: SessionRegion,
    /// Six trader checkboxes (`$TRADER[0..6]`).
    pub traders: [bool; 6],
    /// Keyboard shortcut input (`$DEFAULTKEY`, default "Keypad 7").
    pub keyboard_shortcut: String,
    /// Layout rows from `NEWSESSIONFILL` for `region`.
    pub layouts: Vec<String>,
    /// Selected layout stem, when the user clicked one.
    pub selected_layout: Option<String>,
}

impl NewSessionDialog {
    /// Create the dialog model.
    ///
    /// When `name` is empty, a random unused name is chosen from `catalog`
    /// avoiding `existing_names`. `seed` feeds [`random_session_name`].
    /// `default_region` is the initial radio (`$DEFREGION` 0–3).
    pub fn new(
        layout: &WorldMapLayout,
        catalog: &SessionNameCatalog,
        info: impl Into<String>,
        name: &str,
        default_region: SessionRegion,
        existing_names: &[String],
        seed: u64,
    ) -> Result<Self, WorldMapError> {
        let name = if name.is_empty() {
            catalog.suggest(existing_names, seed)
        } else {
            name.to_owned()
        };
        let layouts = new_session_fill(layout, default_region)?;
        Ok(Self {
            info: info.into(),
            name,
            region: default_region,
            traders: [false; 6],
            keyboard_shortcut: DEFAULT_SESSION_KEY.to_owned(),
            layouts,
            selected_layout: None,
        })
    }

    /// Radio click: switch the region and refresh the layout list
    /// (`NEWSESSIONFILL`), without changing the name.
    pub fn set_region(
        &mut self,
        layout: &WorldMapLayout,
        region: SessionRegion,
    ) -> Result<(), WorldMapError> {
        self.region = region;
        self.layouts = new_session_fill(layout, region)?;
        self.selected_layout = None;
        Ok(())
    }

    /// Layout-list click: set the name input to the layout stem, remember the
    /// selection and return the preview/source paths.
    pub fn choose_layout(
        &mut self,
        layout: &WorldMapLayout,
        layout_name: &str,
    ) -> Result<LayoutPreview, WorldMapError> {
        validate_layout_name(layout_name)?;
        if !self
            .layouts
            .iter()
            .any(|candidate| candidate == layout_name)
        {
            return Err(WorldMapError::Invalid(format!(
                "layout {layout_name:?} is not offered for region {}",
                self.region.dir_name()
            )));
        }
        self.name = layout_name.to_owned();
        self.selected_layout = Some(layout_name.to_owned());
        layout_preview(layout, self.region, Some(layout_name))
    }

    /// Random-name button (`$RANDNAME`): choose another unused name and update
    /// the name input.
    pub fn randomize(&mut self, catalog: &SessionNameCatalog, existing: &[String], seed: u64) {
        let candidate = catalog.suggest(existing, seed);
        if !candidate.is_empty() {
            self.name = candidate;
        }
    }

    /// Convert the dialog values to the `GETSESSIONNAME` return array
    /// (`[name, region, trader flags..., key]`).
    pub fn selection(&self) -> NewSessionSelection {
        NewSessionSelection {
            name: self.name.trim().to_owned(),
            region: self.region,
            traders: self.traders,
            keyboard_shortcut: self.keyboard_shortcut.trim().to_owned(),
            layout: self.selected_layout.clone(),
        }
    }

    /// Validate the name before creating (non-blank, at least one alphanumeric
    /// character after `CLEANSTRING`).
    pub fn validate_name(&self) -> Result<String, WorldMapError> {
        validate_session_name(&self.name)
    }
}

/// The validated values returned by `GETSESSIONNAME` (`$RETARR`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSessionSelection {
    /// `$RETARR[0]`: display name (must be non-empty to create).
    pub name: String,
    /// `$RETARR[1]`: region (`"Moderate"`, `"Colony01"`, `"Arctic"`,
    /// `"Africa"`).
    pub region: SessionRegion,
    /// `$RETARR[2..8]`: trader checkboxes.
    pub traders: [bool; 6],
    /// `$RETARR[8]`: key-binding default key.
    pub keyboard_shortcut: String,
    /// Chosen layout stem (fix: passed directly to `CREATESESSION` instead of
    /// copying over `res/Sessions/<Region>/<Region>.*`).
    pub layout: Option<String>,
}

/// Validate a session display name and return its `CLEANSTRING` clean name.
///
/// Rejects blank names and names whose clean form has no ASCII alphanumeric
/// character (the original allowed `"???"` or `"   "`, producing `_`/`___`
/// folders that collide).
pub fn validate_session_name(name: &str) -> Result<String, WorldMapError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(WorldMapError::Invalid(
            "session name must not be empty".to_owned(),
        ));
    }
    let clean = clean_string(trimmed);
    if clean.is_empty() || !clean.bytes().any(|byte| byte.is_ascii_alphanumeric()) {
        return Err(WorldMapError::Invalid(format!(
            "session name {name:?} has no usable characters after CLEANSTRING"
        )));
    }
    Ok(clean)
}

fn require_modops(document: &Document, what: &str) -> Result<NodeId, WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid(format!("{what} has no root element")))?;
    if document.name(root) != Some("ModOps") {
        return Err(WorldMapError::Invalid(format!(
            "{what} root is <{}>, expected <ModOps>",
            document.name(root).unwrap_or("?")
        )));
    }
    Ok(root)
}

pub(super) fn parse_empty_modops() -> Result<Document, WorldMapError> {
    Document::parse("<ModOps></ModOps>").map_err(WorldMapError::from)
}

pub(super) fn load_asset_document(
    layout: &WorldMapLayout,
) -> Result<(Document, bool), WorldMapError> {
    let path = layout.asset_path();
    if path.is_file() {
        let document = read_document(&path)?;
        require_modops(&document, "assets.xml")?;
        Ok((document, true))
    } else {
        Ok((parse_empty_modops()?, false))
    }
}

pub(super) fn save_asset_document(
    layout: &WorldMapLayout,
    document: &Document,
) -> Result<(), WorldMapError> {
    write_modops(&layout.asset_path(), &document.to_string())?;
    Ok(())
}

/// Append XML fragments (already escaped) as children of the `<ModOps>` root.
pub(super) fn append_fragments(
    document: &mut Document,
    fragments: &str,
) -> Result<usize, WorldMapError> {
    let root = require_modops(document, "assets.xml")?;
    let wrapper = format!("<Fragment>{fragments}</Fragment>");
    let source = Document::parse(&wrapper)?;
    let source_root = source
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("fragment wrapper has no root".to_owned()))?;
    let before = document.child_elements(root).count();
    import_children(document, &source, source_root, root)?;
    Ok(document.child_elements(root).count().saturating_sub(before))
}

fn comment_text(raw: &str) -> String {
    xml_comment_text(raw)
}

pub(super) fn find_texts_document(
    layout: &WorldMapLayout,
) -> Result<(Document, String), WorldMapError> {
    let german = layout.texts_path("german");
    if german.is_file() {
        let document = read_document(&german)?;
        require_modops(&document, "texts_german.xml")?;
        return Ok((document, "german".to_owned()));
    }
    for language in TEXT_LANGUAGES {
        let path = layout.texts_path(language);
        if path.is_file() {
            let document = read_document(&path)?;
            require_modops(&document, &format!("texts_{language}.xml"))?;
            return Ok((document, language.to_owned()));
        }
    }
    Ok((parse_empty_modops()?, "german".to_owned()))
}

/// Read all custom `Text` entries from the session mod's text files (German
/// preferred, then the first available language).
pub fn load_session_texts(
    layout: &WorldMapLayout,
) -> Result<BTreeMap<String, String>, WorldMapError> {
    let (document, _) = find_texts_document(layout)?;
    let root = require_modops(&document, "texts")?;
    let mut texts = BTreeMap::new();
    for node in xpath::select_nodes(&document, root, "//ModOp/Text")? {
        let Some(guid) = first_child_text(&document, node, "GUID") else {
            continue;
        };
        let guid = guid.trim().to_owned();
        if guid.is_empty() {
            continue;
        }
        let text = first_child_text(&document, node, "Text").unwrap_or_default();
        texts.insert(guid, text);
    }
    Ok(texts)
}

fn ensure_text_anchor(document: &mut Document) -> Result<NodeId, WorldMapError> {
    let root = require_modops(document, "texts")?;
    for child in document.child_elements(root) {
        if document.name(child) != Some("ModOp") {
            continue;
        }
        let is_anchor = document
            .attr(child, "Type")
            .is_some_and(|value| value == "add")
            && document
                .attr(child, "Path")
                .is_some_and(|value| value == "/TextExport/Texts");
        if is_anchor {
            return Ok(child);
        }
    }
    let anchor = document.new_element("ModOp")?;
    document.set_attr(anchor, "Type", "add")?;
    document.set_attr(anchor, "Path", "/TextExport/Texts")?;
    document.append_child(root, anchor)?;
    Ok(anchor)
}

pub(super) fn set_text_entry(
    document: &mut Document,
    guid: &str,
    text: &str,
) -> Result<(), WorldMapError> {
    let anchor = ensure_text_anchor(document)?;
    let existing: Vec<NodeId> = document
        .children_named(anchor, "Text")
        .filter(|&node| {
            document
                .child(node, "GUID")
                .map(|guid_node| csharp_inner_text(document, guid_node).trim() == guid)
                .unwrap_or(false)
        })
        .collect();
    for node in existing {
        if document.parent(node).is_some() {
            document.remove(node)?;
        }
    }
    let entry = document.new_element("Text")?;
    let guid_node = document.new_element("GUID")?;
    document.set_text_content(guid_node, guid)?;
    let text_node = document.new_element("Text")?;
    if !text.is_empty() {
        document.set_text_content(text_node, text)?;
    }
    document.append_child(entry, guid_node)?;
    document.append_child(entry, text_node)?;
    document.append_child(anchor, entry)?;
    Ok(())
}

fn remove_text_entry(document: &mut Document, guid: &str) -> Result<bool, WorldMapError> {
    let root = require_modops(document, "texts")?;
    let mut removed = false;
    for node in xpath::select_nodes(document, root, "//ModOp/Text")? {
        let matches = document
            .child(node, "GUID")
            .map(|guid_node| csharp_inner_text(document, guid_node).trim() == guid)
            .unwrap_or(false);
        if matches && document.parent(node).is_some() {
            document.remove(node)?;
            removed = true;
        }
    }
    Ok(removed)
}

/// Save the German text asset and copy the same bytes to all eleven other
/// languages (all twelve [`TEXT_LANGUAGES`] plus German). Returns the written
/// paths with the German file first.
pub(super) fn write_all_text_languages(
    layout: &WorldMapLayout,
    document: &Document,
) -> Result<Vec<PathBuf>, WorldMapError> {
    let german = layout.texts_path("german");
    save_pretty(document, &german)?;
    let bytes = fs::read(&german).map_err(|source| io_error(&german, source))?;
    let mut written = vec![german];
    for language in TEXT_LANGUAGES {
        let path = layout.texts_path(language);
        write_atomic(&path, &bytes)?;
        written.push(path);
    }
    Ok(written)
}

pub(super) fn welcome_text(session_name: &str) -> String {
    format!("\"{session_name}\" betreten")
}

/// A session reference used for the `SessionSwitch` list and comments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionPeer {
    /// Session GUID.
    pub guid: String,
    /// Display name (`TEXTFORID`).
    pub name: String,
}

/// A known existing session used for `TransferData` durations/directions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferPeer {
    /// Session GUID.
    pub guid: String,
    /// Display name.
    pub name: String,
    /// Dummy world X text.
    pub x: String,
    /// Dummy world Z text.
    pub z: String,
}

impl TransferPeer {
    /// Numeric X/Z coordinates.
    pub fn coordinates(&self) -> Result<(f64, f64), WorldMapError> {
        let x = parse_coordinate(&self.x, &format!("session {} x", self.guid))?;
        let z = parse_coordinate(&self.z, &format!("session {} z", self.guid))?;
        Ok((x, z))
    }
}

fn modop_session_switch(peer: &SessionPeer) -> String {
    format!(
        "<ModOp Type=\"add\" GUID=\"{SESSION_SWITCH_ANCHOR_GUID}\" Path=\"//RouteAlchemy/SessionSwitch\">\n\
         <Item>\n\
         <!-- {} -->\n\
         <LeavingSession>{}</LeavingSession>\n\
         <LoadedGood>{SESSION_SWITCH_LOADED_GOOD}</LoadedGood>\n\
         <UpgradedGood>{SESSION_SWITCH_UPGRADED_GOOD}</UpgradedGood>\n\
         </Item>\n\
         </ModOp>\n",
        comment_text(&peer.name),
        xml_escape_text(&peer.guid)
    )
}

/// The "Shrink Crown Falls" replacement ModOp (`Trelawney`, source 77258–77282
/// and 77595–77615).
pub(super) fn modop_trelawney() -> String {
    format!(
        "<ModOp Type=\"Replace\" GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\" Path=\"/\">\n\
         <Asset>\n\
         <Template>MapTemplate</Template>\n\
         <Values>\n\
         <Standard>\n\
         <GUID>{MAP_TEMPLATE_ANCHOR_GUID}</GUID>\n\
         <Name>moderate_c_01</Name>\n\
         </Standard>\n\
         <MapTemplate>\n\
         <IslandSize>Large</IslandSize>\n\
         <TemplateFilename>mods/[Sessions] ModTool/data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01/moderate_c_01.a7t</TemplateFilename>\n\
         <TemplateSize>Large</TemplateSize>\n\
         <TemplateRegion>Moderate</TemplateRegion>\n\
         <TemplateMapType>Archipelago</TemplateMapType>\n\
         <TemplateSubRegion>SecondaryRegion</TemplateSubRegion>\n\
         <FixedPreplacedParticipants>\n\
         <Item>\n\
         <ParticipantID>Third_party_06_Nate</ParticipantID>\n\
         </Item>\n\
         <Item>\n\
         <ParticipantID>Third_party_09_Vasco_Silva</ParticipantID>\n\
         </Item>\n\
         </FixedPreplacedParticipants>\n\
         </MapTemplate>\n\
         </Values>\n\
         </Asset>\n\
         </ModOp>\n"
    )
}

fn transfer_item(peer_guid: &str, comment: &str, duration: i64, direction: &str) -> String {
    format!(
        "<Item>\n\
         <!-- {} -->\n\
         <Session>{}</Session>\n\
         <Duration>{duration}</Duration>\n\
         <Direction>{direction}</Direction>\n\
         </Item>\n",
        comment_text(comment),
        xml_escape_text(peer_guid)
    )
}

fn icon_asset_fragment(anchor: &str, guid: &str, name: &str, icon_filename: &str) -> String {
    format!(
        "<ModOp Type=\"addNextSibling\" GUID=\"{anchor}\">\n\
         <Asset>\n\
         <Template>Icon</Template>\n\
         <Values>\n\
         <Standard>\n\
         <GUID>{}</GUID>\n\
         <Name>{}</Name>\n\
         <IconFilename>{}</IconFilename>\n\
         </Standard>\n\
         </Values>\n\
         </Asset>\n\
         </ModOp>\n",
        xml_escape_text(guid),
        xml_escape_text(name),
        xml_escape_text(icon_filename)
    )
}

/// Build the asset ModOps appended by `CREATESESSION` (source 77552–77849).
#[allow(clippy::too_many_arguments)]
fn build_session_fragments(
    request: &CreateSessionRequest<'_>,
    session_guid: &str,
    clean_name: &str,
    guid_template: &str,
    guid_trading_background: &str,
    guid_trading_icon: &str,
    guid_worldmap_background: &str,
    guid_keymap: &str,
    transfer_items_new_session: &[(TransferPeer, i64)],
    peer_transfer_entries: &[(TransferPeer, i64)],
) -> String {
    let session_name = request.session_name;
    let region = request.region;
    let mut fragments = String::new();

    // 1. Session switch list: all custom sessions (including the new one).
    for peer in request.custom_sessions {
        fragments.push_str(&modop_session_switch(peer));
    }

    // 2. Optional Crown Falls replacement.
    if request.replace_trelawney {
        fragments.push_str(&modop_trelawney());
    }

    // 3. Session asset.
    let mut transfer_data = String::new();
    for (peer, duration) in transfer_items_new_session {
        let (peer_x, peer_z) = peer.coordinates().unwrap_or((0.0, 0.0));
        let direction = get_direction(request.world_x, peer_x, request.world_z, peer_z);
        transfer_data.push_str(&transfer_item(&peer.guid, &peer.name, *duration, direction));
    }
    let region_node = match region.region_asset_guid() {
        Some(guid) => format!("<Region>{guid}</Region>\n"),
        None => String::new(),
    };
    let session_asset = format!(
        "<ModOp Type=\"addNextSibling\" GUID=\"{SESSION_ANCHOR_GUID}\">\n\
         <Asset>\n\
         <Template>{}</Template>\n\
         <Values>\n\
         <Standard>\n\
         <GUID>{}</GUID>\n\
         <Name>{SESSION_STANDARD_NAME}</Name>\n\
         <IconFilename>data/modgraphics/{}.png</IconFilename>\n\
         </Standard>\n\
         <Session>\n\
         <MapTemplate>{}</MapTemplate>\n\
         <CameraLoopSequence1>{CAMERA_LOOP_SEQUENCE_1}</CameraLoopSequence1>\n\
         <CameraLoopSequence2>{CAMERA_LOOP_SEQUENCE_2}</CameraLoopSequence2>\n\
         <AllowAdvancedCameraSettings>1</AllowAdvancedCameraSettings>\n\
         {region_node}<TransferData>\n\
         {transfer_data}</TransferData>\n\
         <SpawnStartShipAndKontor>0</SpawnStartShipAndKontor>\n\
         <SecondPartiesMaySettleHere>1</SecondPartiesMaySettleHere>\n\
         <WorldMapCardBackground>{guid_worldmap_background}</WorldMapCardBackground>\n\
         <WorldMapAsset>{}</WorldMapAsset>\n\
         <SecondPartyReferenceUnlock>{SECOND_PARTY_REFERENCE_UNLOCK}</SecondPartyReferenceUnlock>\n\
         <SecondPartyForceFollowPlayer>1</SecondPartyForceFollowPlayer>\n\
         <SecondPartyMotivation>\n\
         <TargetPopulation>{SECOND_PARTY_POPULATION}</TargetPopulation>\n\
         <TargetAmount>{SECOND_PARTY_AMOUNT}</TargetAmount>\n\
         </SecondPartyMotivation>\n\
         </Session>\n\
         <Text>\n\
         <LocaText>\n\
         <English>\n\
         <Text>{}</Text>\n\
         <Status>Exported</Status>\n\
         <ExportCount>2</ExportCount>\n\
         </English>\n\
         </LocaText>\n\
         </Text>\n\
         <Locked>\n\
         <DefaultLockedState>0</DefaultLockedState>\n\
         </Locked>\n\
         <WorldMapSound>\n\
         <UIClickEvent>{WORLD_MAP_SOUND_EVENT}</UIClickEvent>\n\
         </WorldMapSound>\n\
         </Values>\n\
         <ModTool>\n\
         <UsedGUIDs>{guid_template};{guid_trading_background};{guid_trading_icon};{guid_worldmap_background};{guid_keymap}</UsedGUIDs>\n\
         </ModTool>\n\
         </Asset>\n\
         </ModOp>\n",
        region.template_name(),
        xml_escape_text(session_guid),
        xml_escape_text(clean_name),
        xml_escape_text(guid_template),
        xml_escape_text(region.world_map_asset()),
        xml_escape_text(clean_name),
    );
    fragments.push_str(&session_asset);

    // 4. Coop session icon notification item.
    fragments.push_str(&format!(
        "<ModOp Type=\"add\" GUID=\"500927\" Path=\"/Values/SideNotificationsArchive/CoopSessionIcons\">\n\
         <Item>\n\
         <Session>{}</Session>\n\
         <Icon>data/ui/2kimages/main/icons/icon_session_{}.png</Icon>\n\
         </Item>\n\
         </ModOp>\n",
        xml_escape_text(session_guid),
        xml_escape_text(clean_name)
    ));

    // 5–7. The three icon assets.
    fragments.push_str(&icon_asset_fragment(
        "501683",
        guid_trading_background,
        &format!("{session_name} Background"),
        &format!("data/modgraphics/session_btn_{clean_name}.png"),
    ));
    fragments.push_str(&icon_asset_fragment(
        "501342",
        guid_trading_icon,
        &format!("{session_name} Icon"),
        &format!("data/modgraphics/{clean_name}.png"),
    ));
    fragments.push_str(&icon_asset_fragment(
        "500875",
        guid_worldmap_background,
        &format!("{session_name} Background"),
        &format!("data/modgraphics/bg_worldcard_{clean_name}.png"),
    ));

    // 8. Session list entry.
    fragments.push_str(&format!(
        "<ModOp Type=\"add\" GUID=\"501680\" Path=\"/Values/SessionScene/SessionList\">\n\
         <Item>\n\
         <Session>{}</Session>\n\
         <Icon>{guid_trading_icon}</Icon>\n\
         <Text>{guid_keymap}</Text>\n\
         <Background>{guid_trading_background}</Background>\n\
         </Item>\n\
         </ModOp>\n",
        xml_escape_text(session_guid)
    ));

    // 9. World-map release list.
    fragments.push_str(&format!(
        "<ModOp Type=\"add\" GUID=\"180036\" Path=\"/Values/WorldMap/ReleaseSessions\">\n\
         <Item>\n\
         <Session>{}</Session>\n\
         </Item>\n\
         </ModOp>\n",
        xml_escape_text(session_guid)
    ));

    // 10. TransferData item in every other known session (direction to the new
    //     session). The comment is the new session's name (fix, source 77746
    //     used the peer's name).
    for (peer, duration) in peer_transfer_entries {
        let (peer_x, peer_z) = peer.coordinates().unwrap_or((0.0, 0.0));
        let direction = get_direction(peer_x, request.world_x, peer_z, request.world_z);
        fragments.push_str(&format!(
            "<ModOp Type=\"add\" GUID=\"{}\" Path=\"/Values/Session/TransferData\">\n\
             {}</ModOp>\n",
            xml_escape_text(&peer.guid),
            transfer_item(session_guid, session_name, *duration, direction)
        ));
    }

    // 11. MapTemplate asset.
    let mut participants = String::new();
    for (index, trader) in SESSION_TRADERS.iter().enumerate() {
        if request.traders.get(index).copied().unwrap_or(false) {
            participants.push_str(&format!(
                "<Item>\n<ParticipantID>{}</ParticipantID>\n</Item>\n",
                trader.id
            ));
        }
    }
    fragments.push_str(&format!(
        "<ModOp Type=\"addNextSibling\" GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\">\n\
         <Asset>\n\
         <Template>MapTemplate</Template>\n\
         <Values>\n\
         <Standard>\n\
         <GUID>{}</GUID>\n\
         <Name>{}</Name>\n\
         </Standard>\n\
         <MapTemplate>\n\
         <IslandSize>Large</IslandSize>\n\
         <TemplateFilename>mods/[Sessions] ModTool/data/sessions/maps/{}/{}.a7t</TemplateFilename>\n\
         <TemplateSize>Large</TemplateSize>\n\
         <TemplateRegion>{}</TemplateRegion>\n\
         <TemplateMapType>Corners</TemplateMapType>\n\
         <FixedPreplacedParticipants>\n\
         {participants}</FixedPreplacedParticipants>\n\
         </MapTemplate>\n\
         </Values>\n\
         </Asset>\n\
         </ModOp>\n",
        xml_escape_text(guid_template),
        xml_escape_text(clean_name),
        xml_escape_text(clean_name),
        xml_escape_text(clean_name),
        xml_escape_text(region.dir_name()),
    ));

    // 12. Key binding.
    fragments.push_str(&format!(
        "<ModOp Type=\"add\" GUID=\"2001271\" Path=\"/Values/GUIConfig/KeyBindings\">\n\
         <Item>\n\
         <DefaultKey>{}</DefaultKey>\n\
         <Command>{KEY_BINDING_COMMAND_PREFIX}({})</Command>\n\
         <Text>{guid_keymap}</Text>\n\
         <Active>Session;WorldMap</Active>\n\
         <Identifier>{}</Identifier>\n\
         </Item>\n\
         </ModOp>\n",
        xml_escape_text(request.keyboard_shortcut),
        xml_escape_text(session_guid),
        xml_escape_text(session_guid)
    ));
    fragments
}

/// Request for [`create_session`] (`CREATESESSION`, source 77552–77849).
///
/// The five auxiliary GUIDs (map template, trading background, trading icon,
/// world-map background, key map) are allocated through the supplied
/// [`GuidRegistry`] by [`create_session`], exactly like the five
/// `GETFREEGUID("1999807000")` calls in the original.
#[derive(Debug, Clone, PartialEq)]
pub struct CreateSessionRequest<'a> {
    /// New session GUID (`GETFREEGUID("1999807000")`).
    pub session_guid: &'a str,
    /// New session display name.
    pub session_name: &'a str,
    /// Selected region.
    pub region: SessionRegion,
    /// Chosen layout stem (`GETSESSIONNAME`); `None` copies `<Region>.*`.
    pub layout: Option<&'a str>,
    /// Six trader checkboxes.
    pub traders: [bool; 6],
    /// Key-binding default key.
    pub keyboard_shortcut: &'a str,
    /// Full-precision world X (`CALCX($ADDX)`).
    pub world_x: f64,
    /// Full-precision world Z (`CALCZ($ADDY)`).
    pub world_z: f64,
    /// Known existing sessions (excluding the new one) that receive
    /// `TransferData` entries and durations.
    pub transfer_peers: &'a [TransferPeer],
    /// Custom sessions including the new one, in list order, for the
    /// `SessionSwitch` ModOps.
    pub custom_sessions: &'a [SessionPeer],
    /// `$G_REPLACE_TRELAWNEY`.
    pub replace_trelawney: bool,
}

/// Result of [`create_session`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionCreateReport {
    /// Session GUID.
    pub session_guid: String,
    /// `CLEANSTRING` folder/icon stem.
    pub clean_name: String,
    /// Region.
    pub region: Option<SessionRegion>,
    /// Session map folder.
    pub session_dir: PathBuf,
    /// Files copied into the mod.
    pub files_copied: Vec<PathBuf>,
    /// Asset file written.
    pub asset_path: PathBuf,
    /// Text files written (German first).
    pub text_files: Vec<PathBuf>,
    /// Image/text assets touched.
    pub modops_appended: usize,
    /// Non-fatal notes.
    pub warnings: Vec<String>,
}

pub(super) fn ensure_source_file(path: &Path) -> Result<(), WorldMapError> {
    if path.is_file() {
        Ok(())
    } else {
        Err(WorldMapError::MissingFile(path.to_path_buf()))
    }
}

/// `CREATESESSION($SESSION_GUID, $SESSION_NAME, $WMFLAGS, $REGION, $IX, $IY,
/// $NEWSESSION)` (source 77552–77849): copy the session map/UI files and add
/// the session, template, icon, text, transfer-data, release, key-binding and
/// session-switch ModOps.
///
/// The caller must already have added the dummy group/spline records (`
/// AssetFix -w` → [`assetfix::fix_world_map`] in [`WorldMapEditor::add_session`])
/// and allocated a free GUID. `custom_sessions` must include the new session
/// and every existing custom session in list order; `transfer_peers` holds
/// every existing *known* session (the original used `$WMFLAGS`, which was the
/// known-session list unless "Show other" changed it — see deviation 9).
///
/// All source files are validated before the first write. The chosen layout
/// is copied directly from `res/Sessions/<Region>/<layout>.*`; `res` is not
/// modified. The five auxiliary GUIDs are allocated through `registry` in the
/// same order as the original five `GETFREEGUID("1999807000")` calls. Duplicate
/// display/clean names are rejected by [`WorldMapEditor::add_session`], which
/// knows the current session list; a direct caller of `create_session` must
/// check the name itself.
pub fn create_session(
    layout: &WorldMapLayout,
    request: &CreateSessionRequest<'_>,
    registry: &mut GuidRegistry,
) -> Result<SessionCreateReport, WorldMapError> {
    let session_guid = request.session_guid.trim();
    validate_guid_token(session_guid)?;
    let guid_value = session_guid
        .parse::<u64>()
        .map_err(|_| WorldMapError::Invalid(format!("invalid session GUID {session_guid:?}")))?;
    if guid_value < u64::from(BASE_GUID_LOWEST) {
        return Err(WorldMapError::NotCustomSession(session_guid.to_owned()));
    }
    let session_name = request.session_name.trim();
    let clean_name = validate_session_name(session_name)?;
    if request.replace_trelawney {
        ensure_source_file(&layout.res_sessions_dir().join("Trelawney/trelawney.a7t"))?;
        ensure_source_file(&layout.res_sessions_dir().join("Trelawney/trelawney.a7te"))?;
        ensure_source_file(
            &layout
                .res_sessions_dir()
                .join("Trelawney/trelawney.a7tinfo"),
        )?;
    }
    for peer in request.transfer_peers {
        validate_guid_token(&peer.guid)?;
        // Validate coordinates before touching any file.
        peer.coordinates()?;
    }
    for peer in request.custom_sessions {
        validate_guid_token(&peer.guid)?;
    }
    if request
        .transfer_peers
        .iter()
        .any(|peer| peer.guid == session_guid)
    {
        return Err(WorldMapError::Invalid(
            "transfer_peers must not contain the new session".to_owned(),
        ));
    }
    if !request
        .custom_sessions
        .iter()
        .any(|peer| peer.guid == session_guid)
    {
        return Err(WorldMapError::Invalid(
            "custom_sessions must include the new session".to_owned(),
        ));
    }

    // Validate the layout source files and UI images before writing anything.
    let preview = layout_preview(layout, request.region, request.layout)?;
    ensure_source_file(&preview.a7t)?;
    ensure_source_file(&preview.a7te)?;
    ensure_source_file(&preview.a7tinfo)?;
    let ui_dir = layout
        .res_sessions_dir()
        .join(format!("{}_ui", request.region.dir_name()))
        .join("modgraphics");
    ensure_source_file(&ui_dir.join("bg_worldcard.png"))?;
    ensure_source_file(&ui_dir.join("icon.png"))?;
    ensure_source_file(&ui_dir.join("session_btn.png"))?;

    // Load the asset and text documents and construct the new content in
    // memory before writing.
    let (mut asset, _asset_existed) = load_asset_document(layout)?;
    xml_delete_nodes(&mut asset, "//ModOp[@GUID=\"140011\"]")?;
    xml_delete_nodes(
        &mut asset,
        &format!("//ModOp[Asset/Values/Standard/GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\"]"),
    )?;

    let guid_template = registry
        .allocate_from(Guid::new(SESSION_GUID_BASE), "session map template")?
        .to_string();
    let guid_trading_background = registry
        .allocate_from(Guid::new(SESSION_GUID_BASE), "session trading background")?
        .to_string();
    let guid_trading_icon = registry
        .allocate_from(Guid::new(SESSION_GUID_BASE), "session trading icon")?
        .to_string();
    let guid_worldmap_background = registry
        .allocate_from(Guid::new(SESSION_GUID_BASE), "session world map background")?
        .to_string();
    let guid_keymap = registry
        .allocate_from(Guid::new(SESSION_GUID_BASE), "session key map")?
        .to_string();

    let mut transfer_items = Vec::with_capacity(request.transfer_peers.len());
    let mut peer_entries = Vec::with_capacity(request.transfer_peers.len());
    for peer in request.transfer_peers {
        let (peer_x, peer_z) = peer.coordinates()?;
        let duration = get_duration(peer_x, request.world_x, peer_z, request.world_z);
        transfer_items.push((peer.clone(), duration));
        peer_entries.push((peer.clone(), duration));
    }
    let fragments = build_session_fragments(
        request,
        session_guid,
        &clean_name,
        &guid_template,
        &guid_trading_background,
        &guid_trading_icon,
        &guid_worldmap_background,
        &guid_keymap,
        &transfer_items,
        &peer_entries,
    );
    let appended = append_fragments(&mut asset, &fragments)?;

    let (mut texts, _language) = find_texts_document(layout)?;
    set_text_entry(&mut texts, session_guid, session_name)?;
    set_text_entry(&mut texts, &guid_keymap, &welcome_text(session_name))?;

    // Everything is built; copy files and save.
    let mut report = SessionCreateReport {
        session_guid: session_guid.to_owned(),
        clean_name: clean_name.clone(),
        region: Some(request.region),
        session_dir: layout
            .session_mod_dir()
            .join(SESSIONS_MAPS_REL)
            .join(&clean_name),
        asset_path: layout.asset_path(),
        warnings: Vec::new(),
        ..SessionCreateReport::default()
    };

    let session_dir = report.session_dir.clone();
    fs::create_dir_all(&session_dir).map_err(|source| io_error(&session_dir, source))?;
    for (source, extension) in [
        (&preview.a7t, "a7t"),
        (&preview.a7te, "a7te"),
        (&preview.a7tinfo, "a7tinfo"),
    ] {
        let destination = layout.session_map_path(&clean_name, extension);
        fs::copy(source, &destination).map_err(|source| io_error(&destination, source))?;
        report.files_copied.push(destination);
    }
    let graphics_dir = layout.session_mod_dir().join(MODGRAPHICS_REL);
    fs::create_dir_all(&graphics_dir).map_err(|source| io_error(&graphics_dir, source))?;
    for (source_name, destination_name) in [
        ("bg_worldcard.png", format!("bg_worldcard_{clean_name}.png")),
        ("icon.png", format!("{clean_name}.png")),
        ("session_btn.png", format!("session_btn_{clean_name}.png")),
    ] {
        let source = ui_dir.join(source_name);
        let destination = graphics_dir.join(destination_name);
        fs::copy(&source, &destination).map_err(|source| io_error(&destination, source))?;
        report.files_copied.push(destination);
    }
    if request.replace_trelawney {
        let trelawney_dir = layout
            .session_mod_dir()
            .join("data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01");
        fs::create_dir_all(&trelawney_dir).map_err(|source| io_error(&trelawney_dir, source))?;
        for (source_name, destination_name) in [
            ("trelawney.a7t", "moderate_c_01.a7t"),
            ("trelawney.a7te", "moderate_c_01.a7te"),
            ("trelawney.a7tinfo", "moderate_c_01.a7tinfo"),
        ] {
            let source = layout
                .res_sessions_dir()
                .join("Trelawney")
                .join(source_name);
            let destination = trelawney_dir.join(destination_name);
            fs::copy(&source, &destination).map_err(|source| io_error(&destination, source))?;
            report.files_copied.push(destination);
        }
    } else {
        let dlc01 = layout.session_mod_dir().join("data/dlc01");
        if dlc01.exists() {
            fs::remove_dir_all(&dlc01).map_err(|source| io_error(&dlc01, source))?;
        }
    }
    save_asset_document(layout, &asset)?;
    report.modops_appended = appended;
    report.text_files = write_all_text_languages(layout, &texts)?;
    Ok(report)
}

pub(super) fn used_guids_for_session(
    asset: &Document,
    session_guid: &str,
) -> Result<Option<Vec<String>>, WorldMapError> {
    let xpath = format!("//ModOp/Asset[Values/Standard/GUID=\"{session_guid}\"]/ModTool/UsedGUIDs");
    let Some(value) = xml_select_value(asset, &xpath)? else {
        return Ok(None);
    };
    let parts: Vec<String> = value
        .split(';')
        .map(|part| part.trim().to_owned())
        .collect();
    if parts.iter().any(|part| part.is_empty()) {
        return Ok(None);
    }
    Ok(Some(parts))
}

pub(super) fn session_keymap_guid(
    asset: &Document,
    session_guid: &str,
) -> Result<Option<String>, WorldMapError> {
    let xpath = format!("//ModOp[Item/Identifier=\"{session_guid}\"]/Item/Text");
    if let Some(value) = xml_select_value(asset, &xpath)? {
        let value = value.trim();
        if !value.is_empty() {
            return Ok(Some(value.to_owned()));
        }
    }
    Ok(used_guids_for_session(asset, session_guid)?.and_then(|parts| parts.get(4).cloned()))
}

fn clean_name_from_template_filename(value: &str) -> Option<String> {
    let normalized = value.replace('\\', "/");
    let segments: Vec<&str> = normalized
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let maps_index = segments.iter().position(|part| *part == "maps")?;
    let candidate = segments.get(maps_index + 1)?;
    let clean = clean_string(candidate);
    if clean.is_empty() { None } else { Some(clean) }
}

fn clean_name_from_icon_filename(value: &str) -> Option<String> {
    let normalized = value.replace('\\', "/");
    let file_name = normalized.rsplit('/').next()?;
    let stem = file_name.strip_suffix(".png").unwrap_or(file_name);
    let stripped = stem
        .strip_prefix("bg_worldcard_")
        .or_else(|| stem.strip_prefix("session_btn_"))
        .unwrap_or(stem);
    let clean = clean_string(stripped);
    if clean.is_empty() || clean == "icon" || clean == "bg_worldcard" || clean == "session_btn" {
        return None;
    }
    Some(clean)
}

/// Extract every clean name associated with a session from the mod asset
/// (template path, UIM icon paths, session icon) so removal also works after a
/// rename (deviation 13).
pub(super) fn session_clean_name_candidates(
    asset: &Document,
    guid: &str,
    used: Option<&[String]>,
    fallback_display: &str,
) -> Result<BTreeSet<String>, WorldMapError> {
    let mut candidates = BTreeSet::new();
    let display_clean = clean_string(fallback_display);
    if !display_clean.is_empty() {
        candidates.insert(display_clean);
    }
    let guid_clean = clean_string(guid);
    if !guid_clean.is_empty() {
        candidates.insert(guid_clean);
    }
    if let Some(parts) = used {
        if let Some(template) = parts.first() {
            validate_guid_token(template)?;
            let xpath = format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{template}\"]/Asset/Values/MapTemplate/TemplateFilename"
            );
            if let Some(value) = xml_select_value(asset, &xpath)?
                && let Some(clean) = clean_name_from_template_filename(&value)
            {
                candidates.insert(clean);
            }
        }
        for part in parts.iter().take(4) {
            validate_guid_token(part)?;
            let xpath = format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{part}\"]/Asset/Values/Standard/IconFilename"
            );
            if let Some(value) = xml_select_value(asset, &xpath)?
                && let Some(clean) = clean_name_from_icon_filename(&value)
            {
                candidates.insert(clean);
            }
        }
    }
    Ok(candidates)
}

/// Result of [`remove_session`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionRemoveReport {
    /// Guid removed.
    pub guid: String,
    /// Clean names whose files were checked.
    pub clean_names: Vec<String>,
    /// Files removed.
    pub removed_files: Vec<PathBuf>,
    /// ModOp elements removed.
    pub removed_modops: usize,
    /// Text GUIDs removed (session and key map).
    pub removed_texts: Vec<String>,
    /// Number of `SessionSwitch` ModOps rebuilt for remaining custom sessions.
    pub session_switch_items: usize,
    /// Non-fatal problems (for example a malformed `UsedGUIDs` value).
    pub warnings: Vec<String>,
}

/// `REMOVESESSION($SESSION_GUID, $FORCE = 0)` (source 77491–77551): remove the
/// session's files, ModOps and text labels.
///
/// The original `$FORCE` parameter is unused; a Rust `force` argument would
/// have no effect either, so it is omitted. This function does **not** touch
/// the world-map XML — the original handler first ran `AssetFix.exe -d`
/// ([`assetfix::delete_world_map`]); [`WorldMapEditor::delete_session`]
/// performs both in order.
///
/// Improvements over the original:
/// * clean names are resolved from the asset (`TemplateFilename`, icon paths)
///   as well as the current display name, so renamed sessions do not leak
///   files;
/// * the `SessionSwitch` list is rebuilt from `remaining_custom_sessions`
///   (pass `Some` after deleting the world-map entries; `None` only removes
///   the deleted session's own switch item);
/// * a malformed/missing `UsedGUIDs` is reported and the session asset is still
///   removed (related template/icon ModOps may then remain, as in the legacy
///   code).
pub fn remove_session(
    layout: &WorldMapLayout,
    session_guid: &str,
    names: &NameTable,
    remaining_custom_sessions: Option<&[SessionPeer]>,
) -> Result<SessionRemoveReport, WorldMapError> {
    let guid = session_guid.trim();
    validate_guid_token(guid)?;
    let guid_value = guid
        .parse::<u64>()
        .map_err(|_| WorldMapError::Invalid(format!("invalid session GUID {guid:?}")))?;
    if guid_value < u64::from(BASE_GUID_LOWEST) {
        return Err(WorldMapError::NotCustomSession(guid.to_owned()));
    }
    let asset_path = layout.asset_path();
    if !asset_path.is_file() {
        return Err(WorldMapError::MissingFile(asset_path));
    }
    let mut asset = read_document(&asset_path)?;
    require_modops(&asset, "assets.xml")?;

    let mut report = SessionRemoveReport {
        guid: guid.to_owned(),
        ..SessionRemoveReport::default()
    };
    let display_name = names.text_for_id(guid);
    let display_name = if display_name == guid {
        String::new()
    } else {
        display_name
    };
    let used = used_guids_for_session(&asset, guid)?;
    let keymap = session_keymap_guid(&asset, guid)?;
    if used.is_none() {
        report.warnings.push(format!(
            "UsedGUIDs missing or malformed for session {guid}; related template/icon ModOps may remain"
        ));
    }
    let candidates = session_clean_name_candidates(&asset, guid, used.as_deref(), &display_name)?;
    report.clean_names = candidates.iter().cloned().collect();

    let mut xpaths: Vec<String> = vec![
        format!("//ModOp[Item/Session='{guid}']"),
        format!("//ModOp[Asset/Values/Standard/GUID='{guid}']"),
        format!("//ModOp[Item/Identifier='{guid}']"),
    ];
    if let Some(keymap) = &keymap {
        validate_guid_token(keymap)?;
        xpaths.push(format!("//ModOp[Item/Text='{keymap}']"));
    }
    if let Some(parts) = &used {
        if parts.len() != 5 {
            report.warnings.push(format!(
                "UsedGUIDs has {} parts (expected 5); only the session asset is removed",
                parts.len()
            ));
        } else {
            for part in parts.iter().take(4) {
                validate_guid_token(part)?;
                xpaths.push(format!("//ModOp[Asset/Values/Standard/GUID='{part}']"));
            }
        }
    }
    for xpath_expression in &xpaths {
        report.removed_modops += xml_delete_nodes(&mut asset, xpath_expression)?;
    }

    // SessionSwitch list.
    match remaining_custom_sessions {
        Some(remaining) => {
            xml_delete_nodes(&mut asset, "//ModOp[@GUID=\"140011\"]")?;
            let mut fragments = String::new();
            for peer in remaining {
                let value = peer.guid.parse::<u64>().map_err(|_| {
                    WorldMapError::Invalid(format!("invalid peer GUID {:?}", peer.guid))
                })?;
                if value >= u64::from(BASE_GUID_LOWEST) {
                    fragments.push_str(&modop_session_switch(peer));
                }
            }
            if !fragments.is_empty() {
                report.session_switch_items = append_fragments(&mut asset, &fragments)?;
            }
        }
        None => {
            xml_delete_nodes(
                &mut asset,
                &format!("//ModOp[Item/LeavingSession='{guid}']"),
            )?;
        }
    }

    // Texts: remove the session and key-map labels, then synchronise all
    // languages.
    let (mut texts, _language) = find_texts_document(layout)?;
    if remove_text_entry(&mut texts, guid)? {
        report.removed_texts.push(guid.to_owned());
    }
    if let Some(keymap) = &keymap
        && remove_text_entry(&mut texts, keymap)?
    {
        report.removed_texts.push(keymap.clone());
    }
    save_asset_document(layout, &asset)?;
    write_all_text_languages(layout, &texts)?;

    // Files.
    for clean in &candidates {
        for extension in ["a7t", "a7te", "a7tinfo"] {
            let path = layout.session_map_path(clean, extension);
            if path.is_file() {
                fs::remove_file(&path).map_err(|source| io_error(&path, source))?;
                report.removed_files.push(path);
            }
        }
        let session_dir = layout.session_mod_dir().join(SESSIONS_MAPS_REL).join(clean);
        if session_dir.is_dir() {
            // Only remove the folder when empty (never recursive delete
            // unrelated files).
            let _ = fs::remove_dir(&session_dir);
        }
        let graphics_dir = layout.session_mod_dir().join(MODGRAPHICS_REL);
        for file_name in [
            format!("bg_worldcard_{clean}.png"),
            format!("{clean}.png"),
            format!("session_btn_{clean}.png"),
        ] {
            let path = graphics_dir.join(file_name);
            if path.is_file() {
                fs::remove_file(&path).map_err(|source| io_error(&path, source))?;
                report.removed_files.push(path);
            }
        }
    }
    Ok(report)
}
