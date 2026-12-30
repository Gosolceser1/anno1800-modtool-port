//! What several of these commands need: arguments, checks and output.

use super::*;

pub(super) fn infer_translation_language(out: &Path) -> Result<Language> {
    let name = out
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let suffix = name
        .strip_prefix("trans_")
        .and_then(|rest| rest.strip_suffix(".xml"));
    let Some(suffix) = suffix else {
        bail!(
            "cannot infer target language from output file name {}; pass --lang <lang> or name the file trans_<suffix>.xml",
            out.display()
        );
    };
    Language::from_suffix(suffix).ok_or_else(|| {
        anyhow!(
            "unknown translation suffix {suffix:?} in {}; pass --lang <lang>",
            out.display()
        )
    })
}

pub(super) fn print_guid_release_preview_text(value: &Value) {
    println!("guid-release-preview: dry run — nothing written");
    let previous = &value["previous"];
    println!(
        "  cache: {} (source {}, {} entries, reserved {}, docklands +{}, skipped lines {}, previous total {})",
        value["cache"].as_str().unwrap_or(""),
        previous["source"].as_str().unwrap_or(""),
        previous["cache_entries"],
        previous["reserved"],
        previous["docklands_guids"],
        previous["skipped_cache_lines"],
        previous["total"]
    );
    let roots = &value["roots"];
    println!(
        "  roots: modtool_xml={}, game_mods={}, target_mods={}, prefix={}, docklands_texts={}",
        roots["modtool_xml_dir"].as_str().unwrap_or("-"),
        roots["game_mods_dir"].as_str().unwrap_or("-"),
        roots["target_mods_dir"].as_str().unwrap_or("-"),
        roots["target_prefix"].as_str().unwrap_or("-"),
        roots["docklands_texts"].as_str().unwrap_or("-")
    );
    println!("  scanned files: {}", value["scanned_files"]);
    let join_guids = |guids: &Value| -> String {
        guids
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| item.as_u64().unwrap_or_default().to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default()
    };
    for (label, key, count_key) in [
        ("released", "released", "released_count"),
        ("added", "added", "added_count"),
    ] {
        let count = value[count_key].as_u64().unwrap_or_default();
        let joined = join_guids(&value[key]);
        println!(
            "  {label} ({count}): {}",
            if joined.is_empty() {
                "-".to_owned()
            } else {
                joined
            }
        );
    }
    println!("  rebuilt total: {}", value["rebuilt_total"]);
    for warning in value["warnings"].as_array().into_iter().flatten() {
        println!("  warning: {}", one_line(warning.as_str().unwrap_or("")));
    }
}

pub(super) const COST_PREVIEW_DOC: &str = "<ModOps><ModOp Type=\"replace\" GUID=\"0\"><Asset><Template>Asset</Template><Values/></Asset></ModOp></ModOps>";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GuidFileKind {
    Cache,
    Xml,
}

pub(super) struct XmlGuidOccurrence {
    value: u32,
    field: &'static str,
}

pub(super) fn push_guid_mod_dir(
    dir: &Path,
    mod_dirs: &mut Vec<PathBuf>,
    seen: &mut Vec<PathBuf>,
) -> Result<()> {
    if !dir.exists() {
        bail!("path not found: {}", dir.display());
    }
    if !dir.is_dir() {
        bail!("mods folder is not a directory: {}", dir.display());
    }
    let absolute = absolute_lexical(dir);
    if !seen.iter().any(|existing| existing == &absolute) {
        seen.push(absolute);
        mod_dirs.push(dir.to_path_buf());
    }
    Ok(())
}

pub(super) fn classify_guid_file(path: &Path) -> Result<GuidFileKind> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let extension = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if name == CACHE_FILE_NAME || matches!(extension.as_str(), "cache" | "txt") {
        return Ok(GuidFileKind::Cache);
    }
    if extension == "xml" {
        return Ok(GuidFileKind::Xml);
    }
    bail!(
        "unsupported input file: {} (expected a mods folder, an .xml file or a guids.cache/.txt file)",
        path.display()
    )
}

