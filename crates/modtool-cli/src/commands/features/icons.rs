//! Icon list and icon library.

use super::*;

pub(super) fn icons_scan(
    app_dir: &Option<PathBuf>,
    editor_files: &Option<PathBuf>,
    modgraphics: &Option<PathBuf>,
    folders: &[String],
    unsupported: &Option<PathBuf>,
    out: &Option<PathBuf>,
    overwrite: bool,
    json: bool,
) -> Result<()> {
    let layout = resolve_icon_layout(
        app_dir.as_deref(),
        editor_files.as_deref(),
        modgraphics.as_deref(),
    )?;
    if !layout.editor_files.is_dir() {
        bail!(
            "EditorFiles folder not found: {}",
            layout.editor_files.display()
        );
    }
    if folders.is_empty() {
        bail!("at least one --folder <NAME> is required (e.g. --folder _tFactories)");
    }
    let compatibility = match unsupported {
        Some(path) => CompatibilityList::load(path)
            .with_context(|| format!("cannot load unsupported GUID list {}", path.display()))?,
        None => CompatibilityList::new(),
    };
    let mut library = IconLibrary::new();
    let mut folder_reports = Vec::new();
    for folder in folders {
        let report = scan_object_io(&mut library, &layout, folder, &compatibility)
            .with_context(|| format!("cannot scan folder {folder:?}"))?;
        folder_reports.push(icon_scan_report_json(&report));
    }
    let value = json!({
        "editor_files": layout.editor_files.display().to_string(),
        "modgraphics": layout.modgraphics.display().to_string(),
        "unsupported_guids": compatibility.len(),
        "folders": folder_reports,
        "library": icon_library_json(&library),
    });
    if let Some(out) = out {
        ensure_outside_inputs(out, &[], app_dir.as_deref())?;
        let mut bytes = serde_json::to_vec_pretty(&value)?;
        bytes.push(b'\n');
        write_output(out, &bytes, overwrite)
            .with_context(|| format!("cannot write {}", out.display()))?;
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        for folder in &folder_reports {
            println!(
                "icons-scan {}: {} entries, {} scanned, {} rejected, {} open failure(s), {} without template, {} without GUID",
                folder["folder"].as_str().unwrap_or("?"),
                folder["entries"].as_u64().unwrap_or(0),
                folder["scanned"].as_u64().unwrap_or(0),
                folder["rejected_entries"].as_u64().unwrap_or(0),
                folder["xml_open_failures"].as_u64().unwrap_or(0),
                folder["skipped_without_template"].as_u64().unwrap_or(0),
                folder["skipped_without_guid"].as_u64().unwrap_or(0),
            );
            println!(
                "  dictionaries: icons +{}, regions +{}, inputs +{}, outputs +{}, free-area types +{}",
                folder["production_chain_icons"].as_u64().unwrap_or(0),
                folder["regions_updated"].as_u64().unwrap_or(0),
                folder["inputs_updated"].as_u64().unwrap_or(0),
                folder["outputs_updated"].as_u64().unwrap_or(0),
                folder["free_area_types_added"].as_u64().unwrap_or(0),
            );
        }
        println!(
            "library: {} icon(s), {} region(s), {} input(s), {} output(s), {} free-area type(s)",
            library.icons_len(),
            library.regions().count(),
            library.inputs_iter().count(),
            library.outputs_iter().count(),
            library.free_area_types().len()
        );
        if let Some(out) = out {
            println!("wrote {}", out.display());
        }
    }
    Ok(())
}

