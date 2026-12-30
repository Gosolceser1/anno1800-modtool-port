//! Numbers in use.

use super::*;

pub(super) fn guid_scan(root: &Path, json: bool) -> Result<()> {
    if !root.is_dir() {
        bail!("mods folder is not a directory: {}", root.display());
    }
    let scan = scan_double_guids(root);
    let value = json!({
        "root": root.display().to_string(),
        "mods_scanned": scan.mods_scanned,
        "duplicate_count": scan.duplicate_guids.len(),
        "duplicate_guids": scan
            .duplicate_guids
            .iter()
            .map(|duplicate| json!({
                "guid": duplicate.guid,
                "mod_name": duplicate.mod_name,
                "first_mod": duplicate.first_mod,
                "field": duplicate.field.element_name(),
                "first_field": duplicate.first_field.element_name(),
                "same_mod": duplicate.same_mod,
            }))
            .collect::<Vec<_>>(),
        "skipped_sep_mods": scan.skipped_sep_mods,
        "warnings": scan.warnings,
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "guid-scan: {} mod(s) scanned in {}, {} duplicate(s){}",
            scan.mods_scanned,
            root.display(),
            scan.duplicate_guids.len(),
            if scan.skipped_sep_mods.is_empty() {
                String::new()
            } else {
                format!(
                    ", {} separator folder(s) skipped",
                    scan.skipped_sep_mods.len()
                )
            }
        );
        for duplicate in &scan.duplicate_guids {
            println!(
                "  {}: {} ({}) duplicates {} ({}){}",
                duplicate.guid,
                one_line(&duplicate.mod_name),
                duplicate.field.element_name(),
                one_line(&duplicate.first_mod),
                duplicate.first_field.element_name(),
                if duplicate.same_mod { ", same mod" } else { "" }
            );
        }
        for skipped in &scan.skipped_sep_mods {
            println!("  skipped separator folder: {}", one_line(skipped));
        }
        for warning in &scan.warnings {
            println!("  warning: {}", one_line(warning));
        }
    }
    Ok(())
}

