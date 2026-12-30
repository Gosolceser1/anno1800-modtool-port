//! Removing a session (`REMOVESESSION`).

use super::*;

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
pub(in crate::worldmap) fn session_clean_name_candidates(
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
