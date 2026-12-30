//! Settings, workspace, construction menu, triggers and residents.

use super::*;

pub(super) fn settings_show(app_dir: &Path, json: bool) -> Result<()> {
    let load = Settings::load(app_dir)
        .with_context(|| format!("cannot load settings from {}", app_dir.display()))?;
    let settings = &load.settings;
    let report = &load.report;
    let paths = AppPaths::new(app_dir);
    let effective_game_language = settings.effective_game_language(app_dir);
    let value = json!({
        "app_dir": app_dir.display().to_string(),
        "config_path": report.path.display().to_string(),
        "existed": report.existed,
        "encoding": report.encoding.name(),
        "bytes": report.bytes,
        "keys_loaded": report.keys_loaded,
        "unknown_keys": report.unknown_keys,
        "users_loaded": report.users_loaded,
        "legacy_lang_gui_de": report.legacy_lang_gui_de,
        "game_texts_missing": report.game_texts_missing,
        "needs_setup": report.needs_setup(false),
        "effective_game_language": effective_game_language.as_str(),
        "warnings": report.warnings,
        "paths": {
            "config_file": paths.config_file().display().to_string(),
            "new_mods_dir": paths.new_mods_dir().display().to_string(),
            "new_mods_packages_dir": paths.new_mods_packages_dir().display().to_string(),
            "editor_files_dir": paths.editor_files_dir().display().to_string(),
            "editor_files_all_dir": paths.editor_files_all_dir().display().to_string(),
            "modgraphics_dir": paths.modgraphics_dir().display().to_string(),
            "temp_dir": paths.temp_dir().display().to_string(),
            "res_dir": paths.res_dir().display().to_string(),
            "source_xml_dir": paths.source_xml_dir().display().to_string(),
            "output_dir": paths.output_dir().display().to_string(),
            "local_dir": paths.local_dir().display().to_string(),
            "html_dir": paths.html_dir().display().to_string(),
            "texts_xml": paths.texts_xml(&settings.game_language).display().to_string(),
        },
        "settings": settings_json(settings),
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "settings: {} (existed: {}, encoding: {}, {} bytes, {} key(s) loaded, {} warning(s))",
            report.path.display(),
            report.existed,
            report.encoding.name(),
            report.bytes,
            report.keys_loaded,
            report.warnings.len()
        );
        println!(
            "  language: {} ({}), game language: {} (effective: {})",
            settings.language.gui_name(),
            settings.language.suffix(),
            settings.game_language.as_str(),
            effective_game_language.as_str()
        );
        println!(
            "  game path: {} (sorter {:?})",
            settings.game_path.display(),
            settings.sort_prefix()
        );
        println!(
            "  user: {} — base GUID {} ({})",
            settings.user_name,
            settings.base_guid,
            settings.base_guid_text()
        );
        println!(
            "  modtool_first: {}, autoinstall: {}, autoinstallmodels: {}, language: {:?}",
            settings.modtool_first,
            settings.auto_install,
            settings.auto_install_models,
            settings.language
        );
        println!(
            "  source_xml: {} — texts file {}",
            paths.source_xml_dir().display(),
            if settings.has_game_texts(app_dir) {
                "present"
            } else {
                "missing"
            }
        );
        if report.needs_setup(false) {
            println!("  first-run setup: required (AssetEditor.ini missing)");
        }
        for warning in &report.warnings {
            println!("  warning: {warning}");
        }
    }
    Ok(())
}

pub(super) fn history_parse(file: &Path, capacity: &Option<usize>, json: bool) -> Result<()> {
    let capacity = capacity.unwrap_or(HISTORY_MAX);
    if capacity == 0 {
        bail!("--capacity must be at least 1");
    }
    if !file.is_file() {
        bail!("workspace file not found: {}", file.display());
    }
    let bytes = fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let report = parse_workspace(&text, capacity);
    let value = json!({
        "file": file.display().to_string(),
        "capacity": capacity,
        "history_max": HISTORY_MAX,
        "count": report.entries.len(),
        "entries": report.entries,
        "section_found": report.section_found,
        "skipped_invalid": report.skipped_invalid,
        "skipped_duplicate": report.skipped_duplicate,
        "truncated": report.truncated,
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "history-parse: {} entr{} in {} (capacity {}, [history] section {})",
            report.entries.len(),
            if report.entries.len() == 1 {
                "y"
            } else {
                "ies"
            },
            file.display(),
            capacity,
            if report.section_found {
                "found"
            } else {
                "missing"
            }
        );
        println!(
            "  skipped: {} invalid, {} duplicate, {} truncated",
            report.skipped_invalid, report.skipped_duplicate, report.truncated
        );
        if !report.entries.is_empty() {
            println!("  entries: {}", report.entries.join(" "));
        }
    }
    Ok(())
}

