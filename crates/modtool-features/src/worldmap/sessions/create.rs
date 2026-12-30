//! Creating a session (`CREATESESSION`).

use super::*;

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

pub(in crate::worldmap) fn ensure_source_file(path: &Path) -> Result<(), WorldMapError> {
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

pub(in crate::worldmap) fn used_guids_for_session(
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

pub(in crate::worldmap) fn session_keymap_guid(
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
