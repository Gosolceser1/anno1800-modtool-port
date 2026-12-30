//! `features` command handlers: expose the ported `modtool-features` backends.
//!
//! Full user-facing reference (flags, JSON shapes, examples):
//! `docs/FEATURES_CLI.md`.
//!
//! | Command | Backend (`modtool-features`) | AutoIt source |
//! |---|---|---|
//! | `features split-assets` | `export::{split_assets, SplitAssetsOptions, SplitTemplateList}` + `modtool-anno::legacy_split::LocalSource` | `SPLITASSETS` 68691–68743 / `AssetSplit.exe` |
//! | `features export-templates` | `export::{export_templates, ExportTemplatesOptions}` | `EXPORTTEMPLATES` 68539–68570 |
//! | `features icons-scan` | `icons::{scan_object_io, IconScanLayout}` + `modmanager::CompatibilityList` | `SCANOBJECTIO` 44783–44853 |
//! | `features icons-library` | `icons::{generate_icon_library, AssetLookups, IconLibrary}` | `GENICONLIB` 43150–43177 |
//! | `features mods-list` | `modmanager::{refresh_modman_lists, mod_find, mod_read_tag, sorter, list_icon}` | `REFRESHMODMANLISTS` 64187–64237, `MODFIND` 47774–47787 |
//! | `features settings-show` | `settings::{Settings::load, AppPaths}` | `INILOAD` data (read-only) |
//! | `features history-parse` | `history::{parse_workspace, HISTORY_MAX}` | `CHECKHISTORY` 58472–58609, `$G_HISTORY_MAX` |
//! | `features assets-origin` | `history::{asset_origin, AssetOrigin}` | `ASSETTYPE` 67514–67522, `REFRESHHISTORY` 58610–58627 |
//! | `features buildmenu-using` | `buildmenu::{BuildMenuLayout, menus_using, production_chains_for_building}` | `MENUSUSING` 47590–47623, `GETPRODCHAIN` 47548–47589 |
//! | `features buildmenu-prodchain` | `buildmenu::{get_prodchain_mode, new_prodchain_load, ChainMode}` | `GETPRODCHAINMODE` 75341–75353, `NEWPRODCHAIN_LOAD` 75354–75427 |
//! | `features translation-create` | `translation::{create_language_xml, LEGACY_TRANSLATION_SEED}` | `CREATELANGXML` 74515–74533 |
//! | `features translation-rows` | `translation::GuiTranslations::{load, translation_rows}` | `REFRESHTRANSLIST` 74499–74514 |
//! | `features translation-reset` | `translation::{reset_language_file, Language}` | `GUITRANSLATOR` Reset 74660–74669 |
//! | `features translation-refresh` | `translation::{refresh_texts, RefreshTextsReport, GameLanguage}` | `REFRESHTEXTS` 44653–44668, `DOREFRESH` text pass 44559–44572 |
//! | `features regions-show` | `editors::{RegionDictionary, get_region, get_region_internal, get_region_num, RegionSet}` | `GETREGION` 47265–47273, `GETREGION_INTERNAL` 47290–47305, `GETREGIONNUM` 48245–48263 |
//! | `features pop-max-res` | `editors::{get_max_res, get_max_res_for_population, get_max_res_xml, RESIDENT_POPULATION_FILES}` | `GETMAXRES` 62962–62970, `$FRESIDENTS` 39102 |
//! | `features mods-anno` | `modmanager::{get_anno_mods, anno_mods, AnnoModsFilter}` | `GETANNOMODS` 60219–60234 |
//! | `features guid-scan` | `guid::{scan_double_guids, is_sep_mod, GuidField}` | `SCANDOUBLEGUIDS` 68018–68053, `ISSEPMOD` 63590–63615 |
//! | `features triggers-render` | `triggers::{create_trigger_document, TriggerState, TriggerTarget, TriggerNames}` | `OUTPUTTRIGGERS` 54791–54812, `MODCREATETRIGGER` 54782–54790 |
//! | `features guid-check` | `guid::{guid_check, load_used_guids, GuidCache, scan_double_guids}` + `modtool-mods::GuidRegistry` | `GUIDCHECK` 56219–56237, `GETUSEDGUIDS` 57429–57458, `GETUSEDGUIDSFROMCACHE` 57416–57428 |
//! | `features guid-release-preview` | `guid::{release_unused_guids, ReleaseRoots, load_used_guids}` | `RELEASEUNUSEDGUIDS` 47948–47996, `RELEASEUNUSEDGUIDS_XMLGET` 47921–47947 |
//! | `features costs` | `costs::{FarmFactoryCosts, StandaloneCosts, CostEditor, resolve_default_template, write_modop_costs}` | `XMLGETCOSTSFARMSFACTORIES` 51196–51256, `XML_GET_COSTS` 68856–68880, `CHECKCOSTS` 68826–68855 |
//!
//! Every path is explicit: no game install folders or ModTool directories are
//! guessed. Commands write only to explicit `--out` targets (plus the
//! `icons-scan --out <file>` JSON report), refuse outputs that contain an
//! input or lie inside the explicit `--app-dir` tree, and refuse to replace a
//! non-empty folder or existing file without `--overwrite`. Read-only previews
//! (`triggers-render` without `--out`, `costs --preview`,
//! `guid-release-preview`) never write files.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use modtool_anno::legacy_split::LocalSource;
use modtool_core::asset_xml::Document;
use modtool_core::path::SafeRelativePath;
use modtool_features::buildmenu::{
    BuildMenuLayout, ChainMode, get_prodchain_mode, menus_using, new_prodchain_load,
    production_chains_for_building,
};
use modtool_features::costs::{
    COST_SLOTS, CostEditor, CostWriteOptions, FarmFactoryCosts, MAINTENANCE_SLOTS,
    SPECIAL_INACTIVE_PRODUCT, inactive_amount, resolve_default_template, write_modop_costs,
};
use modtool_features::editors::{
    RESIDENT_POPULATION_FILES, RegionDictionary, RegionSet, get_max_res,
    get_max_res_for_population, get_max_res_xml, get_region, get_region_internal, get_region_num,
};
use modtool_features::export::{
    ExportTemplatesOptions, SplitAssetsOptions, SplitTemplateList, export_templates, split_assets,
    split_template_filter_path,
};
use modtool_features::guid::{
    CACHE_FILE_NAME, GUID_MAX, GUID_MIN, GuidCache, ReleaseRoots, UsedGuidsSource,
    VALID_GUID_MAX_EXCLUSIVE, guid_check, load_used_guids, release_unused_guids, scan_double_guids,
};
use modtool_features::history::{AssetOrigin, HISTORY_MAX, asset_origin, parse_workspace};
use modtool_features::icons::{
    AssetLookups, IconLibrary, IconLibraryLookups, IconScanLayout, IconScanReport, ScanListSource,
    generate_icon_library, icon_category, sanitize_component, scan_object_io,
};
use modtool_features::modmanager::{
    AnnoModsFilter, CompatibilityList, ModEntry, ModManagerLists, ModTypeInfo, anno_mods,
    get_anno_mods, list_icon, mod_find, mod_read_tag, refresh_modman_lists, sorter,
};
use modtool_features::settings::{AppPaths, Settings};
use modtool_features::translation::{
    GameLanguage, GameTextDictionary, GuiTranslations, LEGACY_TRANSLATION_SEED, Language,
    create_language_xml, local_translation_path, refresh_texts, reset_language_file,
};
use modtool_features::triggers::{
    TriggerCreateOptions, TriggerMode, TriggerNames, TriggerOutputKind, TriggerOutputOptions,
    TriggerRole, TriggerState, TriggerTarget, create_trigger_document,
};
use modtool_mods::{Guid, GuidRegistry};
use serde_json::{Value, json};

