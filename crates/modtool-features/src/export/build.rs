//! Checks a request and writes the finished mod (`CREATEMOD` 53064).

use super::*;

/// Non-writing preflight of [`build_mod`]: resolves the names, validates the
/// save XML and `modtool.tag` content type, and reports whether the target
/// folder exists and which other mods already use the export's GUIDs.
///
/// This replaces the dialog-only parts of `CREATEMOD` (duplicate-GUID list,
/// default name, overwrite prompt): the GUI shows the plan and asks
/// "Mod exists. Overwrite?" when [`ExportPlan::exists`] is true, then sets
/// [`OverwritePolicy::Replace`].
pub fn plan_export(request: &ExportRequest) -> Result<ExportPlan, ExportError> {
    let names = derive_export_names(
        &request.layout,
        request.editor,
        &request.object_name,
        request.mod_name.as_deref(),
        &request.region,
    )?;
    let tag_type = request
        .tag_type
        .clone()
        .unwrap_or_else(|| editor_tag_type(request.editor).to_owned());
    ModMetadata::new(tag_type.clone()).validate()?;
    let mod_dir = request.layout.new_mods_dir.join(&names.folder_name);
    let exists = match fs::symlink_metadata(&mod_dir) {
        Ok(_) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => return Err(io_error(&mod_dir, error)),
    };

    let save_bytes = request.save.load()?;
    let modops = ModOpsDocument::parse_bytes(&save_bytes)?;
    if modops.has_errors() {
        return Err(ExportError::InvalidSaveXml(summarize_issues(
            modops.issues(),
        )));
    }
    let document = modops.document();
    let mut collector: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for guid in &request.guid_collector {
        push_collector(&mut collector, &mut seen, guid);
    }
    for guid in asset_guids_in_document(document) {
        push_collector(&mut collector, &mut seen, &guid);
    }
    push_collector(&mut collector, &mut seen, &request.object_guid);
    push_collector(&mut collector, &mut seen, &request.description_guid);
    if let Some(chain) = &request.outputs.chain {
        push_collector(&mut collector, &mut seen, &chain.chain_guid);
    }
    let duplicate_guids = scan_duplicate_guids(
        &request.layout.new_mods_dir,
        &collector,
        Some(&names.folder_name),
    )?;

    let icon_destination = request.icon_source.as_ref().map(|_| {
        mod_dir
            .join(ICON_RELATIVE_DIR)
            .join(format!("icon_{}.png", names.icon_name))
    });
    let mirror_icon_destination = if request.mirror_icon_to_app && request.icon_source.is_some() {
        Some(
            request
                .layout
                .modgraphics_dir()
                .join("data")
                .join("modgraphics")
                .join("icons")
                .join(format!("icon_{}.png", names.icon_name)),
        )
    } else {
        None
    };
    let (model_cfg_destination, model_ifo_destination) = match &request.model {
        Some(model) => {
            let normalized = model.model_path.trim().replace('\\', "/");
            if normalized.is_empty() {
                (None, None)
            } else {
                let relative = safe_relative(&normalized, &normalized)?;
                let cfg = mod_dir.join(relative.as_path());
                let ifo = cfg.with_extension("ifo");
                (Some(cfg), Some(ifo))
            }
        }
        None => (None, None),
    };
    let language_dir = mod_dir.join(translation::MOD_GUI_DIR);
    let modinfo_enabled = request.modinfo.is_some() || request.editor == LegacyEditor::Public;
    let modinfo_path = if modinfo_enabled {
        let file_name = request
            .modinfo
            .as_ref()
            .and_then(|info| info.file_name.clone())
            .unwrap_or_else(|| MODINFO_FILE_NAME.to_owned());
        let file_name = if file_name.trim().is_empty() {
            MODINFO_FILE_NAME.to_owned()
        } else {
            file_name
        };
        let safe = safe_relative(&file_name, &file_name)?;
        if safe.components().len() != 1 {
            return Err(ExportError::UnsafePath {
                path: file_name,
                reason: "modinfo file name must be a single path component".to_owned(),
            });
        }
        Some(mod_dir.join(safe.as_path()))
    } else {
        None
    };
    let install_path = request
        .install
        .target
        .as_ref()
        .map(|target| target.join(&names.folder_name));
    for resource in &request.extra_resources {
        validate_extra_resource(resource)?;
    }
    let assets_xml_path = mod_dir.join(ASSETS_XML_RELATIVE_PATH);
    Ok(ExportPlan {
        editor: request.editor,
        icon_name: names.icon_name,
        default_mod_name: names.default_mod_name,
        mod_name: names.mod_name,
        folder_name: names.folder_name,
        mod_dir,
        exists,
        tag_type,
        assets_xml_path,
        icon_destination,
        mirror_icon_destination,
        model_cfg_destination,
        model_ifo_destination,
        language_dir,
        modinfo_path,
        install_path,
        duplicate_guids,
        collector_guids: collector,
    })
}