pub(super) fn icons_library(
    app_dir: &Option<PathBuf>,
    icons: &[String],
    t_all: &Option<PathBuf>,
    scan_folders: &[String],
    unsupported: &Option<PathBuf>,
    texts: &Path,
    gui_trans: &Option<PathBuf>,
    out: &Path,
    overwrite: bool,
    dry_run: bool,
    json: bool,
) -> Result<()> {
    if !scan_folders.is_empty() && app_dir.is_none() {
        bail!("--scan-folder requires --app-dir");
    }
    if app_dir.is_none() && icons.is_empty() {
        bail!("provide --app-dir (Temp/*.cache + modgraphics) or at least one --icon GUID=PATH");
    }
    let t_all_dir = match (t_all, app_dir) {
        (Some(path), _) => path.clone(),
        (None, Some(app)) => app.join("EditorFiles").join("_tAll"),
        (None, None) => {
            bail!("--t-all <EditorFiles/_tAll> or --app-dir is required for MODGETTEMPLATE lookups")
        }
    };
    if !t_all_dir.is_dir() {
        bail!(
            "EditorFiles/_tAll folder not found: {}",
            t_all_dir.display()
        );
    }
    if !texts.is_file() {
        bail!("texts file not found: {}", texts.display());
    }
    if let Some(path) = gui_trans
        && !path.is_file()
    {
        bail!("GUI translations file not found: {}", path.display());
    }
    let compatibility = match unsupported {
        Some(path) => CompatibilityList::load(path)
            .with_context(|| format!("cannot load unsupported GUID list {}", path.display()))?,
        None => CompatibilityList::new(),
    };
    let dictionary = GameTextDictionary::from_game_texts_xml(texts)
        .with_context(|| format!("cannot load game texts {}", texts.display()))?;
    let translations = match gui_trans {
        Some(path) => Some(
            GuiTranslations::load(path)
                .with_context(|| format!("cannot load GUI translations {}", path.display()))?,
        ),
        None => None,
    };
    let mut library = match app_dir {
        Some(app) => IconLibrary::load_modtool_caches(app, &compatibility),
        None => IconLibrary::new(),
    };
    if let Some(app) = app_dir
        && !scan_folders.is_empty()
    {
        let layout = IconScanLayout::from_app_dir(app);
        for folder in scan_folders {
            scan_object_io(&mut library, &layout, folder, &compatibility)
                .with_context(|| format!("cannot scan folder {folder:?}"))?;
        }
    }
    for raw in icons {
        let Some((guid, path)) = raw.split_once('=') else {
            bail!("invalid --icon {raw:?}; expected GUID=PATH");
        };
        let guid = guid.trim();
        let path = path.trim();
        if guid.is_empty() || path.is_empty() {
            bail!("invalid --icon {raw:?}; expected GUID=PATH");
        }
        if !library.add_icon(guid, Path::new(path)) {
            bail!("cannot add icon {guid}: source file not found: {path}");
        }
    }
    let lookups = AssetLookups {
        texts: &dictionary,
        translations: translations.as_ref(),
        t_all_dir: &t_all_dir,
    };

    if dry_run {
        let mut planned = Vec::new();
        let mut skipped_no_text = Vec::new();
        let mut skipped_no_template = Vec::new();
        let mut skipped_unclassified = Vec::new();
        let mut skipped_missing_source = Vec::new();
        for (key, source) in library.icons() {
            let name = lookups.text_for_id(key);
            if name == key {
                skipped_no_text.push(key.to_owned());
                continue;
            }
            let Some(template) = lookups
                .template_for_id(key)
                .filter(|template| !template.is_empty())
            else {
                skipped_no_template.push(key.to_owned());
                continue;
            };
            let Some(category) = icon_category(&template) else {
                skipped_unclassified.push(json!({"guid": key, "template": template}));
                continue;
            };
            if !source.is_file() {
                skipped_missing_source
                    .push(json!({"guid": key, "path": source.display().to_string()}));
                continue;
            }
            let folder = sanitize_component(&lookups.translate(category.translation_key()));
            let file_name = format!(
                "{} [{}].png",
                sanitize_component(key),
                sanitize_component(&name)
            );
            planned.push(json!({
                "guid": key,
                "name": name,
                "template": template,
                "category": category.translation_key(),
                "folder": folder,
                "source": source.display().to_string(),
                "destination": out.join(&folder).join(&file_name).display().to_string(),
            }));
        }
        let value = json!({
            "dry_run": true,
            "written": false,
            "out": out.display().to_string(),
            "icons_in_library": library.icons_len(),
            "planned": planned,
            "skipped_no_text": skipped_no_text,
            "skipped_no_template": skipped_no_template,
            "skipped_unclassified": skipped_unclassified,
            "skipped_missing_source": skipped_missing_source,
        });
        if json {
            println!("{}", serde_json::to_string_pretty(&value)?);
        } else {
            println!(
                "icons-library dry run: nothing written ({} icon(s) in library, {} planned)",
                library.icons_len(),
                value["planned"].as_array().map(Vec::len).unwrap_or(0)
            );
            for row in value["planned"].as_array().into_iter().flatten() {
                println!(
                    "  {} -> {}/{} ({})",
                    row["guid"].as_str().unwrap_or("?"),
                    row["folder"].as_str().unwrap_or("?"),
                    row["destination"].as_str().unwrap_or("?"),
                    row["template"].as_str().unwrap_or("?")
                );
            }
            println!("  output: {}", out.display());
        }
        return Ok(());
    }

    ensure_target_folder(out)?;
    let mut inputs: Vec<&Path> = vec![texts];
    if let Some(path) = gui_trans {
        inputs.push(path);
    }
    ensure_outside_inputs(out, &inputs, app_dir.as_deref())?;
    check_output_dir(out, overwrite, "icon library output")?;
    let report = generate_icon_library(&library, out, &lookups)
        .with_context(|| format!("cannot generate icon library in {}", out.display()))?;
    let value = json!({
        "dry_run": false,
        "out": out.display().to_string(),
        "icons_in_library": library.icons_len(),
        "copied": report.copied.iter().map(|icon| json!({
            "guid": icon.guid,
            "template": icon.template,
            "category": icon.category.translation_key(),
            "source": icon.source.display().to_string(),
            "destination": icon.destination.display().to_string(),
            "converted_dds": icon.converted_dds,
            "bytes": icon.bytes,
        })).collect::<Vec<_>>(),
        "copied_count": report.copied.len(),
        "skipped_no_text": report.skipped_no_text,
        "skipped_no_template": report.skipped_no_template,
        "skipped_unclassified": report
            .skipped_unclassified
            .iter()
            .map(|(guid, template)| json!({"guid": guid, "template": template}))
            .collect::<Vec<_>>(),
        "skipped_missing_source": report
            .skipped_missing_source
            .iter()
            .map(|(guid, path)| json!({"guid": guid, "path": path.display().to_string()}))
            .collect::<Vec<_>>(),
        "failed": report
            .failed
            .iter()
            .map(|(guid, message)| json!({"guid": guid, "message": message}))
            .collect::<Vec<_>>(),
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "icons-library: {} icon(s) written to {} ({} in library, {} without text, {} without template, {} unclassified, {} missing source, {} failed)",
            report.copied.len(),
            out.display(),
            library.icons_len(),
            report.skipped_no_text.len(),
            report.skipped_no_template.len(),
            report.skipped_unclassified.len(),
            report.skipped_missing_source.len(),
            report.failed.len()
        );
        for icon in &report.copied {
            println!(
                "  {} -> {} ({}{})",
                icon.guid,
                icon.destination.display(),
                icon.template,
                if icon.converted_dds {
                    ", DDS decoded"
                } else {
                    ""
                }
            );
        }
        for (guid, message) in &report.failed {
            println!("  failed {guid}: {message}");
        }
    }
    Ok(())
}
