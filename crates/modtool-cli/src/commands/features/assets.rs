//! Objects of the game: splitting, templates, origin, costs, sessions.

use super::*;

pub(super) fn split(args: &SplitAssetsArgs) -> Result<()> {
    let SplitAssetsArgs {
        assets,
        templates,
        properties,
        texts,
        out,
        app_dir,
        template_list,
        builtin_templates,
        no_subfolders,
        no_fixes,
        no_comments,
        overwrite,
        dry_run,
        json,
    } = args;
    if *builtin_templates && template_list.is_some() {
        bail!("--builtin-templates and --template-list are mutually exclusive");
    }
    let (template_selection, app_root) = if let Some(list) = template_list {
        (
            SplitTemplateList::File(list.clone()),
            app_dir
                .clone()
                .unwrap_or_else(|| default_app_dir_for(assets)),
        )
    } else if *builtin_templates {
        (
            SplitTemplateList::Builtin,
            app_dir
                .clone()
                .unwrap_or_else(|| default_app_dir_for(assets)),
        )
    } else if let Some(dir) = app_dir {
        (SplitTemplateList::Default, dir.clone())
    } else {
        bail!(
            "one of --app-dir (bin/assetsplit.txt / bin/used_templates.txt), \
             --template-list <file> or --builtin-templates is required"
        );
    };
    if let SplitTemplateList::File(path) = &template_selection
        && !path.is_file()
    {
        bail!("template list file not found: {}", path.display());
    }
    for (label, path) in [
        ("assets", assets.as_path()),
        ("templates", templates.as_path()),
        ("properties", properties.as_path()),
    ] {
        if !path.is_file() {
            bail!("{label} file not found: {}", path.display());
        }
    }
    if let Some(texts) = texts
        && !texts.is_file()
    {
        bail!("texts file not found: {}", texts.display());
    }
    ensure_target_folder(out)?;
    let write_root = out.join("Assets");
    let mut inputs: Vec<&Path> = vec![assets, templates, properties];
    if let Some(texts) = texts {
        inputs.push(texts);
    }
    ensure_outside_inputs(&write_root, &inputs, app_dir.as_deref())?;
    check_output_dir(&write_root, *overwrite, "split output")?;

    if *dry_run {
        let planned = json!({
            "dry_run": true,
            "written": false,
            "assets": assets.display().to_string(),
            "templates": templates.display().to_string(),
            "properties": properties.display().to_string(),
            "texts": texts.as_ref().map(|path| path.display().to_string()),
            "assets_dir": write_root.display().to_string(),
            "app_dir": app_root.display().to_string(),
            "template_list": template_source_json(&template_selection, &app_root),
            "subfolders": !*no_subfolders,
            "fixes": !*no_fixes,
            "comments": !*no_comments,
            "replace_output": *overwrite,
        });
        if *json {
            println!("{}", serde_json::to_string_pretty(&planned)?);
        } else {
            println!("split-assets dry run: nothing written");
            println!("  assets: {}", assets.display());
            println!("  templates: {}", templates.display());
            println!("  properties: {}", properties.display());
            if let Some(texts) = texts {
                println!("  texts: {}", texts.display());
            }
            println!(
                "  template list: {}",
                template_source_text(&template_selection, &app_root)
            );
            println!(
                "  output: {} ({})",
                write_root.display(),
                if *overwrite {
                    "replace existing non-empty folder"
                } else {
                    "abort if non-empty"
                }
            );
            println!(
                "  options: subfolders={} fixes={} comments={}",
                !*no_subfolders, !*no_fixes, !*no_comments
            );
        }
        return Ok(());
    }

    let source = LocalSource {
        assets: assets.clone(),
        templates: templates.clone(),
        properties: properties.clone(),
        texts: texts.clone(),
    };
    let mut options = SplitAssetsOptions::new(app_root.clone(), out.clone(), source);
    options.subfolders = !*no_subfolders;
    options.fixes = !*no_fixes;
    options.comments = !*no_comments;
    options.template_list = template_selection;
    options.replace_output = *overwrite;
    // `--overwrite` on the command line is the user's word for whatever is there.
    options.replace_foreign = *overwrite;
    let report =
        split_assets(&options).with_context(|| format!("cannot split {}", assets.display()))?;
    if *json {
        let mut value = serde_json::to_value(&report)?;
        if let Some(object) = value.as_object_mut() {
            object.insert("dry_run".to_owned(), json!(false));
            object.insert("app_dir".to_owned(), json!(app_root.display().to_string()));
            object.insert(
                "template_list".to_owned(),
                template_source_json(&options.template_list, &app_root),
            );
        }
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "split-assets: {} assets scanned, {} matched, {} extracted ({} base chain), {} fixed",
            report.summary.assets_scanned,
            report.summary.assets_matched,
            report.summary.extracted_top_level,
            report.summary.extracted_base_asset,
            report.summary.fixed_dependencies
        );
        println!(
            "  template list: {} ({} entries{})",
            report
                .template_list_file
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "bundled/built-in".to_owned()),
            report.template_count,
            if report.base_asset_folder_removed {
                ", BaseAssetGUID removed"
            } else {
                ""
            }
        );
        println!("  output: {}", report.assets_dir.display());
        for warning in &report.warnings {
            println!("  warning: {warning}");
        }
        for warning in &report.summary.warnings {
            println!("  warning: {warning}");
        }
    }
    Ok(())
}