pub(super) const ICON_RELATIVE_DIR: &str = "data/modgraphics/icons";

/// Staging directory guard: an incomplete export never leaves a partial mod
/// folder in `new_mods`.
pub(super) struct StageGuard {
    path: PathBuf,
    armed: bool,
}

impl StageGuard {
    fn create(parent: &Path) -> Result<Self, ExportError> {
        fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
        for _ in 0..64 {
            let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(
                ".modtool-export-stage-{}-{counter}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Self { path, armed: true });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(io_error(&path, error)),
            }
        }
        Err(ExportError::InvalidInput(
            "could not create a staging directory in new_mods".to_owned(),
        ))
    }
}

impl Drop for StageGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

pub(super) struct SwapOutcome {
    replaced_existing: bool,
    leftover_paths: Vec<PathBuf>,
}

/// Move the finished staging folder into place.  An existing target folder is
/// moved aside first and deleted only after the new folder is in place; if the
/// swap fails, the old folder is restored.
pub(super) fn swap_into_place(
    stage: &mut StageGuard,
    target: &Path,
    overwrite: bool,
) -> Result<SwapOutcome, ExportError> {
    let existing = match fs::symlink_metadata(target) {
        Ok(metadata) => Some(metadata),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(io_error(target, error)),
    };
    match existing {
        Some(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(ExportError::InvalidInput(format!(
                    "refusing to replace a symbolic link: {}",
                    target.display()
                )));
            }
            if !metadata.is_dir() {
                return Err(ExportError::InvalidInput(format!(
                    "mod path exists and is not a directory: {}",
                    target.display()
                )));
            }
            if !overwrite {
                return Err(ExportError::ModExists(target.to_path_buf()));
            }
            let stale = temp_sibling(target, "old");
            fs::rename(target, &stale).map_err(|error| io_error(target, error))?;
            match fs::rename(&stage.path, target) {
                Ok(()) => {
                    stage.armed = false;
                    let mut leftover_paths = Vec::new();
                    if fs::remove_dir_all(&stale).is_err() {
                        leftover_paths.push(stale);
                    }
                    Ok(SwapOutcome {
                        replaced_existing: true,
                        leftover_paths,
                    })
                }
                Err(error) => {
                    let _ = fs::rename(&stale, target);
                    Err(io_error(target, error))
                }
            }
        }
        None => {
            fs::rename(&stage.path, target).map_err(|error| io_error(target, error))?;
            stage.armed = false;
            Ok(SwapOutcome {
                replaced_existing: false,
                leftover_paths: Vec::new(),
            })
        }
    }
}

