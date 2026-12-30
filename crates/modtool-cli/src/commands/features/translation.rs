//! Translation files.

use super::*;

pub(super) fn translation_create(
    out: &Path,
    app_dir: &Option<PathBuf>,
    seed: &Option<PathBuf>,
    overwrite: bool,
    json: bool,
) -> Result<()> {
    let seed_path = match (seed, app_dir) {
        (Some(seed), _) => seed.clone(),
        (None, Some(app)) => app.join("res").join(LEGACY_TRANSLATION_SEED),
        (None, None) => {
            bail!("--seed <trans_ger.xml> or --app-dir <ModTool folder> is required")
        }
    };
    if !seed_path.is_file() {
        bail!("seed translation file not found: {}", seed_path.display());
    }
    if out.exists() {
        if out.is_dir() {
            bail!("output path is a directory: {}", out.display());
        }
        if !overwrite {
            bail!(
                "output file already exists: {} (pass --overwrite to complete/replace it)",
                out.display()
            );
        }
    }
    ensure_outside_inputs(out, &[seed_path.as_path()], app_dir.as_deref())?;
    let report = create_language_xml(out, &seed_path)
        .with_context(|| format!("cannot create translation file {}", out.display()))?;
    let value = json!({
        "out": out.display().to_string(),
        "seed": seed_path.display().to_string(),
        "created": report.created,
        "added": report.added,
        "already_present": report.already_present,
        "seed_gui_entries": report.seed_gui_entries,
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "translation-create: {} {} ({} entr{} added, {} already present, {} in seed)",
            if report.created {
                "created"
            } else {
                "completed"
            },
            out.display(),
            report.added,
            if report.added == 1 { "y" } else { "ies" },
            report.already_present,
            report.seed_gui_entries
        );
    }
    Ok(())
}

pub(super) fn translation_rows(file: &Path, json: bool) -> Result<()> {
    if !file.is_file() {
        bail!("translation file not found: {}", file.display());
    }
    let translations = GuiTranslations::load(file)
        .with_context(|| format!("cannot load GUI translations {}", file.display()))?;
    let rows = translations.translation_rows();
    let value = json!({
        "file": file.display().to_string(),
        "count": rows.len(),
        "rows": rows
            .iter()
            .map(|(gui, trans)| json!({"gui": gui, "trans": trans}))
            .collect::<Vec<_>>(),
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "translation-rows: {} row(s) in {}",
            rows.len(),
            file.display()
        );
        for (gui, trans) in &rows {
            println!("  {}\t{}", one_line(gui), one_line(trans));
        }
    }
    Ok(())
}