pub(super) fn guid_range_problem(value: u32, base: u32) -> Option<&'static str> {
    if value == 0 {
        Some("zero")
    } else if value >= VALID_GUID_MAX_EXCLUSIVE {
        Some("above_valid_max")
    } else if value > GUID_MAX {
        Some("above_display_max")
    } else if value < base {
        Some("below_base")
    } else {
        None
    }
}

pub(super) fn parse_decimal_u32(raw: &str) -> Option<u32> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u32>().ok()
}

pub(super) fn xml_guid_occurrences(doc: &Document) -> Vec<XmlGuidOccurrence> {
    let root = doc.root();
    let mut out = Vec::new();
    for (parent_name, fields) in [
        (
            "Standard",
            &["Standard/GUID", "Standard/InfoDescription"][..],
        ),
        ("Skin", &["Skin/SkinName", "Skin/SkinDescription"][..]),
        ("Text", &["Text/GUID"][..]),
    ] {
        for parent in doc.descendants_named(root, parent_name) {
            for child in doc.child_elements(parent) {
                let Some(name) = doc.name(child) else {
                    continue;
                };
                let Some(field) = fields.iter().copied().find(|field| {
                    field
                        .rsplit('/')
                        .next()
                        .is_some_and(|wanted| wanted == name)
                }) else {
                    continue;
                };
                let Some(text) = doc.text_content(child) else {
                    continue;
                };
                if let Some(value) = parse_decimal_u32(text.trim()) {
                    out.push(XmlGuidOccurrence { value, field });
                }
            }
        }
    }
    out
}