/// `modtool.tag` content: `res/modtool.tag` (normally `[ModTool]\n`) plus the
/// content-type line.  When the resource is missing, `[ModTool]` is written as
/// the first line so the tag is still valid (fixed: the original's failed
/// `FileCopy` left only the type on line 1).  Line endings match the resource
/// when it uses CRLF.
pub(super) fn build_tag_contents(
    layout: &ExportLayout,
    tag_type: &str,
) -> Result<Vec<u8>, ExportError> {
    ModMetadata::new(tag_type).validate()?;
    let resource = layout.res_dir().join(MODTOOL_TAG_FILE);
    let mut bytes = match fs::read(&resource) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => b"[ModTool]\n".to_vec(),
        Err(error) => return Err(io_error(&resource, error)),
    };
    let newline = if bytes.windows(2).any(|window| window == b"\r\n") {
        b"\r\n".as_slice()
    } else {
        b"\n".as_slice()
    };
    if !bytes.is_empty() && !bytes.ends_with(b"\n") && !bytes.ends_with(b"\r") {
        bytes.extend_from_slice(newline);
    }
    bytes.extend_from_slice(tag_type.as_bytes());
    bytes.extend_from_slice(newline);
    Ok(bytes)
}

pub(super) fn list_mod_files(root: &Path) -> Result<Vec<String>, ExportError> {
    let mut stack = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir).map_err(|error| io_error(&dir, error))?;
        let mut entries: Vec<_> = entries
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| io_error(&dir, error))?;
        entries.sort_by_cached_key(|entry| {
            modtool_core::files::windows_order_key(&entry.file_name().to_string_lossy())
        });
        for entry in entries {
            let file_type = entry
                .file_type()
                .map_err(|error| io_error(&entry.path(), error))?;
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file()
                && let Ok(relative) = entry.path().strip_prefix(root)
            {
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    // The relative paths ("data/x/y.xml") are a set of files, not a folder
    // listing: `ExportResult.files` is counted by the GUI/CLI and searched
    // with `contains` by tests, and `copy_extra_resource` compares before/after
    // sets. The raw byte order stays as it was before the Windows folder sort.
    files.sort();
    Ok(files)
}

/// `CREATEMOD($PARENT, $SAVENAME, $MODEL)` (53064–53283) plus the post-save
/// pipeline of the six editors, with the GUI dialogs hoisted into
/// [`ExportRequest`]:
///
/// 1. Preflight ([`plan_export`]) and overwrite check (`OverwritePolicy`).
/// 2. Render the outputs and the `ModTool` block ([`render_export_outputs`]).
/// 3. Add the item effect lists and join alike operations; validate the final
///    `assets.xml` with `modtool-mods` and the Anno 1800 guard.
/// 4. Stage the mod folder: `assets.xml`, icon (and preview mirror), model
///    (`FIXMODEL`), `modtool.tag`, eleven `texts_*.xml`, `modinfo.Json`
///    (`MAKEJSON`, Public or explicitly requested) and any
///    [`ExtraResource`] files/directories, then swap the staged folder into
///    `new_mods/<sorter><mod_name>` atomically.
/// 5. Mirror the icon into the app preview cache and optionally install the
///    folder with `ModStore` (`AUTOINSTALL`/`MODBACKUP`).
///
/// Nothing is written when the preflight or render fails; an existing mod
/// folder is kept until the new one is fully staged.  Install failures do not
/// discard the successfully written mod folder: they are reported in
/// [`ExportResult::install_error`] and `warnings`.
pub fn build_mod(request: &ExportRequest) -> Result<ExportResult, ExportError> {
    let mut plan = plan_export(request)?;
    if plan.exists && request.overwrite != OverwritePolicy::Replace {
        return Err(ExportError::ModExists(plan.mod_dir.clone()));
    }
    let mut rendered = render_export_outputs(request)?;
    let mut effect_lists = Vec::new();
    plan.duplicate_guids = rendered.duplicate_guids.clone();
    plan.collector_guids = rendered.collector.clone();
    let mut warnings = rendered.warnings.clone();

    // 1. assets.xml: item effect lists, joining and final validation before
    //    anything is staged or written.
    if request.editor == LegacyEditor::Item {
        effect_lists = add_effect_lists(&request.layout, &mut rendered.assets_xml)?;
    }
    let final_assets_xml = super::joined::join_alike(&rendered.assets_xml);
    let validated = validate_assets_xml(&final_assets_xml)?;
    if let Some(found) = super::anno1800::not_for_anno_1800(&final_assets_xml) {
        return Err(ExportError::InvalidSaveXml(found));
    }
    rendered.assets_xml = final_assets_xml;

    // MAKEJSON runs for Public or on request; validate the requested Version
    // before anything is staged or written.
    let modinfo_request = request
        .modinfo
        .clone()
        .or_else(|| (request.editor == LegacyEditor::Public).then(ModInfoRequest::default));
    let info_version = modinfo_request.as_ref().map(|info_request| {
        info_request
            .version
            .clone()
            .unwrap_or_else(|| MODINFO_VERSION.to_owned())
    });
    if let Some(version) = &info_version
        && !valid_modinfo_version(version)
    {
        return Err(ExportError::InvalidInput(format!(
            "modinfo Version must have three numbers MAJOR.Minor.patch (two numbers are accepted as well, as many real mods have them) (got {version:?})"
        )));
    }

    let mut stage = StageGuard::create(&request.layout.new_mods_dir)?;
    write_atomic(
        &stage.path.join(ASSETS_XML_RELATIVE_PATH),
        rendered.assets_xml.as_bytes(),
    )?;

    // 2. icon (read before the swap, so an icon inside the replaced folder is safe)
    let mut icon_report: Option<IconReport> = None;
    let mut icon_bytes: Option<Vec<u8>> = None;
    if let (Some(source), Some(final_destination)) = (&request.icon_source, &plan.icon_destination)
    {
        let relative = final_destination
            .strip_prefix(&plan.mod_dir)
            .map_err(|_| {
                ExportError::InvalidInput(format!(
                    "icon destination {} is outside the mod folder",
                    final_destination.display()
                ))
            })?
            .to_path_buf();
        let mut report = IconReport {
            source: Some(source.clone()),
            destination: Some(final_destination.clone()),
            mirror_destination: plan.mirror_icon_destination.clone(),
            copied: false,
            mirrored: false,
            bytes: 0,
        };
        // A picture of the game that is not unpacked is written now.
        crate::icons::on_demand::fetch(source);
        match fs::read(source) {
            Ok(bytes) => {
                // ICONCOPY (74713-74723): a `.dds` picture becomes a PNG.
                let bytes = if bytes.starts_with(b"DDS ") {
                    modtool_formats::dds::decode_dds_png(&bytes, 0).map_err(|error| {
                        ExportError::InvalidInput(format!("{}: {error}", source.display()))
                    })?
                } else {
                    bytes
                };
                write_atomic(&stage.path.join(&relative), &bytes)?;
                report.bytes = bytes.len() as u64;
                report.copied = true;
                icon_bytes = Some(bytes);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                warnings.push(format!(
                    "icon source is missing: {}; icon not copied",
                    source.display()
                ));
            }
            Err(error) => return Err(io_error(source, error)),
        }
        icon_report = Some(report);
    }

    // 3. model (FIXMODEL)
    let mut model_report = match &request.model {
        Some(model) => {
            let report = fix_model(&request.layout, &stage.path, model, request.editor)?;
            warnings.extend(report.warnings.iter().cloned());
            Some(report)
        }
        None => None,
    };

    // 4. modtool.tag
    let tag_bytes = build_tag_contents(&request.layout, &plan.tag_type)?;
    write_atomic(&stage.path.join(MODTOOL_TAG_FILE), &tag_bytes)?;
    let tag_contents = String::from_utf8_lossy(&tag_bytes).into_owned();

    // 5. SAVELANGUAGES
    let chain_guid_final = rendered
        .chain
        .as_ref()
        .map(|chain| chain.chain_guid.as_str());
    let languages_request = resolve_languages(request, chain_guid_final);
    let mut dictionary = languages_request.dictionary.clone();
    let skin_entries = if languages_request.skin_guids.is_empty() {
        Vec::new()
    } else {
        vehicle_skin_language_entries(&request.layout, &languages_request.skin_guids, &dictionary)?
    };
    let mut extra_entries: Vec<(&str, &str)> = languages_request
        .extra_entries
        .iter()
        .map(|(guid, text)| (guid.as_str(), text.as_str()))
        .collect();
    extra_entries.extend(
        skin_entries
            .iter()
            .map(|(guid, text)| (guid.as_str(), text.as_str())),
    );
    // ADDGUITEXT (57244)
    for (guid, name) in &mut effect_lists {
        if let Some(text) = dictionary.get(guid) {
            text.clone_into(name);
        }
    }
    extra_entries.extend(
        effect_lists
            .iter()
            .map(|(guid, name)| (guid.as_str(), name.as_str())),
    );
    let language_input = SaveLanguageInput {
        desc: &languages_request.desc,
        object_name: &languages_request.object_name,
        chain_guid: &languages_request.chain_guid,
        output_guid: &languages_request.output_guid,
        guid: &languages_request.guid,
        desc_guid: &languages_request.desc_guid,
        extra_entries: &extra_entries,
    };
    let mut languages_report = dictionary
        .save_languages_in_dir(&stage.path.join(translation::MOD_GUI_DIR), &language_input)?;

    // 6. MAKEJSON (SAVEPUBLIC always calls it; other editors only on request)
    let mut modinfo_report = if let Some(info_request) = modinfo_request {
        let mut info_dictionary = info_request
            .dictionary
            .clone()
            .unwrap_or_else(|| dictionary.clone());
        if info_request.dictionary.is_some() {
            info_dictionary.obj_to_lang_dict(
                &languages_request.desc,
                &languages_request.object_name,
                chain_guid_final.unwrap_or(""),
                &languages_request.guid,
                &languages_request.desc_guid,
            );
        }
        for (guid, text) in &info_request.extra_texts {
            info_dictionary.add_text(guid, text);
        }
        let mod_name = info_request
            .mod_name
            .clone()
            .unwrap_or_else(|| plan.mod_name.clone());
        let author = info_request
            .author
            .clone()
            .unwrap_or_else(|| request.layout.author.clone());
        let version = info_version.unwrap_or_else(|| MODINFO_VERSION.to_owned());
        let file_name = info_request
            .file_name
            .clone()
            .unwrap_or_else(|| MODINFO_FILE_NAME.to_owned());
        let mut info = build_modinfo_from_document(
            validated.document(),
            &mod_name,
            &author,
            &info_dictionary,
            &version,
            info_request.mod_id.as_deref(),
        )?;
        let inferred = if info_request.detect_dependencies {
            super::dependencies::infer_mod_dependencies(
                &rendered.assets_xml,
                &request.layout.new_mods_dir,
                request.install.target.as_deref(),
                &plan.folder_name,
                &info.mod_id,
            )
        } else {
            super::dependencies::InferredDependencies::default()
        };
        let (load_after, required) = super::dependencies::merge_dependencies(
            &info_request.load_after_ids,
            &info_request.mod_dependencies,
            &inferred,
        );
        info.load_after_ids = load_after;
        if !required.is_empty() {
            info.mod_dependencies = Some(serde_json::json!(required));
        }
        Some(write_modinfo_file(&stage.path, &info, &file_name)?)
    } else {
        None
    };

    // 7. Extra resources (SAVESKINS and other editor-specific files) are
    //    copied last so they participate in the atomic swap and install.
    let mut extra_resource_files: Vec<String> = Vec::new();
    for resource in &request.extra_resources {
        extra_resource_files.extend(copy_extra_resource(&stage.path, resource, &mut warnings)?);
    }
    extra_resource_files.sort();
    extra_resource_files.dedup();

    // 8. Record files, then swap the staged folder into place.
    let files = list_mod_files(&stage.path)?;
    let stage_path = stage.path.clone();
    let swap = swap_into_place(
        &mut stage,
        &plan.mod_dir,
        request.overwrite == OverwritePolicy::Replace,
    )?;

    // 9. Remap report paths from the staging folder to the final folder.
    if let Some(report) = model_report.as_mut() {
        report.cfg_destination = report
            .cfg_destination
            .as_deref()
            .map(|path| remap_path(path, &stage_path, &plan.mod_dir));
        report.ifo_destination = report
            .ifo_destination
            .as_deref()
            .map(|path| remap_path(path, &stage_path, &plan.mod_dir));
    }
    for file in &mut languages_report.files {
        *file = remap_path(file, &stage_path, &plan.mod_dir);
    }
    if let Some(report) = modinfo_report.as_mut() {
        report.path = remap_path(&report.path, &stage_path, &plan.mod_dir);
    }
    if let Some(report) = icon_report.as_mut()
        && let Some(destination) = &report.destination
    {
        report.destination = Some(remap_path(destination, &stage_path, &plan.mod_dir));
    }

    // 10. Mirror the icon into the app preview cache (original: before the
    //    model fix; after a successful swap is safer and has the same result).
    if let (Some(report), Some(bytes), Some(mirror)) = (
        icon_report.as_mut(),
        icon_bytes.as_deref(),
        plan.mirror_icon_destination.as_deref(),
    ) {
        match write_atomic(mirror, bytes) {
            Ok(()) => report.mirrored = true,
            Err(error) => warnings.push(format!(
                "could not mirror icon to {}: {error}",
                mirror.display()
            )),
        }
    }

    // 11. AUTOINSTALL.
    let mut install = None;
    let mut install_error = None;
    if let Some(target) = &request.install.target {
        let store = ModStore::new(target);
        let collision = if request.install.backup_existing {
            CollisionPolicy::Backup
        } else {
            CollisionPolicy::Replace
        };
        let mut install_request = InstallRequest::new(&plan.mod_dir)
            .with_name(&plan.folder_name)
            .with_collision(collision);
        if request.install.dry_run {
            install_request = install_request.dry_run();
        }
        match store.install(&install_request) {
            Ok(outcome) => install = Some(outcome),
            Err(error) => {
                let message = format!("MOD NOT installed: {error}");
                warnings.push(message.clone());
                install_error = Some(message);
            }
        }
    }

    let duplicate_guids = rendered.duplicate_guids.clone();
    let mod_name = plan.mod_name.clone();
    let folder_name = plan.folder_name.clone();
    let mod_dir = plan.mod_dir.clone();
    Ok(ExportResult {
        plan,
        mod_name,
        folder_name,
        mod_dir,
        rendered,
        files,
        extra_resources: extra_resource_files,
        tag_contents,
        icon: icon_report,
        model: model_report,
        languages: languages_report,
        modinfo: modinfo_report,
        install,
        install_error,
        replaced_existing: swap.replaced_existing,
        leftover_paths: swap.leftover_paths,
        warnings,
        duplicate_guids,
        created: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_mod_files_keeps_byte_order_of_relative_paths() {
        let dir = tempfile::tempdir().unwrap();
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        for name in names {
            fs::write(dir.path().join(name), b"x").unwrap();
        }
        let expected = vec![
            "-m".to_owned(),
            "1".to_owned(),
            "B1".to_owned(),
            "_u".to_owned(),
            "a".to_owned(),
            "b10".to_owned(),
            "b9".to_owned(),
            "k".to_owned(),
        ];
        assert_eq!(list_mod_files(dir.path()).unwrap(), expected);
    }
}