use crate::cli::{
    FeaturesArgs, FeaturesCommand, ModsAnnoArgs, PopMaxResArgs, RegionsShowArgs, SplitAssetsArgs,
    TranslationRefreshArgs, TriggersRenderArgs,
};
use crate::support::output::{one_line, write_output};

pub(crate) fn run(args: &FeaturesArgs) -> Result<()> {
    match &args.command {
        FeaturesCommand::SplitAssets(args) => {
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
            let report = split_assets(&options)
                .with_context(|| format!("cannot split {}", assets.display()))?;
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
                    "split-assets: {} assets scanned, {} matched, {} extracted ({} base chain), {} dependency base(s), {} fixed",
                    report.summary.assets_scanned,
                    report.summary.assets_matched,
                    report.summary.extracted_top_level,
                    report.summary.extracted_base_asset,
                    report.summary.dependency_bases_extracted,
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
        }
        FeaturesCommand::ExportTemplates {
            templates,
            out,
            texts,
            overwrite,
            dry_run,
            json,
        } => {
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
            check_output_dir(&write_root, *overwrite, "templates output")?;
            if *dry_run {
                let planned = json!({
                    "dry_run": true,
                    "written": false,
                    "templates": templates.display().to_string(),
                    "templates_dir": write_root.display().to_string(),
                    "texts": texts.as_ref().map(|path| path.display().to_string()),
                });
                if *json {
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
                Some(path) => Some(GameTextDictionary::from_game_texts_xml(path).with_context(
                    || format!("cannot load game texts dictionary {}", path.display()),
                )?),
                None => None,
            };
            let options = ExportTemplatesOptions {
                templates_xml: templates.clone(),
                target_dir: out.clone(),
                dictionary: dictionary.as_ref(),
            };
            let report = export_templates(&options)
                .with_context(|| format!("cannot export templates from {}", templates.display()))?;
            if *json {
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
        }
        FeaturesCommand::IconsScan {
            app_dir,
            editor_files,
            modgraphics,
            folders,
            unsupported,
            out,
            overwrite,
            json,
        } => {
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
                Some(path) => CompatibilityList::load(path).with_context(|| {
                    format!("cannot load unsupported GUID list {}", path.display())
                })?,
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
                write_output(out, &bytes, *overwrite)
                    .with_context(|| format!("cannot write {}", out.display()))?;
            }
            if *json {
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
        }
        FeaturesCommand::IconsLibrary {
            app_dir,
            icons,
            t_all,
            scan_folders,
            unsupported,
            texts,
            gui_trans,
            out,
            overwrite,
            dry_run,
            json,
        } => {
            if !scan_folders.is_empty() && app_dir.is_none() {
                bail!("--scan-folder requires --app-dir");
            }
            if app_dir.is_none() && icons.is_empty() {
                bail!(
                    "provide --app-dir (Temp/*.cache + modgraphics) or at least one --icon GUID=PATH"
                );
            }
            let t_all_dir = match (t_all, app_dir) {
                (Some(path), _) => path.clone(),
                (None, Some(app)) => app.join("EditorFiles").join("_tAll"),
                (None, None) => bail!(
                    "--t-all <EditorFiles/_tAll> or --app-dir is required for MODGETTEMPLATE lookups"
                ),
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
                Some(path) => CompatibilityList::load(path).with_context(|| {
                    format!("cannot load unsupported GUID list {}", path.display())
                })?,
                None => CompatibilityList::new(),
            };
            let dictionary = GameTextDictionary::from_game_texts_xml(texts)
                .with_context(|| format!("cannot load game texts {}", texts.display()))?;
            let translations =
                match gui_trans {
                    Some(path) => Some(GuiTranslations::load(path).with_context(|| {
                        format!("cannot load GUI translations {}", path.display())
                    })?),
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

            if *dry_run {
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
                if *json {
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
            check_output_dir(out, *overwrite, "icon library output")?;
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
            if *json {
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
        }
        FeaturesCommand::ModsList {
            anno_dir,
            root,
            mode,
            modtool_first,
            find_guid,
            json,
        } => {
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
                if *json {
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
            if *mode == 3 {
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
            let lists = refresh_modman_lists(&anno_path, root.as_deref(), *mode, *modtool_first);
            let mods_base = anno_path.join("mods");
            let value = json!({
                "mode": mode,
                "modtool_first": modtool_first,
                "sorter": sorter(*modtool_first),
                "anno_dir": anno_dir.as_ref().map(|path| path.display().to_string()),
                "root": root.as_ref().map(|path| path.display().to_string()),
                "lists": mod_lists_json(&lists, &mods_base, root.as_deref()),
            });
            if *json {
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
                            .and_then(|summary| {
                                summary.name.as_deref().or(summary.mod_id.as_deref())
                            })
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
        }
        FeaturesCommand::SettingsShow { app_dir, json } => {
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
            if *json {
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
        }
        FeaturesCommand::HistoryParse {
            file,
            capacity,
            json,
        } => {
            let capacity = capacity.unwrap_or(HISTORY_MAX);
            if capacity == 0 {
                bail!("--capacity must be at least 1");
            }
            if !file.is_file() {
                bail!("workspace file not found: {}", file.display());
            }
            let bytes =
                fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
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
            if *json {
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
        }
        FeaturesCommand::AssetsOrigin {
            guid,
            mod_file,
            json,
        } => {
            let trimmed = guid.trim();
            if trimmed.is_empty() {
                bail!("--guid must not be empty");
            }
            let origin = asset_origin(trimmed, *mod_file);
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
            if *json {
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
        }
        FeaturesCommand::BuildmenuUsing {
            guid,
            app_dir,
            json,
        } => {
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
            if *json {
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
        }
        FeaturesCommand::BuildmenuProdchain {
            guid,
            app_dir,
            json,
        } => {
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
            if *json {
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
        }
        FeaturesCommand::TranslationCreate {
            out,
            app_dir,
            seed,
            overwrite,
            json,
        } => {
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
                if !*overwrite {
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
            if *json {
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
        }
        FeaturesCommand::TranslationRows { file, json } => {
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
            if *json {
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
        }
        FeaturesCommand::GuidScan { root, json } => {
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
            if *json {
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
        }
        FeaturesCommand::TriggersRender(args) => {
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
                TriggerMode::AlwaysTrue => {}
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
            let document = create_trigger_document(
                &mut registry,
                asset_guid,
                &state,
                &options,
                &trigger_names,
            )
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
        }
        FeaturesCommand::GuidCheck {
            paths,
            mods_dirs,
            guids,
            cache,
            docklands_texts,
            base_guid,
            json,
        } => {
            if *base_guid == 0 || *base_guid >= VALID_GUID_MAX_EXCLUSIVE {
                bail!("--base-guid must be in 1..{VALID_GUID_MAX_EXCLUSIVE}, got {base_guid}");
            }
            if paths.is_empty()
                && mods_dirs.is_empty()
                && cache.is_none()
                && docklands_texts.is_none()
            {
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
                *base_guid,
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
                    guid_range_problem(guid, *base_guid)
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
                        let bytes = fs::read(path)
                            .with_context(|| format!("cannot read {}", path.display()))?;
                        let text = String::from_utf8_lossy(&bytes);
                        let (cache, skipped) = GuidCache::parse(&text);
                        let cache_guids: Vec<u32> = cache.iter().collect();
                        let range_problems: Vec<Value> = cache_guids
                            .iter()
                            .filter_map(|&guid| {
                                guid_range_problem(guid, *base_guid).map(|reason| {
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
                        files_json.push(scan_guid_xml_file(path, *base_guid)?);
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
            if *json {
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                print_guid_check_text(&value);
            }
        }
        FeaturesCommand::Costs {
            file,
            resolve,
            templates_dir,
            preview,
            json,
        } => {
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
                    let path = resolve_default_template(raw, dir).map_err(|error| {
                        anyhow!("cannot resolve cost template {raw:?}: {error}")
                    })?;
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
            let bytes =
                fs::read(&target).with_context(|| format!("cannot read {}", target.display()))?;
            let doc = Document::parse_bytes(&bytes)
                .map_err(|error| anyhow!("cannot parse XML {}: {error}", target.display()))?;
            let farm = FarmFactoryCosts::from_document(&doc, COST_SLOTS, MAINTENANCE_SLOTS);
            let mut editor = CostEditor::default();
            editor.load(&target).map_err(|error| {
                anyhow!("cannot load cost data from {}: {error}", target.display())
            })?;
            let standalone = &editor.costs;

            let preview_json = if *preview {
                let mut preview_doc = Document::parse(COST_PREVIEW_DOC)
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
                    let inactive = if slot.product == SPECIAL_INACTIVE_PRODUCT
                        && !slot.amount.trim().is_empty()
                    {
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
            if *json {
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                print_costs_text(&value);
            }
        }
        FeaturesCommand::GuidReleasePreview {
            cache,
            modtool_xml_dir,
            game_mods_dir,
            target_mods_dir,
            target_prefix,
            docklands_texts,
            base_guid,
            json,
        } => {
            if *base_guid == 0 || *base_guid >= VALID_GUID_MAX_EXCLUSIVE {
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
            let previous = load_used_guids(cache, docklands_texts.as_deref(), *base_guid);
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
            if *json {
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                print_guid_release_preview_text(&value);
            }
        }
        FeaturesCommand::TranslationReset {
            out,
            seed,
            app_dir,
            lang,
            overwrite,
            json,
        } => {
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
                if !*overwrite {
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
            if *json {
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
        }
        FeaturesCommand::TranslationRefresh(args) => {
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
        }
        FeaturesCommand::RegionsShow(args) => {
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
                    Some(GuiTranslations::load(path).with_context(|| {
                        format!("cannot load GUI translations {}", path.display())
                    })?)
                }
                None => None,
            };
            let bytes = fs::read(&cache_path)
                .with_context(|| format!("cannot read {}", cache_path.display()))?;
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
        }
        FeaturesCommand::PopMaxRes(args) => {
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
                let bytes = fs::read(xml_path)
                    .with_context(|| format!("cannot read {}", xml_path.display()))?;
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
        }
        FeaturesCommand::ModsAnno(args) => {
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
        }
    }
    Ok(())
}

fn infer_translation_language(out: &Path) -> Result<Language> {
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

fn print_guid_release_preview_text(value: &Value) {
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

const COST_PREVIEW_DOC: &str = "<ModOps><ModOp Type=\"replace\" GUID=\"0\"><Asset><Template>Asset</Template><Values/></Asset></ModOp></ModOps>";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuidFileKind {
    Cache,
    Xml,
}

struct XmlGuidOccurrence {
    value: u32,
    field: &'static str,
}

fn push_guid_mod_dir(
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

fn classify_guid_file(path: &Path) -> Result<GuidFileKind> {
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

fn guid_range_problem(value: u32, base: u32) -> Option<&'static str> {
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

fn parse_decimal_u32(raw: &str) -> Option<u32> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u32>().ok()
}

fn xml_guid_occurrences(doc: &Document) -> Vec<XmlGuidOccurrence> {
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

fn scan_guid_xml_file(path: &Path, base_guid: u32) -> Result<Value> {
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

fn join_json_strings(value: &Value) -> String {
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

fn print_guid_check_text(value: &Value) {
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

fn slot_value_text(value: &Value) -> String {
    match value.as_str() {
        Some(text) if !text.trim().is_empty() => one_line(text),
        _ => "-".to_owned(),
    }
}

fn print_costs_text(value: &Value) {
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

fn build_menu_layout(app_dir: &Path) -> Result<BuildMenuLayout> {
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

fn chain_mode_name(mode: ChainMode) -> &'static str {
    match mode {
        ChainMode::Binary => "binary",
        ChainMode::Ternary => "ternary",
    }
}

fn parse_guid_arg(raw: &str, flag: &str) -> Result<Guid> {
    raw.trim()
        .parse::<Guid>()
        .map_err(|error| anyhow!("invalid {flag} {raw:?}: {error}"))
}

fn parse_trigger_mode(raw: &str) -> Result<TriggerMode> {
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

fn parse_trigger_target(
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

fn trigger_mode_name(mode: TriggerMode) -> &'static str {
    match mode {
        TriggerMode::AlwaysTrue => "always-true",
        TriggerMode::Population => "population",
        TriggerMode::Objects => "objects",
        TriggerMode::Unlock => "unlock",
    }
}

fn trigger_role_name(role: TriggerRole) -> &'static str {
    match role {
        TriggerRole::Unhide => "unhide",
        TriggerRole::Unlock => "unlock",
    }
}

fn trigger_kind_name(kind: TriggerOutputKind) -> &'static str {
    match kind {
        TriggerOutputKind::AlwaysTrue => "always_true",
        TriggerOutputKind::Event => "event",
        TriggerOutputKind::Unlocked => "unlocked",
        TriggerOutputKind::Population => "population",
    }
}

fn default_app_dir_for(assets: &Path) -> PathBuf {
    assets
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf()
}

/// Absolute, lexically normalised path (`.` / `..` resolved without touching
/// the filesystem).
fn absolute_lexical(path: &Path) -> PathBuf {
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

fn component_eq(a: &OsStr, b: &OsStr) -> bool {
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

fn is_within(base: &Path, path: &Path) -> bool {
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
fn ensure_outside_inputs(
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

fn ensure_target_folder(out: &Path) -> Result<()> {
    if out.exists() && !out.is_dir() {
        bail!("output path exists and is not a folder: {}", out.display());
    }
    Ok(())
}

/// Refuse a non-empty existing output folder unless `--overwrite` was given.
fn check_output_dir(dir: &Path, overwrite: bool, what: &str) -> Result<()> {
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

fn template_source_json(list: &SplitTemplateList, app_dir: &Path) -> Value {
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

fn template_source_text(list: &SplitTemplateList, app_dir: &Path) -> String {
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

fn resolve_icon_layout(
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

fn icon_scan_report_json(report: &IconScanReport) -> Value {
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

fn icon_library_json(library: &IconLibrary) -> Value {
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

fn mod_entry_json(entry: &ModEntry, base_dir: &Path) -> Value {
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

fn mod_lists_json(lists: &ModManagerLists, mods_base: &Path, root: Option<&Path>) -> Value {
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

fn settings_json(settings: &Settings) -> Value {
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
const POPULATION_ALIASES: [&[&str]; 13] = [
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

enum PopulationSelection {
    Index { index: usize, method: &'static str },
    File(String),
}

fn population_alias_key(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn resident_file_index(name: &str) -> Option<usize> {
    RESIDENT_POPULATION_FILES
        .iter()
        .position(|file| file.eq_ignore_ascii_case(name.trim()))
}

fn population_alias_index(name: &str) -> Option<usize> {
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

fn parse_anno_mods_filter(raw: &str) -> Result<AnnoModsFilter> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "all" => Ok(AnnoModsFilter::All),
        "tagged" => Ok(AnnoModsFilter::WithModToolTag),
        "untagged" => Ok(AnnoModsFilter::WithoutModToolTag),
        _ => bail!("unknown --filter {raw:?}; expected all, tagged or untagged"),
    }
}

const fn anno_mods_filter_name(filter: AnnoModsFilter) -> &'static str {
    match filter {
        AnnoModsFilter::All => "all",
        AnnoModsFilter::WithModToolTag => "tagged",
        AnnoModsFilter::WithoutModToolTag => "untagged",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexical_path_helpers_normalise_and_detect_containment() {
        let base = absolute_lexical(Path::new("a/b/../c"));
        assert!(base.ends_with("a/c"));
        assert!(is_within(&base, &base.join("out")));
        assert!(is_within(&base, &base));
        assert!(!is_within(&base, &base.with_file_name("other")));
        assert!(!is_within(&base.join("out"), &base));
        let root = absolute_lexical(Path::new("/"));
        assert!(is_within(&root, &base));
    }

    #[test]
    fn outside_inputs_guard_rejects_input_tree_writes() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        fs::create_dir_all(&source).unwrap();
        let input = source.join("assets.xml");
        fs::write(&input, b"<Assets/>").unwrap();
        // Writing a folder that contains the input is refused.
        assert!(ensure_outside_inputs(&source, &[input.as_path()], None).is_err());
        // Writing inside the explicit --app-dir input tree is refused.
        assert!(
            ensure_outside_inputs(&source.join("Assets"), &[input.as_path()], Some(&source))
                .is_err()
        );
        // A sibling output folder is fine.
        assert!(
            ensure_outside_inputs(&temp.path().join("out/Assets"), &[input.as_path()], None)
                .is_ok()
        );
        assert!(
            ensure_outside_inputs(
                &temp.path().join("out/Assets"),
                &[input.as_path()],
                Some(&source)
            )
            .is_ok()
        );
    }
}