pub(super) fn scan_guid_xml_file(path: &Path, base_guid: u32) -> Result<Value> {
    let bytes = fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let doc = Document::parse_bytes(&bytes)
        .map_err(|error| anyhow!("cannot parse XML {}: {error}", path.display()))?;
    let occurrences = xml_guid_occurrences(&doc);
    let mut per_guid: BTreeMap<u32, (usize, BTreeSet<&'static str>)> = BTreeMap::new();
    for occurrence in &occurrences {
        let entry = per_guid.entry(occurrence.value).or_default();
        entry.0 += 1;
        entry.1.insert(occurrence.field);
    }
    let used_guids: Vec<u32> = per_guid.keys().copied().collect();
    let duplicates: Vec<Value> = per_guid
        .iter()
        .filter(|(_, (count, _))| *count > 1)
        .map(|(&guid, (count, fields))| {
            json!({
                "guid": guid,
                "count": count,
                "fields": fields.iter().copied().collect::<Vec<_>>(),
            })
        })
        .collect();
    let range_problems: Vec<Value> = per_guid
        .iter()
        .filter_map(|(&guid, (_, fields))| {
            guid_range_problem(guid, base_guid).map(|reason| {
                json!({
                    "guid": guid,
                    "reason": reason,
                    "fields": fields.iter().copied().collect::<Vec<_>>(),
                })
            })
        })
        .collect();
    let has_assets = per_guid
        .values()
        .any(|(_, fields)| fields.iter().any(|field| !field.starts_with("Text/")));
    let has_texts = per_guid
        .values()
        .any(|(_, fields)| fields.iter().any(|field| field.starts_with("Text/")));
    let kind = match (has_assets, has_texts) {
        (true, false) => "assets",
        (false, true) => "texts",
        _ => "xml",
    };
    Ok(json!({
        "path": path.display().to_string(),
        "kind": kind,
        "occurrences": occurrences.len(),
        "used_guids": used_guids,
        "duplicates": duplicates,
        "range_problems": range_problems,
    }))
}

pub(super) fn join_json_strings(value: &Value) -> String {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| one_line(item.as_str().unwrap_or("")))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

pub(super) fn print_guid_check_text(value: &Value) {
    let base_guid = value["base_guid"].as_u64().unwrap_or_default();
    let used = &value["used"];
    let mods = value["mods"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let files = value["files"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    println!(
        "guid-check: {} mods folder(s), {} file(s), base {base_guid}",
        mods.len(),
        files.len()
    );
    println!(
        "  used GUIDs: {} (source {}, cache entries {}, reserved {}, docklands +{}, skipped cache lines {})",
        used["total"],
        used["source"].as_str().unwrap_or(""),
        used["cache_entries"],
        used["reserved"],
        used["docklands_guids"],
        used["skipped_cache_lines"]
    );
    for collision in used["collisions"].as_array().into_iter().flatten() {
        println!(
            "    collision: {} <- {}",
            collision["guid"],
            join_json_strings(&collision["sources"])
        );
    }
    for problem in used["range_problems"].as_array().into_iter().flatten() {
        println!(
            "    range: {} ({})",
            problem["guid"],
            problem["reason"].as_str().unwrap_or("")
        );
    }
    for dir in mods {
        println!("  mods: {}", dir["dir"].as_str().unwrap_or(""));
        let check = &dir["guidcheck"];
        println!(
            "    guidcheck: {} mod(s) scanned, {} match(es)",
            check["scanned"],
            check["matches"].as_array().map(Vec::len).unwrap_or(0)
        );
        for entry in check["matches"].as_array().into_iter().flatten() {
            println!(
                "      match: {} in {}",
                entry["guid"],
                one_line(entry["mod_name"].as_str().unwrap_or(""))
            );
        }
        let duplicates = &dir["duplicates"];
        println!(
            "    duplicates: {} mod(s) scanned, {} duplicate(s)",
            duplicates["mods_scanned"], duplicates["duplicate_count"]
        );
        for duplicate in duplicates["duplicate_guids"]
            .as_array()
            .into_iter()
            .flatten()
        {
            println!(
                "      duplicate: {} in {} ({}; first {} {}){}",
                duplicate["guid"],
                one_line(duplicate["mod_name"].as_str().unwrap_or("")),
                duplicate["field"].as_str().unwrap_or(""),
                one_line(duplicate["first_mod"].as_str().unwrap_or("")),
                duplicate["first_field"].as_str().unwrap_or(""),
                if duplicate["same_mod"].as_bool().unwrap_or(false) {
                    " [same mod]"
                } else {
                    ""
                }
            );
        }
        for warning in check["warnings"]
            .as_array()
            .into_iter()
            .flatten()
            .chain(duplicates["warnings"].as_array().into_iter().flatten())
        {
            println!(
                "      warning: {}",
                one_line(warning.as_str().unwrap_or(""))
            );
        }
    }
    for file in files {
        let path = file["path"].as_str().unwrap_or("");
        let kind = file["kind"].as_str().unwrap_or("xml");
        if kind == "cache" {
            println!(
                "  cache: {} — {} entries, {} skipped line(s)",
                path, file["entries"], file["skipped_lines"]
            );
        } else {
            println!(
                "  file: {} ({kind}) — {} occurrences, {} unique GUID(s)",
                path,
                file["occurrences"],
                file["used_guids"].as_array().map(Vec::len).unwrap_or(0)
            );
        }
        for duplicate in file["duplicates"].as_array().into_iter().flatten() {
            println!(
                "    duplicate: {} x{} ({})",
                duplicate["guid"],
                duplicate["count"],
                join_json_strings(&duplicate["fields"])
            );
        }
        for problem in file["range_problems"].as_array().into_iter().flatten() {
            println!(
                "    range: {} ({}) — {}",
                problem["guid"],
                problem["reason"].as_str().unwrap_or(""),
                join_json_strings(&problem["fields"])
            );
        }
    }
}

pub(super) fn slot_value_text(value: &Value) -> String {
    match value.as_str() {
        Some(text) if !text.trim().is_empty() => one_line(text),
        _ => "-".to_owned(),
    }
}

pub(super) fn print_costs_text(value: &Value) {
    let file = value["file"].as_str().unwrap_or("");
    let regions = value["regions"].as_str().unwrap_or("");
    let standalone = &value["standalone"];
    let farm = &value["farm_factory"];
    println!(
        "costs: {file} — regions: {}{}; standalone {}/6 slot(s), farm/factory {} ingredient(s), {} maintenance slot(s)",
        if regions.is_empty() {
            "(none)"
        } else {
            regions
        },
        if value["africa"].as_bool().unwrap_or(false) {
            " [africa]"
        } else {
            ""
        },
        standalone["active_slots"],
        farm["active_ingredients"],
        farm["active_maintenance"]
    );
    let mut any = false;
    for slot in standalone["slots"].as_array().into_iter().flatten() {
        if slot["empty"].as_bool().unwrap_or(true) {
            continue;
        }
        any = true;
        println!(
            "  standalone {}: {} x {}",
            slot["slot"],
            slot_value_text(&slot["ingredient"]),
            slot_value_text(&slot["amount"])
        );
    }
    for slot in farm["ingredients"].as_array().into_iter().flatten() {
        if slot["empty"].as_bool().unwrap_or(true) {
            continue;
        }
        any = true;
        println!(
            "  ingredient {}: {} x {}",
            slot["slot"],
            slot_value_text(&slot["ingredient"]),
            slot_value_text(&slot["amount"])
        );
    }
    for slot in farm["maintenance"].as_array().into_iter().flatten() {
        if slot["empty"].as_bool().unwrap_or(true) {
            continue;
        }
        any = true;
        let inactive = slot["inactive_amount"]
            .as_str()
            .map(|amount| format!(" (inactive {amount})"))
            .unwrap_or_default();
        println!(
            "  maintenance {}: {} x {}{inactive}",
            slot["slot"],
            slot_value_text(&slot["product"]),
            slot_value_text(&slot["amount"])
        );
    }
    if !any {
        println!("  (no cost slots)");
    }
    if let Some(resolved) = value["resolved_template"].as_object() {
        println!(
            "  resolved template: {} (for {:?})",
            resolved.get("path").and_then(Value::as_str).unwrap_or(""),
            resolved.get("input").and_then(Value::as_str).unwrap_or("")
        );
    }
    if let Some(preview) = value["preview"].as_object() {
        println!(
            "preview: {} item(s), {} maintenance written",
            preview
                .get("items_written")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            preview
                .get("maintenance_written")
                .and_then(Value::as_u64)
                .unwrap_or(0)
        );
        for warning in preview
            .get("warnings")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            println!("  warning: {}", one_line(warning.as_str().unwrap_or("")));
        }
        println!(
            "{}",
            preview.get("xml").and_then(Value::as_str).unwrap_or("")
        );
    }
}

pub(super) fn build_menu_layout(app_dir: &Path) -> Result<BuildMenuLayout> {
    if !app_dir.is_dir() {
        bail!("app folder not found: {}", app_dir.display());
    }
    let editor_files = app_dir.join("EditorFiles");
    if !editor_files.is_dir() {
        bail!("EditorFiles folder not found: {}", editor_files.display());
    }
    Ok(BuildMenuLayout::new(
        app_dir.to_path_buf(),
        app_dir.join("mods"),
    ))
}

pub(super) fn chain_mode_name(mode: ChainMode) -> &'static str {
    match mode {
        ChainMode::Binary => "binary",
        ChainMode::Ternary => "ternary",
    }
}

pub(super) fn parse_guid_arg(raw: &str, flag: &str) -> Result<Guid> {
    raw.trim()
        .parse::<Guid>()
        .map_err(|error| anyhow!("invalid {flag} {raw:?}: {error}"))
}

pub(super) fn parse_trigger_mode(raw: &str) -> Result<TriggerMode> {
    let normalized = raw.trim().to_ascii_lowercase().replace('_', "-");
    match normalized.as_str() {
        "always-true" | "alwaystrue" | "always" | "true" => Ok(TriggerMode::AlwaysTrue),
        "population" => Ok(TriggerMode::Population),
        "objects" | "object" => Ok(TriggerMode::Objects),
        "unlock" | "unlocked" => Ok(TriggerMode::Unlock),
        other => {
            bail!("unknown --mode {other:?}; expected always-true, population, objects or unlock")
        }
    }
}

pub(super) fn parse_trigger_target(
    guid: &Option<String>,
    amount: Option<u32>,
    guid_flag: &str,
    amount_flag: &str,
) -> Result<TriggerTarget> {
    match (guid.as_deref(), amount) {
        (None, None) => Ok(TriggerTarget::EMPTY),
        (None, Some(_)) => bail!("{amount_flag} requires {guid_flag}"),
        (Some(raw), amount) => Ok(TriggerTarget::new(
            Some(parse_guid_arg(raw, guid_flag)?),
            amount,
        )),
    }
}

pub(super) fn trigger_mode_name(mode: TriggerMode) -> &'static str {
    match mode {
        TriggerMode::AlwaysTrue | TriggerMode::Unset => "always-true",
        TriggerMode::Population => "population",
        TriggerMode::Objects => "objects",
        TriggerMode::Unlock => "unlock",
    }
}