pub(super) fn buildmenu_using(guid: &str, app_dir: &Path, json: bool) -> Result<()> {
    let layout = build_menu_layout(app_dir)?;
    let assets = layout.default_assets();
    let target = guid.trim();
    if target.is_empty() {
        bail!("GUID must not be empty");
    }
    let menus = menus_using(&layout, &assets, target)
        .with_context(|| format!("cannot scan build menus for {target}"))?;
    let chains = production_chains_for_building(&layout, &assets, target, None)
        .with_context(|| format!("cannot scan production chains for {target}"))?;
    let value = json!({
        "guid": target,
        "app_dir": app_dir.display().to_string(),
        "editor_files": layout.editor_files().display().to_string(),
        "menu_list": layout.menu_summary_list_path().display().to_string(),
        "menu_list_exists": layout.menu_summary_list_path().is_file(),
        "asset_dirs": assets
            .dirs()
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>(),
        "menus": menus,
        "chains": chains,
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "buildmenu-using: {target} — {} menu(s), {} production chain(s)",
            menus.len(),
            chains.len()
        );
        for menu in &menus {
            println!("  menu {menu}");
        }
        for chain in &chains {
            println!("  chain {chain}");
        }
        if menus.is_empty() && !layout.menu_summary_list_path().is_file() {
            println!(
                "  note: menu list not found: {}",
                layout.menu_summary_list_path().display()
            );
        }
    }
    Ok(())
}