pub(super) fn translation_reset(
    out: &Path,
    seed: &Option<PathBuf>,
    app_dir: &Option<PathBuf>,
    lang: &Option<String>,
    overwrite: bool,
    json: bool,
) -> Result<()> {
    let seed_path = match (seed, app_dir) {
        (Some(seed), _) => seed.clone(),
        (None, Some(app)) => app.join("res").join(LEGACY_TRANSLATION_SEED),
        (None, None) => {
            bail!("--seed <trans_ger.xml> or --app-dir <ModTool folder> is required")
        }
    };
    if !seed_path.is_file() {
        bail!("seed translation file not found: {}", seed_path.display());
    }
    let seed_name = seed_path.file_name().and_then(OsStr::to_str);
    if seed_name != Some(LEGACY_TRANSLATION_SEED) {
        bail!(
            "reset_language_file requires the legacy German seed file name {LEGACY_TRANSLATION_SEED} (got {})",
            seed_path.display()
        );
    }
    let res_dir = seed_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let language = match lang {
        Some(raw) => raw
            .parse::<Language>()
            .map_err(|error| anyhow!("invalid --lang {raw:?}: {error}"))?,
        None => infer_translation_language(out)?,
    };
    if out.exists() {
        if out.is_dir() {
            bail!("output path is a directory: {}", out.display());
        }
        if !overwrite {
            bail!(
                "output file already exists: {} (pass --overwrite to replace it)",
                out.display()
            );
        }
    }
    ensure_outside_inputs(out, &[seed_path.as_path()], app_dir.as_deref())?;
    let existed = out.exists();
    let report = reset_language_file(out, res_dir, language)
        .with_context(|| format!("cannot reset translation file {}", out.display()))?;
    let value = json!({
        "out": out.display().to_string(),
        "seed": seed_path.display().to_string(),
        "language": language.suffix(),
        "language_name": language.gui_name(),
        "replaced_existing": existed,
        "copied_legacy_seed": report.copied_legacy_seed,
        "added": report.added,
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else if report.copied_legacy_seed {
        println!(
            "translation-reset: replaced {} with the legacy German seed copy ({})",
            out.display(),
            seed_path.display()
        );
    } else {
        println!(
            "translation-reset: reset {} ({}, {} seeded GUI entr{})",
            out.display(),
            language.suffix(),
            report.added,
            if report.added == 1 { "y" } else { "ies" }
        );
    }
    Ok(())
}

pub(super) fn translation_refresh(args: &TranslationRefreshArgs) -> Result<()> {
    let TranslationRefreshArgs {
        root,
        app_dir,
        anno_dir,
        game_language,
        texts,
        direct,
        json,
    } = args;
    let game_language = game_language
        .parse::<GameLanguage>()
        .map_err(|error| anyhow!("invalid --game-language {game_language:?}: {error}"))?;
    if let Some(app) = app_dir
        && !app.is_dir()
    {
        bail!("app folder not found: {}", app.display());
    }
    if let Some(anno) = anno_dir
        && !anno.is_dir()
    {
        bail!("Anno folder is not a directory: {}", anno.display());
    }
    let scan_root = if let Some(root) = root {
        root.clone()
    } else if let Some(app) = app_dir {
        app.join("new_mods")
    } else if let Some(anno) = anno_dir {
        anno.join("mods")
    } else {
        bail!(
            "one of --root <dir>, --app-dir <ModTool folder> or --anno-dir <Anno folder> is required"
        );
    };
    if !scan_root.is_dir() {
        bail!("mod folder root not found: {}", scan_root.display());
    }
    // The legacy REFRESHTEXTS runs against an already-loaded game text
    // dictionary; seed it from --texts or <app-dir>/source_xml/texts_<lang>.xml
    // when present, otherwise start empty.
    let default_texts = app_dir
        .as_ref()
        .map(|app| app.join("source_xml").join(game_language.text_file_name()));
    let texts_path = match texts {
        Some(path) => {
            if !path.is_file() {
                bail!("texts file not found: {}", path.display());
            }
            Some(path.clone())
        }
        None => default_texts.filter(|path| path.is_file()),
    };
    let mut dictionary = GameTextDictionary::new();
    if let Some(path) = &texts_path {
        dictionary = GameTextDictionary::from_game_texts_xml(path)
            .with_context(|| format!("cannot load game texts {}", path.display()))?;
    }
    let seeded_entries = dictionary.len();
    let report = refresh_texts(&mut dictionary, &scan_root, &game_language, *direct);
    let value = json!({
        "root": scan_root.display().to_string(),
        "direct": direct,
        "game_language": game_language.as_str(),
        "texts_file": texts_path.as_ref().map(|path| path.display().to_string()),
        "seeded_entries": seeded_entries,
        "dictionary_entries": dictionary.len(),
        "folders_scanned": report.folders_scanned,
        "files_loaded": report.files_loaded,
        "missing_files": report.missing_files,
        "errors": report
            .errors
            .iter()
            .map(|(path, message)| {
                json!({
                    "path": path.display().to_string(),
                    "message": message,
                })
            })
            .collect::<Vec<_>>(),
        "entries_updated": report.entries_updated,
        "replaced_existing": report.replaced_existing,
        "skipped_entries": report.skipped_entries,
        "asset_data_replaced": report.asset_data_replaced,
        "used_guids": &report.used_guids,
    });
    if *json {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!(
            "translation-refresh: {} ({}, {} folder(s) scanned, dictionary {} entr{}{})",
            scan_root.display(),
            game_language.as_str(),
            report.folders_scanned,
            dictionary.len(),
            if dictionary.len() == 1 { "y" } else { "ies" },
            if *direct { ", direct" } else { "" }
        );
        println!(
            "  files: {} loaded, {} missing, {} error(s)",
            report.files_loaded,
            report.missing_files,
            report.errors.len()
        );
        println!(
            "  entries: {} updated, {} replaced existing, {} skipped, {} asset replacement(s)",
            report.entries_updated,
            report.replaced_existing,
            report.skipped_entries,
            report.asset_data_replaced
        );
        println!(
            "  new GUIDs ({}): {}",
            report.used_guids.len(),
            if report.used_guids.is_empty() {
                "-".to_owned()
            } else {
                report.used_guids.join(" ")
            }
        );
        if let Some(texts_path) = &texts_path {
            println!(
                "  seeded from: {} ({} entries)",
                texts_path.display(),
                seeded_entries
            );
        }
        for (path, message) in &report.errors {
            println!("  error: {}: {}", path.display(), one_line(message));
        }
    }
    Ok(())
}