pub(super) fn trigger_role_name(role: TriggerRole) -> &'static str {
    match role {
        TriggerRole::Unhide => "unhide",
        TriggerRole::Unlock => "unlock",
    }
}

pub(super) fn trigger_kind_name(kind: TriggerOutputKind) -> &'static str {
    match kind {
        TriggerOutputKind::AlwaysTrue => "always_true",
        TriggerOutputKind::Event => "event",
        TriggerOutputKind::Unlocked => "unlocked",
        TriggerOutputKind::Population => "population",
    }
}

pub(super) fn default_app_dir_for(assets: &Path) -> PathBuf {
    assets
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf()
}

/// Absolute, lexically normalised path (`.` / `..` resolved without touching
/// the filesystem).
pub(super) fn absolute_lexical(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut out = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub(super) fn component_eq(a: &OsStr, b: &OsStr) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

pub(super) fn is_within(base: &Path, path: &Path) -> bool {
    let base: Vec<Component<'_>> = base.components().collect();
    let path: Vec<Component<'_>> = path.components().collect();
    base.len() <= path.len()
        && base
            .iter()
            .zip(path.iter())
            .all(|(a, b)| component_eq(a.as_os_str(), b.as_os_str()))
}

/// Refuse an output folder that contains an input file (it would be replaced
/// or overwritten) and refuse any output inside the explicit `--app-dir`
/// input tree (for example the read-only `ModTool_5.5` distribution folder).
pub(super) fn ensure_outside_inputs(
    write_root: &Path,
    inputs: &[&Path],
    app_dir: Option<&Path>,
) -> Result<()> {
    let root = absolute_lexical(write_root);
    for input in inputs {
        let input_abs = absolute_lexical(input);
        if is_within(&root, &input_abs) {
            bail!(
                "refusing to write into the input tree: output {} contains input {}",
                write_root.display(),
                input.display()
            );
        }
    }
    if let Some(app_dir) = app_dir {
        let app_abs = absolute_lexical(app_dir);
        if is_within(&app_abs, &root) {
            bail!(
                "refusing to write into the input app tree: output {} is inside --app-dir {}",
                write_root.display(),
                app_dir.display()
            );
        }
    }
    Ok(())
}

pub(super) fn ensure_target_folder(out: &Path) -> Result<()> {
    if out.exists() && !out.is_dir() {
        bail!("output path exists and is not a folder: {}", out.display());
    }
    Ok(())
}

/// Refuse a non-empty existing output folder unless `--overwrite` was given.
pub(super) fn check_output_dir(dir: &Path, overwrite: bool, what: &str) -> Result<()> {
    if dir.exists() {
        if !dir.is_dir() {
            bail!("{what} path exists and is not a folder: {}", dir.display());
        }
        if !overwrite {
            let mut entries =
                fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))?;
            if entries.next().is_some() {
                bail!(
                    "{what} folder is not empty: {} (pass --overwrite to replace its contents)",
                    dir.display()
                );
            }
        }
    }
    Ok(())
}

