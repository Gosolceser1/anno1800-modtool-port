//! Rebuilds the menu database from the original menus and all mods (UPDATEBUILDMENUS 74393).

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use serde::Serialize;

use super::*;

/// Options of [`update_build_menus_with_progress`] (`UPDATEBUILDMENUS($FOLDER, $ROOTFOLDER,
/// $ONLYPOP)`, 74393–74476).
#[derive(Debug, Clone)]
pub struct UpdateBuildMenusOptions<'a> {
    /// `$FOLDER`: update only this mod folder instead of rebuilding the whole
    /// database from the original snapshot.
    pub folder: Option<&'a str>,
    /// `$ROOTFOLDER`: override the mods root; defaults to [`BuildMenuLayout::mods_root`]
    /// when `use_global_menu` is true and to the target (`new_mods`) folder
    /// otherwise.
    pub root_folder: Option<&'a Path>,
    /// `$ONLYPOP`: skip the build-menu patch phase and only refresh population
    /// data.
    pub only_pop: bool,
    /// `$G_USE_GLOBAL_MENU`: when true, scan the Anno `mods` folder instead of
    /// `new_mods`.
    pub use_global_menu: bool,
    /// `$G_IGNORE_ARR`: mod folder names to skip (case-insensitive).
    pub ignore_mods: &'a [String],
}

impl Default for UpdateBuildMenusOptions<'_> {
    fn default() -> Self {
        Self {
            folder: None,
            root_folder: None,
            only_pop: false,
            use_global_menu: true,
            ignore_mods: &[],
        }
    }
}

/// Report of [`update_build_menus_with_progress`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct UpdateBuildMenusReport {
    /// Working merged build-menu database that was refreshed.
    pub menu_file: PathBuf,
    /// Working population demands database.
    pub demands_file: PathBuf,
    /// Number of candidate mod folders examined.
    pub mods_scanned: usize,
    /// Number of mod folders whose menu ModOps changed the menu database.
    pub menu_patches_applied: usize,
    /// Number of mod folders whose ModOps changed the population database.
    pub population_patches_applied: usize,
    /// Total menu operations applied.
    pub menu_ops_applied: usize,
    /// Total population operations applied.
    pub population_ops_applied: usize,
    /// Operations whose target node was absent from the base database.
    pub ops_skipped_no_match: usize,
    /// Operations unsupported by the in-process patcher.
    pub ops_skipped_unsupported: usize,
    /// Non-fatal diagnostics (missing/unreadable mods, skipped operations, ...).
    pub warnings: Vec<String>,
}

pub(super) fn add_warning(warnings: &mut Vec<String>, message: impl Into<String>) {
    if warnings.len() < 128 {
        warnings.push(message.into());
    }
}

pub(super) fn copy_if_exists(source: &Path, destination: &Path) -> Result<bool, BuildMenuError> {
    if !source.exists() {
        return Ok(false);
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
    }
    let bytes = fs::read(source).map_err(|error| io_error(source, error))?;
    fs::write(destination, bytes).map_err(|error| io_error(destination, error))?;
    Ok(true)
}

pub(super) fn read_text_lossy(path: &Path) -> Result<String, BuildMenuError> {
    let bytes = fs::read(path).map_err(|error| io_error(path, error))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => String::from_utf8_lossy(error.as_bytes()).into_owned(),
    })
}