pub(super) fn templates(
    templates: &Path,
    out: &Path,
    texts: &Option<PathBuf>,
    overwrite: bool,
    dry_run: bool,
    json: bool,
) -> Result<()> {
    if !templates.is_file() {
        bail!("templates file not found: {}", templates.display());
    }
    if let Some(texts) = texts
        && !texts.is_file()
    {
        bail!("texts file not found: {}", texts.display());
    }
    ensure_target_folder(out)?;
    let write_root = out.join("Templates");
    let mut inputs: Vec<&Path> = vec![templates];
    if let Some(texts) = texts {
        inputs.push(texts);
    }
    ensure_outside_inputs(&write_root, &inputs, None)?;
    check_output_dir(&write_root, overwrite, "templates output")?;
    if dry_run {
        let planned = json!({
            "dry_run": true,
            "written": false,
            "templates": templates.display().to_string(),
            "templates_dir": write_root.display().to_string(),
            "texts": texts.as_ref().map(|path| path.display().to_string()),
        });
        if json {
            println!("{}", serde_json::to_string_pretty(&planned)?);
        } else {
            println!("export-templates dry run: nothing written");
            println!("  templates: {}", templates.display());
            println!("  output: {}", write_root.display());
            if let Some(texts) = texts {
                println!("  comments dictionary: {}", texts.display());
            }
        }
        return Ok(());
    }
    let dictionary = match texts {
        Some(path) => Some(
            GameTextDictionary::from_game_texts_xml(path)
                .with_context(|| format!("cannot load game texts dictionary {}", path.display()))?,
        ),
        None => None,
    };
    let options = ExportTemplatesOptions {
        templates_xml: templates.to_path_buf(),
        target_dir: out.to_path_buf(),
        dictionary: dictionary.as_ref(),
    };
    let report = export_templates(&options)
        .with_context(|| format!("cannot export templates from {}", templates.display()))?;
    if json {
        let mut value = serde_json::to_value(&report)?;
        if let Some(object) = value.as_object_mut() {
            object.insert("dry_run".to_owned(), json!(false));
            object.insert(
                "templates".to_owned(),
                json!(templates.display().to_string()),
            );
        }
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "export-templates: {} template file(s) written, {} comment(s) inserted",
            report.templates_written, report.comments_inserted
        );
        println!("  output: {}", report.templates_dir.display());
        for warning in &report.warnings {
            println!("  warning: {warning}");
        }
    }
    Ok(())
}

pub(super) fn assets_origin(guid: &str, mod_file: bool, json: bool) -> Result<()> {
    let trimmed = guid.trim();
    if trimmed.is_empty() {
        bail!("--guid must not be empty");
    }
    let origin = asset_origin(trimmed, mod_file);
    let value = json!({
        "guid": trimmed,
        "is_mod_file": mod_file,
        "origin": match origin {
            AssetOrigin::Original => "original",
            AssetOrigin::Edited => "edited",
            AssetOrigin::Created => "created",
        },
        "asset_type": origin.asset_type(),
        "legend_label": origin.legend_label(),
        "guid_range_low": modtool_features::history::GUID_RANGE_LOW,
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "assets-origin: {} -> {} (asset_type {}, mod_file {})",
            trimmed,
            origin.legend_label(),
            origin.asset_type(),
            mod_file
        );
    }
    Ok(())
}