pub(super) fn template_source_json(list: &SplitTemplateList, app_dir: &Path) -> Value {
    match list {
        SplitTemplateList::Default => {
            let gui = split_template_filter_path(app_dir);
            let used = app_dir.join("bin").join("used_templates.txt");
            let resolved = if gui.is_file() {
                Some(gui)
            } else if used.is_file() {
                Some(used)
            } else {
                None
            };
            json!({
                "kind": "default",
                "app_dir": app_dir.display().to_string(),
                "file": resolved.map(|path| path.display().to_string()),
            })
        }
        SplitTemplateList::File(path) => {
            json!({"kind": "file", "file": path.display().to_string()})
        }
        SplitTemplateList::Bundled => json!({"kind": "bundled"}),
        SplitTemplateList::Builtin => json!({"kind": "builtin"}),
    }
}

pub(super) fn template_source_text(list: &SplitTemplateList, app_dir: &Path) -> String {
    match list {
        SplitTemplateList::Default => format!(
            "bin/assetsplit.txt (fallback bin/used_templates.txt, then bundled) under {}",
            app_dir.display()
        ),
        SplitTemplateList::File(path) => path.display().to_string(),
        SplitTemplateList::Bundled => "bundled res/used_templates.txt".to_owned(),
        SplitTemplateList::Builtin => "built-in 131-entry list".to_owned(),
    }
}