pub(super) fn buildmenu_prodchain(guid: &str, app_dir: &Path, json: bool) -> Result<()> {
    let layout = build_menu_layout(app_dir)?;
    let assets = layout.default_assets();
    let target = guid.trim();
    if target.is_empty() {
        bail!("GUID must not be empty");
    }
    let detected = get_prodchain_mode(&assets, target)
        .with_context(|| format!("cannot detect production-chain mode for {target}"))?;
    let outcome = new_prodchain_load(&assets, target)
        .with_context(|| format!("cannot load production chain {target}"))?;
    let slots = &outcome.slots;
    let value = json!({
        "guid": target,
        "app_dir": app_dir.display().to_string(),
        "loaded_guid": outcome.loaded_guid,
        "mode": chain_mode_name(slots.mode),
        "detected_mode": chain_mode_name(detected),
        "tier0": slots.tier0,
        "tier1": slots.tier1_active(),
        "tier2": slots.tier2_active(),
        "tier3": slots.tier3_active(),
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else if outcome.loaded_guid.is_none() {
        println!(
            "buildmenu-prodchain: {target} — no wrapper found under {}",
            assets
                .dirs()
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
    } else {
        println!(
            "buildmenu-prodchain: {target} — {} mode, output building {}",
            chain_mode_name(slots.mode),
            if slots.tier0.is_empty() {
                "-"
            } else {
                &slots.tier0
            }
        );
        for (label, values) in [
            ("tier1", slots.tier1_active()),
            ("tier2", slots.tier2_active()),
            ("tier3", slots.tier3_active()),
        ] {
            let filled: Vec<&str> = values
                .iter()
                .map(String::as_str)
                .filter(|value| !value.is_empty())
                .collect();
            println!(
                "  {label} ({} slot(s), {} filled): {}",
                values.len(),
                filled.len(),
                if filled.is_empty() {
                    "-".to_owned()
                } else {
                    filled.join(" ")
                }
            );
        }
    }
    Ok(())
}

pub(super) fn triggers_render(args: &TriggersRenderArgs) -> Result<()> {
    let TriggersRenderArgs {
        asset,
        mode,
        unhide_guid,
        unlock_guid,
        unhide_amount,
        unlock_amount,
        anchor,
        passive_guid,
        chain_guid,
        names,
        base_guid,
        reset_trigger,
        out,
        overwrite,
        json,
    } = args;
    let asset_guid = parse_guid_arg(asset, "--asset")?;
    let mode = parse_trigger_mode(mode)?;
    let unhide = parse_trigger_target(
        unhide_guid,
        *unhide_amount,
        "--unhide-guid",
        "--unhide-amount",
    )?;
    let unlock = parse_trigger_target(
        unlock_guid,
        *unlock_amount,
        "--unlock-guid",
        "--unlock-amount",
    )?;
    let mut state = TriggerState::new(mode);
    match mode {
        TriggerMode::Objects | TriggerMode::Unlock => {
            state.unhide_object = unhide;
            state.unlock_object = unlock;
        }
        TriggerMode::Population => {
            state.unhide_population = unhide;
            state.unlock_population = unlock;
        }
        TriggerMode::AlwaysTrue | TriggerMode::Unset => {}
    }
    let mut trigger_names = TriggerNames::new();
    for raw in names {
        let Some((guid, name)) = raw.split_once('=') else {
            bail!("invalid --name {raw:?}; expected GUID=NAME");
        };
        let guid = parse_guid_arg(guid, "--name")?;
        trigger_names.insert(guid, name.trim());
    }
    let options = TriggerCreateOptions {
        output: TriggerOutputOptions {
            anchor_guid: parse_guid_arg(anchor, "--anchor")?,
            passive_guid: passive_guid
                .as_deref()
                .map(|raw| parse_guid_arg(raw, "--passive-guid"))
                .transpose()?,
            chain_guid: chain_guid
                .as_deref()
                .map(|raw| parse_guid_arg(raw, "--chain-guid"))
                .transpose()?,
        },
        create_reset_trigger: *reset_trigger,
    };
    let mut registry = GuidRegistry::with_range(*base_guid, u32::MAX);
    let document =
        create_trigger_document(&mut registry, asset_guid, &state, &options, &trigger_names)
            .map_err(|error| anyhow!("cannot render trigger document: {error}"))?;
    let written = if let Some(out) = out {
        if out.is_dir() {
            bail!("output path is a directory: {}", out.display());
        }
        write_output(out, document.xml.as_bytes(), *overwrite)
            .with_context(|| format!("cannot write {}", out.display()))?;
        Some(out.display().to_string())
    } else {
        None
    };
    let triggers: Vec<Value> = document
        .generation
        .triggers
        .iter()
        .map(|trigger| {
            json!({
                "guid": trigger.guid.value(),
                "role": trigger_role_name(trigger.role),
                "kind": trigger_kind_name(trigger.kind),
                "fallback": trigger.fallback,
                "target": trigger.target.map(|target| json!({
                    "guid": target.guid.map(Guid::value),
                    "amount": target.amount,
                    "resolved_amount": target.resolved_amount(),
                })),
                "xml": trigger.xml,
            })
        })
        .collect();
    let value = json!({
        "asset_guid": asset_guid.value(),
        "mode": trigger_mode_name(mode),
        "base_guid": base_guid,
        "anchor_guid": options.output.anchor_guid.value(),
        "trigger_guids": document
            .generation
            .triggers
            .iter()
            .map(|trigger| trigger.guid.value())
            .collect::<Vec<_>>(),
        "reset_guid": document.reset_guid.map(Guid::value),
        "collector": document.generation.collector,
        "triggers": triggers,
        "xml": document.xml,
        "written": written,
    });
    if *json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "triggers-render: asset {} — {} mode, {} trigger(s), guid(s) {}",
            asset_guid.value(),
            trigger_mode_name(mode),
            document.generation.triggers.len(),
            document
                .generation
                .triggers
                .iter()
                .map(|trigger| trigger.guid.value().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
        if let Some(reset_guid) = document.reset_guid {
            println!("  reset trigger GUID: {}", reset_guid.value());
        }
        println!("  collector: {}", document.generation.collector);
        println!("{}", document.xml);
        if let Some(written) = &written {
            println!("wrote {written}");
        }
    }
    Ok(())
}

pub(super) fn pop_max_res(args: &PopMaxResArgs) -> Result<()> {
    let PopMaxResArgs {
        population_dir,
        population,
        xml,
        json,
    } = args;
    if let Some(xml_path) = xml {
        if population.is_some() || population_dir.is_some() {
            bail!("--xml cannot be combined with --population or --population-dir");
        }
        if !xml_path.is_file() {
            bail!("population XML file not found: {}", xml_path.display());
        }
        let bytes =
            fs::read(xml_path).with_context(|| format!("cannot read {}", xml_path.display()))?;
        let text = String::from_utf8_lossy(&bytes);
        let resident_max = get_max_res_xml(&text);
        let value = json!({
            "source": "xml_file",
            "population_dir": null,
            "population": null,
            "xml_file": xml_path.display().to_string(),
            "method": "xml",
            "index": null,
            "file": null,
            "path": xml_path.display().to_string(),
            "exists": true,
            "resident_max": resident_max,
            "resident_files": RESIDENT_POPULATION_FILES.len(),
        });
        if *json {
            println!("{}", serde_json::to_string_pretty(&value)?);
        } else {
            println!(
                "pop-max-res: {resident_max}  (XML file {})",
                xml_path.display()
            );
        }
        return Ok(());
    }
    let Some(dir) = population_dir else {
        bail!("--population-dir <dir> is required (or use --xml <file>)");
    };
    let Some(raw) = population else {
        bail!(
            "--population <file-or-name> is required (e.g. farmer, 0 or \"1010343 [Bauernhaus].xml\")"
        );
    };
    let raw = raw.trim();
    if raw.is_empty() {
        bail!("--population must not be empty");
    }
    let selection = if raw.bytes().all(|byte| byte.is_ascii_digit()) {
        let index = raw
            .parse::<usize>()
            .map_err(|_| anyhow!("invalid --population index {raw:?}"))?;
        PopulationSelection::Index {
            index,
            method: "index",
        }
    } else if let Some(index) = resident_file_index(raw) {
        PopulationSelection::Index {
            index,
            method: "name",
        }
    } else if let Some(index) = population_alias_index(raw) {
        PopulationSelection::Index {
            index,
            method: "name",
        }
    } else {
        PopulationSelection::File(raw.to_owned())
    };
    let (resident_max, method, index, file, path) = match selection {
        PopulationSelection::Index { index, method } => {
            let resident_max = get_max_res_for_population(dir, index);
            let file = RESIDENT_POPULATION_FILES
                .get(index)
                .map(|name| (*name).to_owned());
            let path = file.as_ref().map(|name| dir.join(name));
            (resident_max, method, Some(index), file, path)
        }
        PopulationSelection::File(file) => {
            let resident_max = get_max_res(dir, &file);
            let path = dir.join(&file);
            (resident_max, "file", None, Some(file), Some(path))
        }
    };
    let exists = file.as_deref().is_some_and(|name| {
        SafeRelativePath::parse(name).is_ok_and(|relative| relative.components().len() == 1)
    }) && path.as_ref().is_some_and(|path| path.is_file());
    let value = json!({
        "source": "population_dir",
        "population_dir": dir.display().to_string(),
        "population": raw,
        "xml_file": null,
        "method": method,
        "index": index,
        "file": file,
        "path": path.as_ref().map(|path| path.display().to_string()),
        "exists": exists,
        "resident_max": resident_max,
        "resident_files": RESIDENT_POPULATION_FILES.len(),
    });
    if *json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        match (&file, index) {
            (Some(file), Some(index)) => {
                println!("pop-max-res: {resident_max}  ({file}, index {index})");
            }
            (Some(file), None) => println!("pop-max-res: {resident_max}  ({file})"),
            _ => println!(
                "pop-max-res: {resident_max}  (index out of range for RESIDENT_POPULATION_FILES)"
            ),
        }
        if let Some(path) = &path {
            println!(
                "  file: {} ({})",
                path.display(),
                if exists {
                    "present"
                } else {
                    "missing or invalid"
                }
            );
        }
        println!("  folder: {}", dir.display());
    }
    Ok(())
}