pub(super) fn costs(
    file: &Option<PathBuf>,
    resolve: &Option<String>,
    templates_dir: &Option<PathBuf>,
    preview: bool,
    json: bool,
) -> Result<()> {
    if file.is_none() && resolve.is_none() {
        bail!("a cost FILE or --resolve <GUID|path> is required");
    }
    if let Some(dir) = templates_dir
        && !dir.is_dir()
    {
        bail!("templates folder not found: {}", dir.display());
    }
    let resolved = match resolve {
        Some(raw) => {
            let Some(dir) = templates_dir else {
                bail!("--resolve requires --templates-dir <dir>");
            };
            let path = resolve_default_template(raw, dir)
                .map_err(|error| anyhow!("cannot resolve cost template {raw:?}: {error}"))?;
            Some((raw.clone(), path))
        }
        None => None,
    };
    let target = match (file, &resolved) {
        (Some(file), _) => file.clone(),
        (None, Some((_, path))) => path.clone(),
        (None, None) => unreachable!("checked above"),
    };
    if !target.is_file() {
        bail!("cost file not found: {}", target.display());
    }
    let bytes = fs::read(&target).with_context(|| format!("cannot read {}", target.display()))?;
    let doc = Document::parse_bytes(&bytes)
        .map_err(|error| anyhow!("cannot parse XML {}: {error}", target.display()))?;
    let farm = FarmFactoryCosts::from_document(&doc, COST_SLOTS, MAINTENANCE_SLOTS);
    let mut editor = CostEditor::default();
    editor
        .load(&target)
        .map_err(|error| anyhow!("cannot load cost data from {}: {error}", target.display()))?;
    let standalone = &editor.costs;

    let preview_json = if preview {
        let mut preview_doc = Document::parse(&cost_preview_doc())
            .map_err(|error| anyhow!("cannot build cost preview skeleton: {error}"))?;
        let options = CostWriteOptions {
            all_six: true,
            ..CostWriteOptions::default()
        };
        let write_report = write_modop_costs(&mut preview_doc, &farm, &options)
            .map_err(|error| anyhow!("cannot build cost preview: {error}"))?;
        let xml = String::from_utf8_lossy(&preview_doc.to_bytes()).into_owned();
        Some(json!({
            "items_written": write_report.items_written,
            "maintenance_written": write_report.maintenance_written,
            "influence_cost_type_written": write_report.influence_cost_type_written,
            "influence_cost_points_written": write_report.influence_cost_points_written,
            "warnings": write_report.warnings,
            "xml": xml,
        }))
    } else {
        None
    };
    let standalone_slots: Vec<Value> = standalone
        .ingredients
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            json!({
                "slot": index + 1,
                "ingredient": slot.ingredient,
                "amount": slot.amount,
                "empty": slot.is_empty(),
            })
        })
        .collect();
    let farm_ingredients: Vec<Value> = farm
        .ingredients
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            json!({
                "slot": index + 1,
                "ingredient": slot.ingredient,
                "amount": slot.amount,
                "empty": slot.is_empty(),
            })
        })
        .collect();
    let farm_maintenance: Vec<Value> = farm
        .maintenance
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let inactive =
                if slot.product == SPECIAL_INACTIVE_PRODUCT && !slot.amount.trim().is_empty() {
                    Some(inactive_amount(&slot.amount))
                } else {
                    None
                };
            json!({
                "slot": index + 1,
                "product": slot.product,
                "amount": slot.amount,
                "empty": slot.product.trim().is_empty() && slot.amount.trim().is_empty(),
                "inactive_amount": inactive,
            })
        })
        .collect();
    let active_standalone = standalone
        .ingredients
        .iter()
        .filter(|slot| !slot.is_empty())
        .count();
    let active_farm = farm
        .ingredients
        .iter()
        .filter(|slot| !slot.is_empty())
        .count();
    let active_maintenance = farm
        .maintenance
        .iter()
        .filter(|slot| !(slot.product.trim().is_empty() && slot.amount.trim().is_empty()))
        .count();
    let resolved_json = resolved.as_ref().map(|(raw, path)| {
        json!({
            "input": raw,
            "templates_dir": templates_dir
                .as_ref()
                .map(|dir| dir.display().to_string()),
            "path": path.display().to_string(),
        })
    });
    let value = json!({
        "file": target.display().to_string(),
        "editor_file": editor.file.as_ref().map(|path| path.display().to_string()),
        "regions": farm.regions,
        "africa": farm.africa,
        "standalone": {
            "active_slots": active_standalone,
            "slots": standalone_slots,
        },
        "farm_factory": {
            "active_ingredients": active_farm,
            "active_maintenance": active_maintenance,
            "ingredients": farm_ingredients,
            "maintenance": farm_maintenance,
        },
        "resolved_template": resolved_json,
        "preview": preview_json,
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        print_costs_text(&value);
    }
    Ok(())
}