/// Rebuilds the menu database and the population demands. Calls
/// `progress(index, count, mod)` before every mod; `false` stops and keeps what is
/// done so far.
pub fn update_build_menus_with_progress(
    layout: &BuildMenuLayout,
    options: &UpdateBuildMenusOptions<'_>,
    progress: &mut dyn FnMut(usize, usize, &str) -> bool,
) -> Result<UpdateBuildMenusReport, BuildMenuError> {
    let menu_file = layout.build_menu_path();
    let demands_file = layout.working_demands_path();
    let mut report = UpdateBuildMenusReport {
        menu_file: menu_file.clone(),
        demands_file: demands_file.clone(),
        ..UpdateBuildMenusReport::default()
    };

    let single_folder = options
        .folder
        .map(str::trim)
        .filter(|folder| !folder.is_empty());
    let mut missing_menu = None;
    if single_folder.is_none() {
        let original_demands = layout.demands_original_path();
        if !write_game_demands(&layout.editor_files(), &demands_file)? {
            add_warning(
                &mut report.warnings,
                format!(
                    "original population database {} is missing; population updates skipped",
                    original_demands.display()
                ),
            );
        }
        let original_menu = layout.build_menu_original_path();
        if !copy_if_exists(&original_menu, &menu_file)? {
            missing_menu = Some(BuildMenuError::Missing(format!(
                "original build-menu database {}",
                original_menu.display()
            )));
        }
    }

    let root: PathBuf = match options.root_folder {
        Some(root) => root.to_path_buf(),
        None if options.use_global_menu => layout.mods_root.clone(),
        None => layout.target_dir(),
    };
    let mut candidates: Vec<String> = Vec::new();
    if let Some(folder) = single_folder {
        candidates.push(folder.to_owned());
    } else if root.is_dir() {
        match fs::read_dir(&root) {
            Ok(entries) => {
                let mut names: Vec<String> = entries
                    .filter_map(Result::ok)
                    .filter(modtool_core::files::is_dir)
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .collect();
                modtool_core::files::sort_names_as_windows(&mut names);
                candidates = names;
            }
            Err(error) => add_warning(
                &mut report.warnings,
                format!("cannot scan mods root {}: {error}", root.display()),
            ),
        }
    } else {
        add_warning(
            &mut report.warnings,
            format!("mods root {} does not exist", root.display()),
        );
    }

    let mut menu_doc: Option<Document> = None;
    let mut population_doc: Option<Document> = None;
    let mut population_modified = false;

    for (index, name) in candidates.iter().enumerate() {
        if !progress(index, candidates.len(), name) {
            break;
        }
        report.mods_scanned += 1;
        if name.starts_with('-') || name.starts_with('.') {
            continue;
        }
        if options
            .ignore_mods
            .iter()
            .any(|ignored| ignored.eq_ignore_ascii_case(name))
        {
            continue;
        }
        let asset_path = root.join(name).join(ASSET_RELATIVE_PATH);
        if !asset_path.exists() {
            add_warning(
                &mut report.warnings,
                format!("mod {name}: missing {}", asset_path.display()),
            );
            continue;
        }
        let mod_doc = match parse_document(&asset_path) {
            Ok(doc) => doc,
            Err(error) => {
                add_warning(
                    &mut report.warnings,
                    format!("mod {name}: cannot read {}: {error}", asset_path.display()),
                );
                continue;
            }
        };

        let menu_relevant = has_construction_menu_ops(&mod_doc);
        if missing_menu.is_none() && !options.only_pop && menu_relevant {
            if menu_doc.is_none() {
                if menu_file.exists() {
                    menu_doc = Some(parse_document(&menu_file)?);
                } else {
                    return Err(BuildMenuError::Missing(format!(
                        "working build-menu database {}",
                        menu_file.display()
                    )));
                }
            }
            let doc = menu_doc.as_mut().expect("menu document loaded above");
            let base_guids = collect_asset_guids(doc);
            let patch_report = apply_modops_filtered(
                doc,
                &mod_doc,
                Some(&|mod_doc: &Document, modop: NodeId| {
                    menu_patch_relevant(mod_doc, modop, &base_guids)
                }),
            );
            if patch_report.ops_applied > 0 {
                report.menu_patches_applied += 1;
            }
            report.menu_ops_applied += patch_report.ops_applied;
            report.ops_skipped_no_match += patch_report.ops_skipped_no_match;
            report.ops_skipped_unsupported += patch_report.ops_skipped_unsupported;
            for warning in patch_report.warnings {
                add_warning(
                    &mut report.warnings,
                    format!("mod {name} (menu): {warning}"),
                );
            }
        }

        let population_relevant = has_population_ops(&mod_doc);
        if population_relevant && demands_file.exists() {
            if population_doc.is_none() {
                population_doc = Some(parse_document(&demands_file)?);
            }
            let doc = population_doc
                .as_mut()
                .expect("population document loaded above");
            let base_guids = collect_asset_guids(doc);
            let patch_report = apply_modops_filtered(
                doc,
                &mod_doc,
                Some(&|mod_doc: &Document, modop: NodeId| {
                    population_patch_relevant(mod_doc, modop, &base_guids)
                }),
            );
            if patch_report.ops_applied > 0 {
                population_modified = true;
                report.population_patches_applied += 1;
            }
            report.population_ops_applied += patch_report.ops_applied;
            report.ops_skipped_no_match += patch_report.ops_skipped_no_match;
            report.ops_skipped_unsupported += patch_report.ops_skipped_unsupported;
            for warning in patch_report.warnings {
                add_warning(
                    &mut report.warnings,
                    format!("mod {name} (population): {warning}"),
                );
            }
        }
    }

    // Persist/build-menu file: always trim trailing text after </ModOps>.
    if let Some(doc) = menu_doc {
        let trimmed = trim_modops_close_bytes(&doc.to_bytes());
        if let Some(parent) = menu_file.parent() {
            fs::create_dir_all(parent).map_err(|source| io_error(parent, source))?;
        }
        fs::write(&menu_file, trimmed).map_err(|source| io_error(&menu_file, source))?;
    } else if missing_menu.is_none() && menu_file.exists() {
        let bytes = fs::read(&menu_file).map_err(|source| io_error(&menu_file, source))?;
        let trimmed = trim_modops_close_bytes(&bytes);
        if trimmed != bytes {
            fs::write(&menu_file, trimmed).map_err(|source| io_error(&menu_file, source))?;
        }
    }
    if let Some(doc) = population_doc
        && population_modified
    {
        write_document(&demands_file, &doc)?;
    }
    if let Some(error) = missing_menu {
        return Err(error);
    }
    Ok(report)
}