pub(super) fn check(
    paths: &[PathBuf],
    mods_dirs: &[PathBuf],
    guids: &[String],
    cache: &Option<PathBuf>,
    docklands_texts: &Option<PathBuf>,
    base_guid: u32,
    json: bool,
) -> Result<()> {
    if base_guid == 0 || base_guid >= VALID_GUID_MAX_EXCLUSIVE {
        bail!("--base-guid must be in 1..{VALID_GUID_MAX_EXCLUSIVE}, got {base_guid}");
    }
    if paths.is_empty() && mods_dirs.is_empty() && cache.is_none() && docklands_texts.is_none() {
        bail!("at least one PATH, --mods-dir, --cache or --docklands-texts is required");
    }
    let mut check_guids = Vec::with_capacity(guids.len());
    for raw in guids {
        check_guids.push(parse_guid_arg(raw, "--guid")?.value());
    }
    let mut mod_dirs: Vec<PathBuf> = Vec::new();
    let mut seen_mod_dirs: Vec<PathBuf> = Vec::new();
    let mut file_inputs: Vec<(PathBuf, GuidFileKind)> = Vec::new();
    let mut positional_cache: Option<PathBuf> = None;
    for path in paths {
        if !path.exists() {
            bail!("path not found: {}", path.display());
        }
        if path.is_dir() {
            push_guid_mod_dir(path, &mut mod_dirs, &mut seen_mod_dirs)?;
            continue;
        }
        let kind = classify_guid_file(path)?;
        if kind == GuidFileKind::Cache && positional_cache.is_none() {
            positional_cache = Some(path.clone());
        }
        file_inputs.push((path.clone(), kind));
    }
    for dir in mods_dirs {
        push_guid_mod_dir(dir, &mut mod_dirs, &mut seen_mod_dirs)?;
    }
    if let Some(cache_path) = cache
        && !cache_path.is_file()
    {
        bail!("cache file not found: {}", cache_path.display());
    }
    if let Some(texts) = docklands_texts
        && !texts.is_file()
    {
        bail!("docklands texts file not found: {}", texts.display());
    }

    let registry_cache = cache.clone().or(positional_cache);
    let used_report = load_used_guids(
        registry_cache.as_deref().unwrap_or_else(|| Path::new("")),
        docklands_texts.as_deref(),
        base_guid,
    );
    let used_guids: Vec<u32> = used_report.registry.guids().map(Guid::value).collect();
    let used_collisions: Vec<Value> = used_report
        .registry
        .collisions()
        .into_iter()
        .map(|collision| {
            json!({
                "guid": collision.guid.value(),
                "sources": collision.sources,
            })
        })
        .collect();
    let used_range_problems: Vec<Value> = used_guids
        .iter()
        .filter_map(|&guid| {
            guid_range_problem(guid, base_guid)
                .map(|reason| json!({"guid": guid, "reason": reason}))
        })
        .collect();
    let used_json = json!({
        "source": match used_report.source {
            UsedGuidsSource::Cache => "cache",
            UsedGuidsSource::Seeded => "seeded",
        },
        "cache": registry_cache.as_ref().map(|path| path.display().to_string()),
        "docklands_texts": docklands_texts
            .as_ref()
            .map(|path| path.display().to_string()),
        "base_guid": used_report.registry.base(),
        "max_guid": used_report.registry.max(),
        "cache_entries": used_report.cache_entries,
        "reserved": used_report.reserved,
        "docklands_guids": used_report.docklands_guids,
        "skipped_cache_lines": used_report.skipped_cache_lines,
        "total": used_guids.len(),
        "guids": used_guids,
        "collisions": used_collisions,
        "range_problems": used_range_problems,
    });

    let mut mods_json: Vec<Value> = Vec::new();
    for dir in &mod_dirs {
        let check_report = guid_check(dir, &check_guids);
        let duplicate_scan = scan_double_guids(dir);
        let matches: Vec<Value> = check_report
            .matches
            .iter()
            .map(|entry| json!({"guid": entry.guid, "mod_name": entry.mod_name}))
            .collect();
        let duplicates: Vec<Value> = duplicate_scan
            .duplicate_guids
            .iter()
            .map(|duplicate| {
                json!({
                    "guid": duplicate.guid,
                    "mod_name": duplicate.mod_name,
                    "first_mod": duplicate.first_mod,
                    "field": duplicate.field.element_name(),
                    "first_field": duplicate.first_field.element_name(),
                    "same_mod": duplicate.same_mod,
                })
            })
            .collect();
        mods_json.push(json!({
            "dir": dir.display().to_string(),
            "guidcheck": {
                "check_guids": &check_guids,
                "scanned": check_report.scanned,
                "matches": matches,
                "warnings": check_report.warnings,
            },
            "duplicates": {
                "mods_scanned": duplicate_scan.mods_scanned,
                "duplicate_count": duplicates.len(),
                "duplicate_guids": duplicates,
                "skipped_sep_mods": duplicate_scan.skipped_sep_mods,
                "warnings": duplicate_scan.warnings,
            },
        }));
    }

    let mut files_json: Vec<Value> = Vec::new();
    for (path, kind) in &file_inputs {
        match kind {
            GuidFileKind::Cache => {
                let bytes =
                    fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
                let text = String::from_utf8_lossy(&bytes);
                let (cache, skipped) = GuidCache::parse(&text);
                let cache_guids: Vec<u32> = cache.iter().collect();
                let range_problems: Vec<Value> = cache_guids
                    .iter()
                    .filter_map(|&guid| {
                        guid_range_problem(guid, base_guid).map(|reason| {
                            json!({
                                "guid": guid,
                                "reason": reason,
                                "fields": ["cache"],
                            })
                        })
                    })
                    .collect();
                files_json.push(json!({
                    "path": path.display().to_string(),
                    "kind": "cache",
                    "entries": cache.len(),
                    "skipped_lines": skipped,
                    "used_guids": cache_guids,
                    "duplicates": [],
                    "range_problems": range_problems,
                }));
            }
            GuidFileKind::Xml => {
                files_json.push(scan_guid_xml_file(path, base_guid)?);
            }
        }
    }

    let value = json!({
        "base_guid": base_guid,
        "guid_range": {
            "low": GUID_MIN,
            "display_max": GUID_MAX,
            "valid_max_exclusive": VALID_GUID_MAX_EXCLUSIVE,
        },
        "used": used_json,
        "mods": mods_json,
        "files": files_json,
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        print_guid_check_text(&value);
    }
    Ok(())
}

pub(super) fn guid_release_preview(
    cache: &Path,
    modtool_xml_dir: &Option<PathBuf>,
    game_mods_dir: &Option<PathBuf>,
    target_mods_dir: &Option<PathBuf>,
    target_prefix: &Option<String>,
    docklands_texts: &Option<PathBuf>,
    base_guid: u32,
    json: bool,
) -> Result<()> {
    if base_guid == 0 || base_guid >= VALID_GUID_MAX_EXCLUSIVE {
        bail!("--base-guid must be in 1..{VALID_GUID_MAX_EXCLUSIVE}, got {base_guid}");
    }
    if modtool_xml_dir.is_none() && game_mods_dir.is_none() && target_mods_dir.is_none() {
        bail!(
            "at least one of --modtool-xml-dir, --game-mods-dir or --target-mods-dir is required"
        );
    }
    if !cache.is_file() {
        bail!("cache file not found: {}", cache.display());
    }
    for (label, dir) in [
        ("modtool XML folder", modtool_xml_dir),
        ("game mods folder", game_mods_dir),
        ("target mods folder", target_mods_dir),
    ] {
        if let Some(dir) = dir
            && !dir.is_dir()
        {
            bail!("{label} is not a directory: {}", dir.display());
        }
    }
    if let Some(texts) = docklands_texts
        && !texts.is_file()
    {
        bail!("docklands texts file not found: {}", texts.display());
    }
    let previous = load_used_guids(cache, docklands_texts.as_deref(), base_guid);
    let roots = ReleaseRoots {
        modtool_xml_dir: modtool_xml_dir.clone(),
        game_mods_dir: game_mods_dir.clone(),
        target_mods_dir: target_mods_dir.clone(),
        target_prefix: target_prefix.clone(),
        docklands_texts: docklands_texts.clone(),
    };
    let report = release_unused_guids(&previous.registry, &roots);
    let value = json!({
        "dry_run": true,
        "written": false,
        "cache": cache.display().to_string(),
        "base_guid": previous.registry.base(),
        "max_guid": previous.registry.max(),
        "previous": {
            "source": match previous.source {
                UsedGuidsSource::Cache => "cache",
                UsedGuidsSource::Seeded => "seeded",
            },
            "cache_entries": previous.cache_entries,
            "reserved": previous.reserved,
            "docklands_guids": previous.docklands_guids,
            "skipped_cache_lines": previous.skipped_cache_lines,
            "total": previous.registry.len(),
        },
        "roots": {
            "modtool_xml_dir": modtool_xml_dir
                .as_ref()
                .map(|path| path.display().to_string()),
            "game_mods_dir": game_mods_dir
                .as_ref()
                .map(|path| path.display().to_string()),
            "target_mods_dir": target_mods_dir
                .as_ref()
                .map(|path| path.display().to_string()),
            "target_prefix": target_prefix,
            "docklands_texts": docklands_texts
                .as_ref()
                .map(|path| path.display().to_string()),
        },
        "scanned_files": report.scanned_files,
        "released_count": report.released.len(),
        "released": report.released,
        "added_count": report.added.len(),
        "added": report.added,
        "rebuilt_total": report.registry.len(),
        "warnings": report.warnings,
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        print_guid_release_preview_text(&value);
    }
    Ok(())
}