pub(super) fn resolve_icon_layout(
    app_dir: Option<&Path>,
    editor_files: Option<&Path>,
    modgraphics: Option<&Path>,
) -> Result<IconScanLayout> {
    match (app_dir, editor_files) {
        (Some(app), None) => {
            let mut layout = IconScanLayout::from_app_dir(app);
            if let Some(modgraphics) = modgraphics {
                layout.modgraphics = modgraphics.to_path_buf();
            }
            Ok(layout)
        }
        (app, Some(editor_files)) => {
            let modgraphics = match (modgraphics, app) {
                (Some(path), _) => path.to_path_buf(),
                (None, Some(app)) => app.join("modgraphics"),
                (None, None) => editor_files
                    .parent()
                    .map(|parent| parent.join("modgraphics"))
                    .unwrap_or_else(|| PathBuf::from("modgraphics")),
            };
            Ok(IconScanLayout {
                editor_files: editor_files.to_path_buf(),
                modgraphics,
            })
        }
        (None, None) => bail!("--app-dir or --editor-files is required"),
    }
}

pub(super) fn icon_scan_report_json(report: &IconScanReport) -> Value {
    let source = match &report.source {
        Some(ScanListSource::XmlList(path)) => {
            json!({"kind": "xml_list", "path": path.display().to_string()})
        }
        Some(ScanListSource::Directory) => json!({"kind": "directory"}),
        None => Value::Null,
    };
    json!({
        "folder": report.folder,
        "source": source,
        "entries": report.entries,
        "scanned": report.scanned,
        "rejected_entries": report.rejected_entries,
        "xml_open_failures": report.xml_open_failures,
        "skipped_without_template": report.skipped_without_template,
        "skipped_without_guid": report.skipped_without_guid,
        "production_chain_icons": report.production_chain_icons,
        "regions_updated": report.regions_updated,
        "inputs_updated": report.inputs_updated,
        "outputs_updated": report.outputs_updated,
        "free_area_types_added": report.free_area_types_added,
    })
}

pub(super) fn icon_library_json(library: &IconLibrary) -> Value {
    json!({
        "icons": library
            .icons()
            .map(|(guid, path)| json!({"guid": guid, "path": path.display().to_string()}))
            .collect::<Vec<_>>(),
        "regions": library
            .regions()
            .map(|(guid, region)| json!({"guid": guid, "region": region}))
            .collect::<Vec<_>>(),
        "inputs": library
            .inputs_iter()
            .map(|(guid, inputs)| json!({"guid": guid, "inputs": inputs}))
            .collect::<Vec<_>>(),
        "outputs": library
            .outputs_iter()
            .map(|(product, producers)| json!({"product": product, "producers": producers}))
            .collect::<Vec<_>>(),
        "free_area_types": library.free_area_types(),
    })
}

pub(super) fn mod_entry_json(entry: &ModEntry, base_dir: &Path) -> Value {
    let info: &ModTypeInfo = &entry.info;
    let folder = base_dir.join(&entry.folder_name);
    json!({
        "folder_name": entry.folder_name,
        "origin": info.origin.as_str(),
        "content_type": info.content_type,
        "read_tag": mod_read_tag(&folder),
        "has_assets_xml": info.has_assets_xml,
        "list_icon": list_icon(info).bitmap(),
        "tag": info.tag.as_ref().map(|tag| json!({
            "first_line": tag.first_line,
            "content_type": tag.content_type,
            "line_count": tag.line_count,
        })),
        "modinfo": info.modinfo.as_ref().map(|summary| json!({
            "mod_id": summary.mod_id,
            "version": summary.version,
            "name": summary.name,
            "category": summary.category,
            "creator": summary.creator,
            "anno": summary.anno,
            "strict_valid": summary.strict_valid,
        })),
    })
}