pub(super) fn regions_show(args: &RegionsShowArgs) -> Result<()> {
    let RegionsShowArgs {
        targets,
        app_dir,
        editor_files,
        cache,
        gui_trans,
        lang,
        prefer_mods,
        json,
    } = args;
    let targets: Vec<String> = targets
        .iter()
        .map(|target| target.trim().to_owned())
        .filter(|target| !target.is_empty())
        .collect();
    if targets.is_empty() {
        bail!("at least one GUID or name is required");
    }
    if let Some(app) = app_dir
        && !app.is_dir()
    {
        bail!("app folder not found: {}", app.display());
    }
    if let Some(dir) = editor_files
        && !dir.is_dir()
    {
        bail!("EditorFiles folder not found: {}", dir.display());
    }
    let cache_path = if let Some(path) = cache {
        path.clone()
    } else if let Some(app) = app_dir {
        app.join("Temp").join("regions.cache")
    } else {
        bail!(
            "regions cache not found: provide --app-dir <ModTool folder> (Temp/regions.cache) or --cache <regions.cache>"
        );
    };
    if !cache_path.is_file() {
        bail!("regions cache not found: {}", cache_path.display());
    }
    let t_all_dir = if let Some(dir) = editor_files {
        dir.join("_tAll")
    } else if let Some(app) = app_dir {
        app.join("EditorFiles").join("_tAll")
    } else {
        PathBuf::new()
    };
    let gui_path = if let Some(path) = gui_trans {
        Some(path.clone())
    } else if let Some(raw) = lang {
        let Some(app) = app_dir else {
            bail!(
                "--lang requires --app-dir (local/trans_<suffix>.xml) or an explicit --gui-trans <file>"
            );
        };
        let language = raw
            .parse::<Language>()
            .map_err(|error| anyhow!("invalid --lang {raw:?}: {error}"))?;
        Some(local_translation_path(app, language))
    } else {
        None
    };
    let translations = match &gui_path {
        Some(path) => {
            if !path.is_file() {
                bail!("GUI translations file not found: {}", path.display());
            }
            Some(
                GuiTranslations::load(path)
                    .with_context(|| format!("cannot load GUI translations {}", path.display()))?,
            )
        }
        None => None,
    };
    let bytes =
        fs::read(&cache_path).with_context(|| format!("cannot read {}", cache_path.display()))?;
    let regions = RegionDictionary::from_cache_text(&String::from_utf8_lossy(&bytes));
    let mut results = Vec::new();
    for target in &targets {
        // Direct dictionary keys (GUIDs/names) go through
        // get_region_internal; wrapper/file names resolve through
        // get_region (filename_wild + GUID fallback).
        let direct_raw = get_region_internal(&regions, target, false, None);
        let (raw, translated) = if !direct_raw.is_empty() || regions.contains(target) {
            (
                direct_raw,
                get_region_internal(&regions, target, true, translations.as_ref()),
            )
        } else {
            (
                get_region(&regions, target, false, None, &t_all_dir, *prefer_mods),
                get_region(
                    &regions,
                    target,
                    true,
                    translations.as_ref(),
                    &t_all_dir,
                    *prefer_mods,
                ),
            )
        };
        let region_number = get_region_num(RegionSet::from_region_string(&raw));
        let found = !raw.is_empty() || regions.contains(target);
        let region_names: Vec<&str> = if raw.is_empty() {
            Vec::new()
        } else {
            raw.split(';')
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .collect()
        };
        results.push(json!({
            "query": target,
            "found": found,
            "raw": raw,
            "translated": translated,
            "regions": region_names,
            "region_number": region_number,
        }));
    }
    let value = json!({
        "cache": cache_path.display().to_string(),
        "entries": regions.len(),
        "editor_files": editor_files.as_ref().map(|path| path.display().to_string()),
        "t_all": if t_all_dir.as_os_str().is_empty() {
            None
        } else {
            Some(t_all_dir.display().to_string())
        },
        "gui_trans": gui_path.as_ref().map(|path| path.display().to_string()),
        "translations_loaded": translations.is_some(),
        "prefer_mods": prefer_mods,
        "count": results.len(),
        "results": results,
    });
    if *json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "regions-show: {} entr{} in {} (translations: {})",
            regions.len(),
            if regions.len() == 1 { "y" } else { "ies" },
            cache_path.display(),
            gui_path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "none".to_owned())
        );
        for result in value["results"].as_array().into_iter().flatten() {
            println!(
                "  {}\traw={:?}\ttranslated={:?}\tregion_number={}",
                one_line(result["query"].as_str().unwrap_or("")),
                result["raw"].as_str().unwrap_or(""),
                result["translated"].as_str().unwrap_or(""),
                result["region_number"],
            );
        }
    }
    Ok(())
}
