//! Installed mods.

use super::*;

pub(super) fn mods_list(
    anno_dir: &Option<PathBuf>,
    root: &Option<PathBuf>,
    mode: u8,
    modtool_first: bool,
    find_guid: &Option<String>,
    json: bool,
) -> Result<()> {
    if let Some(guid) = find_guid {
        let search_root = match (root, anno_dir) {
            (Some(root), _) => root.clone(),
            (None, Some(anno)) => anno.join("mods"),
            (None, None) => bail!("--find-guid requires --root or --anno-dir"),
        };
        if !search_root.is_dir() {
            bail!("search root is not a directory: {}", search_root.display());
        }
        let matches = mod_find(&search_root, guid);
        let value = json!({
            "query": guid,
            "root": search_root.display().to_string(),
            "count": matches.len(),
            "matches": matches,
        });
        if json {
            println!("{}", serde_json::to_string_pretty(&value)?);
        } else {
            println!(
                "mod-find: {} match(es) for GUID {} in {}",
                matches.len(),
                guid,
                search_root.display()
            );
            for name in &matches {
                println!("  {name}");
            }
        }
        return Ok(());
    }
    if mode == 3 {
        let Some(root) = root else {
            bail!("--mode 3 requires --root <folder>");
        };
        if !root.is_dir() {
            bail!("source root is not a directory: {}", root.display());
        }
    } else {
        let Some(anno) = anno_dir else {
            bail!("--anno-dir <folder containing mods/> is required for --mode {mode}");
        };
        if !anno.is_dir() {
            bail!("Anno folder is not a directory: {}", anno.display());
        }
    }
    let anno_path = anno_dir.clone().unwrap_or_default();
    let lists = refresh_modman_lists(&anno_path, root.as_deref(), mode, modtool_first);
    let mods_base = anno_path.join("mods");
    let value = json!({
        "mode": mode,
        "modtool_first": modtool_first,
        "sorter": sorter(modtool_first),
        "anno_dir": anno_dir.as_ref().map(|path| path.display().to_string()),
        "root": root.as_ref().map(|path| path.display().to_string()),
        "lists": mod_lists_json(&lists, &mods_base, root.as_deref()),
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        for (label, entries) in [
            ("active", &lists.active),
            ("passive", &lists.passive),
            ("source", &lists.source),
        ] {
            let Some(entries) = entries else {
                continue;
            };
            println!("{label}: {} mod folder(s)", entries.len());
            for entry in entries {
                let info = &entry.info;
                let modinfo_name = info
                    .modinfo
                    .as_ref()
                    .and_then(|summary| summary.name.as_deref().or(summary.mod_id.as_deref()))
                    .unwrap_or("-");
                println!(
                    "  {}\t{}\t{}\t{}\tassets_xml={}",
                    one_line(&entry.folder_name),
                    info.origin.as_str(),
                    one_line(if info.content_type.is_empty() {
                        "-"
                    } else {
                        &info.content_type
                    }),
                    one_line(modinfo_name),
                    info.has_assets_xml
                );
            }
        }
    }
    Ok(())
}

pub(super) fn mods_anno(args: &ModsAnnoArgs) -> Result<()> {
    let ModsAnnoArgs {
        anno_dir,
        filter,
        json,
    } = args;
    let filter = parse_anno_mods_filter(filter)?;
    if !anno_dir.is_dir() {
        bail!("Anno folder is not a directory: {}", anno_dir.display());
    }
    let mods_dir = anno_dir.join("mods");
    let mods = match filter {
        AnnoModsFilter::All => anno_mods(anno_dir),
        other => get_anno_mods(anno_dir, other),
    };
    let filter_name = anno_mods_filter_name(filter);
    let value = json!({
        "anno_dir": anno_dir.display().to_string(),
        "mods_dir": mods_dir.display().to_string(),
        "mods_dir_exists": mods_dir.is_dir(),
        "filter": filter_name,
        "filter_type": filter.autoit_type(),
        "count": mods.len(),
        "mods": &mods,
    });
    if *json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "mods-anno: {} mod(s) in {} (filter {}{})",
            mods.len(),
            mods_dir.display(),
            filter_name,
            if mods_dir.is_dir() {
                ""
            } else {
                ", mods folder missing"
            }
        );
        for name in &mods {
            println!("  {}", one_line(name));
        }
    }
    Ok(())
}