pub(super) fn mod_lists_json(
    lists: &ModManagerLists,
    mods_base: &Path,
    root: Option<&Path>,
) -> Value {
    let list_json = |entries: &Option<Vec<ModEntry>>, base: &Path| -> Value {
        match entries {
            Some(entries) => Value::Array(
                entries
                    .iter()
                    .map(|entry| mod_entry_json(entry, base))
                    .collect(),
            ),
            None => Value::Null,
        }
    };
    json!({
        "active": list_json(&lists.active, mods_base),
        "passive": list_json(&lists.passive, mods_base),
        "source": list_json(&lists.source, root.unwrap_or(mods_base)),
    })
}

pub(super) fn settings_json(settings: &Settings) -> Value {
    // Built imperatively: a single `json!` literal with ~50 keys exceeds the
    // default macro recursion limit.
    let mut map = serde_json::Map::new();
    map.insert("encoding".to_owned(), json!(settings.encoding.name()));
    map.insert(
        "language".to_owned(),
        json!({
            "name": settings.language.gui_name(),
            "suffix": settings.language.suffix(),
            "index": settings.language.index(),
        }),
    );
    map.insert(
        "game_language".to_owned(),
        json!(settings.game_language.as_str()),
    );
    map.insert(
        "game_path".to_owned(),
        json!(settings.game_path.display().to_string()),
    );
    map.insert("editor".to_owned(), json!(settings.editor));
    map.insert("app_mode".to_owned(), json!(settings.app_mode.index()));
    map.insert("window_x".to_owned(), json!(settings.window_x));
    map.insert("window_y".to_owned(), json!(settings.window_y));
    map.insert("base_guid".to_owned(), json!(settings.base_guid));
    map.insert(
        "base_guid_text".to_owned(),
        json!(settings.base_guid_text()),
    );
    map.insert("user_name".to_owned(), json!(settings.user_name));
    map.insert(
        "users".to_owned(),
        Value::Array(
            settings
                .users
                .iter()
                .map(|user| json!({"name": user.name, "base_guid": user.base_guid}))
                .collect(),
        ),
    );
    map.insert("switch_effect".to_owned(), json!(settings.switch_effect));
    map.insert(
        "scan_anno_mod_folder".to_owned(),
        json!(settings.scan_anno_mod_folder),
    );
    map.insert("use_cache".to_owned(), json!(settings.use_cache));
    map.insert(
        "use_global_menu".to_owned(),
        json!(settings.use_global_menu),
    );
    map.insert("item_preview".to_owned(), json!(settings.item_preview));
    map.insert("backup_mods".to_owned(), json!(settings.backup_mods));
    map.insert("auto_install".to_owned(), json!(settings.auto_install));
    map.insert(
        "auto_install_models".to_owned(),
        json!(settings.auto_install_models),
    );
    map.insert(
        "desaturate_value".to_owned(),
        json!(settings.desaturate_value),
    );
    map.insert("manual_guid".to_owned(), json!(settings.manual_guid));
    map.insert("list_font".to_owned(), json!(settings.list_font));
    map.insert(
        "docklands_autosave".to_owned(),
        json!(settings.docklands_autosave),
    );
    map.insert(
        "research_autosave".to_owned(),
        json!(settings.research_autosave),
    );
    map.insert(
        "docklands_bonus".to_owned(),
        json!(settings.docklands_bonus),
    );
    map.insert("use_f_keys".to_owned(), json!(settings.use_f_keys));
    map.insert("research_bonus".to_owned(), json!(settings.research_bonus));
    map.insert(
        "latest_data_file".to_owned(),
        json!(settings.latest_data_file),
    );
    map.insert(
        "hide_unsupported".to_owned(),
        json!(settings.hide_unsupported),
    );
    map.insert("animation".to_owned(), json!(settings.animation));
    map.insert(
        "create_reset_triggers".to_owned(),
        json!(settings.create_reset_triggers),
    );
    map.insert("pck_overwrite".to_owned(), json!(settings.pck_overwrite));
    map.insert(
        "pck_create_info".to_owned(),
        json!(settings.pck_create_info),
    );
    map.insert("modtool_first".to_owned(), json!(settings.modtool_first));
    map.insert("sorter".to_owned(), json!(settings.sort_prefix()));
    map.insert("listview_style".to_owned(), json!(settings.listview_style));
    map.insert(
        "auto_ship_cargo".to_owned(),
        json!(settings.auto_ship_cargo),
    );
    map.insert("debug".to_owned(), json!(settings.debug));
    map.insert("warning_ignore".to_owned(), json!(settings.warning_ignore));
    map.insert("last_product".to_owned(), json!(settings.last_product));
    map.insert("last_farm".to_owned(), json!(settings.last_farm));
    map.insert("last_factory".to_owned(), json!(settings.last_factory));
    map.insert("last_item".to_owned(), json!(settings.last_item));
    map.insert("last_vehicle".to_owned(), json!(settings.last_vehicle));
    map.insert("last_public".to_owned(), json!(settings.last_public));
    map.insert(
        "auto_handle_main_factory".to_owned(),
        json!(settings.auto_handle_main_factory),
    );
    map.insert(
        "xmllint_options".to_owned(),
        json!(settings.xmllint_options),
    );
    map.insert("deep_scan".to_owned(), json!(settings.deep_scan));
    map.insert("intro".to_owned(), json!(settings.intro));
    map.insert("extra_lines".to_owned(), json!(settings.extra_lines));
    map.insert(
        "extra_user_lines".to_owned(),
        json!(settings.extra_user_lines),
    );
    Value::Object(map)
}

/// Resident tier aliases accepted by `features pop-max-res --population`;
/// each index matches [`RESIDENT_POPULATION_FILES`] (`$FRESIDENTS`, 39102):
/// Farmer, Worker, Artisan, Engineer, Investor, Scholar, Jornalero, Obrero,
/// Explorer, Technician, Herder, Elder, Grand Hotel.
pub(super) const POPULATION_ALIASES: [&[&str]; 13] = [
    &["farmer", "bauern", "bauernhaus"],
    &["worker", "arbeiter", "arbeiterhaus"],
    &["artisan", "handwerker", "handwerkerhaus"],
    &["engineer", "ingenieur", "ingenieurshaus"],
    &["investor", "investoren", "investorenhaus"],
    &["scholar", "gelehrter", "gelehrte", "gelehrtenhaus"],
    &["jornalero", "jornalerohaus"],
    &["obrero", "obrerohaus"],
    &["explorer", "entdecker", "entdeckerbehausung"],
    &["technician", "techniker", "technikerbehausung"],
    &["herder", "hirte", "hirtenhaus"],
    &["elder", "aeltester", "aelteste", "aeltestenhaus"],
    &["grandhotel", "hotel"],
];

pub(super) enum PopulationSelection {
    Index { index: usize, method: &'static str },
    File(String),
}

pub(super) fn population_alias_key(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(super) fn resident_file_index(name: &str) -> Option<usize> {
    RESIDENT_POPULATION_FILES
        .iter()
        .position(|file| file.eq_ignore_ascii_case(name.trim()))
}

pub(super) fn population_alias_index(name: &str) -> Option<usize> {
    let key = population_alias_key(name);
    if key.is_empty() {
        return None;
    }
    POPULATION_ALIASES.iter().position(|aliases| {
        aliases
            .iter()
            .any(|alias| population_alias_key(alias) == key)
    })
}

pub(super) fn parse_anno_mods_filter(raw: &str) -> Result<AnnoModsFilter> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "all" => Ok(AnnoModsFilter::All),
        "tagged" => Ok(AnnoModsFilter::WithModToolTag),
        "untagged" => Ok(AnnoModsFilter::WithoutModToolTag),
        _ => bail!("unknown --filter {raw:?}; expected all, tagged or untagged"),
    }
}

pub(super) const fn anno_mods_filter_name(filter: AnnoModsFilter) -> &'static str {
    match filter {
        AnnoModsFilter::All => "all",
        AnnoModsFilter::WithModToolTag => "tagged",
        AnnoModsFilter::WithoutModToolTag => "untagged",
    }
}
