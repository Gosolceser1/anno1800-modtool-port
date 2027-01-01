//! Reading the data: RESTORERESEARCH and UPDATERESEARCH.

use super::*;
use crate::object_files::newest;

/// Result of [`restore_research`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestoreReport {
    /// `$FORCE` used.
    pub force: bool,
    /// Directory that was restored into.
    pub work_dir: PathBuf,
    /// `EditorFiles/Godlike*` directory used.
    pub source_dir: PathBuf,
    /// XML files copied (absolute destination paths).
    pub copied_files: Vec<PathBuf>,
    /// Files skipped because they already existed and `force` was false.
    pub skipped_existing: Vec<PathBuf>,
    /// Non-fatal problems (missing source directories/files).
    pub warnings: Vec<String>,
}

fn copy_xml_dir(
    source_dir: &Path,
    destination_dir: &Path,
    force: bool,
    report: &mut RestoreReport,
) -> Result<(), ResearchError> {
    if !source_dir.is_dir() {
        report.warnings.push(format!(
            "source directory not found: {}",
            source_dir.display()
        ));
        return Ok(());
    }
    fs::create_dir_all(destination_dir).map_err(|source| io_error(destination_dir, source))?;
    let mut files: Vec<PathBuf> = fs::read_dir(source_dir)
        .map_err(|source| io_error(source_dir, source))?
        .filter_map(Result::ok)
        .filter(modtool_core::files::is_file)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
        })
        .collect();
    files.sort_by_cached_key(|path| {
        modtool_core::files::windows_order_key(
            &path.file_name().unwrap_or_default().to_string_lossy(),
        )
    });
    for file in files {
        let Some(name) = file.file_name() else {
            continue;
        };
        let destination = destination_dir.join(name);
        if destination.exists() && !force {
            report.skipped_existing.push(destination);
            continue;
        }
        fs::copy(&file, &destination).map_err(|source| io_error(&destination, source))?;
        report.copied_files.push(destination);
    }
    Ok(())
}

/// `RESTORERESEARCH($FORCE = 1)` (source 69928–69942): repopulate the working
/// directory from the bundled editor files.
///
/// * `force == true` removes the working directory first (like `DirRemove(...,
///   1)`), then copies `Godlike`/`GodlikeBonus/*.xml`,
///   `ProgressBalancing/*.xml`, `ResearchFeature/*.xml` and
///   `ResearchFeature/data/`.
/// * `force == false` keeps existing files (the legacy `FileCopy` overwrite
///   flag `0`); the `data/` tree is always merged/overwritten (`DirCopy(...,
///   1)` semantics).
///
/// The trigger defaults set by the AutoIt function are returned by
/// [`default_research_trigger_state`] and applied by
/// [`ResearchEditor::restore`]; this function is pure file IO.
pub fn restore_research(
    layout: &ResearchLayout,
    bonus_mods: bool,
    force: bool,
) -> Result<RestoreReport, ResearchError> {
    layout.validate_work_dir()?;
    // The working files go only when there is something to replace them with.
    // The original empties the folder first (69929) and then copies nothing.
    let shipped = get_research_source_file(layout, bonus_mods);
    if force && !shipped.is_dir() {
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        return Err(io_error(&shipped, missing));
    }
    if force && layout.work_dir().exists() {
        fs::remove_dir_all(layout.work_dir())
            .map_err(|source| io_error(layout.work_dir(), source))?;
    }
    fs::create_dir_all(layout.work_dir()).map_err(|source| io_error(layout.work_dir(), source))?;

    let source_dir = get_research_source_file(layout, bonus_mods);
    let mut report = RestoreReport {
        force,
        work_dir: layout.work_dir().to_path_buf(),
        source_dir: source_dir.clone(),
        ..RestoreReport::default()
    };
    copy_xml_dir(&source_dir, layout.work_dir(), force, &mut report)?;
    copy_xml_dir(
        &layout.editor_files().join("ProgressBalancing"),
        layout.work_dir(),
        force,
        &mut report,
    )?;
    let research_feature = layout.editor_files().join("ResearchFeature");
    copy_xml_dir(&research_feature, layout.work_dir(), force, &mut report)?;

    let data_source = research_feature.join("data");
    if data_source.is_dir() {
        let data_destination = layout.work_dir().join("data");
        let copied =
            modtool_tools::common::copy_tree(&data_source, &data_destination, false, true)?;
        report.warnings.extend(copied.warnings);
    } else {
        report.warnings.push(format!(
            "ResearchFeature/data not found: {}",
            data_source.display()
        ));
    }
    let center = layout.work_dir().join(RESEARCH_CENTER_FILE);
    if report.copied_files.contains(&center) {
        let shipped = source_dir.join(RESEARCH_CENTER_FILE);
        let source = newest(layout.editor_files(), RESEARCH_CENTER_GUID, &shipped);
        fs::copy(&source, &center).map_err(|error| io_error(&source, error))?;
    }
    prepare_godlike_balance_copies(layout)?;
    Ok(report)
}

/// Gives every unmodified working copy `17000090xx` the `ProgressBalancing`
/// values of the balancing asset that its Godlike object of the game uses.
/// `SAVERESEARCH` (AutoIt 70296-70326) forces those copies by index; today
/// 125340 (129525) would otherwise get the curve of 126888. A copy that differs
/// from the shipped file (for example a mod that was opened) stays as it is.
pub fn prepare_godlike_balance_copies(layout: &ResearchLayout) -> Result<(), ResearchError> {
    for (index, guid) in GODLIKE_GUIDS.iter().enumerate() {
        let Some(godlike_path) = find_godlike_file(layout, guid)? else {
            continue;
        };
        let godlike = read_document(&godlike_path)?;
        let Some(balance) = xml_select_value(&godlike, "//Godlike/CraftingCostBalancing")? else {
            continue;
        };
        let balance = balance.trim();
        let Some(target_guid) = GODLIKE_BALANCE_GUIDS.get(index) else {
            continue;
        };
        if balance.is_empty() || balance == *target_guid {
            continue;
        }
        let Some(target_path) = find_balance_file(layout, target_guid)? else {
            continue;
        };
        let Some(name) = target_path.file_name() else {
            continue;
        };
        let shipped = layout.editor_files().join("ProgressBalancing").join(name);
        if !shipped.is_file() {
            continue;
        }
        let target_bytes =
            fs::read(&target_path).map_err(|source| io_error(&target_path, source))?;
        let shipped_bytes = fs::read(&shipped).map_err(|source| io_error(&shipped, source))?;
        if target_bytes != shipped_bytes {
            continue;
        }
        let Some(source_path) = find_balance_file(layout, balance)? else {
            continue;
        };
        if source_path == target_path {
            continue;
        }
        let source = read_document(&source_path)?;
        let Some(source_node) = source
            .descendants_named(source.root(), "ProgressBalancing")
            .next()
        else {
            continue;
        };
        let mut target = read_document(&target_path)?;
        let Some(target_node) = target
            .descendants_named(target.root(), "ProgressBalancing")
            .next()
        else {
            continue;
        };
        let Some(parent) = target.parent(target_node) else {
            continue;
        };
        let Some(imported) = modtool_tools::common::import_node(&mut target, &source, source_node)?
        else {
            continue;
        };
        target.insert_before(parent, target_node, imported)?;
        target.remove(target_node)?;
        write_modops(&target_path, &target.to_string())?;
    }
    Ok(())
}

/// Result of [`update_research_state`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateReport {
    /// Working directory read.
    pub work_dir: PathBuf,
    /// `ResearchFeature` asset used.
    pub feature_file: PathBuf,
    /// Research Center asset, when present.
    pub center_file: Option<PathBuf>,
    /// Trigger file read, when present.
    pub trigger_file: Option<PathBuf>,
    /// `true` when UPDATERESEARCH had to call RESTORERESEARCH first because the
    /// feature file was missing.
    pub restored: bool,
    /// Godlike item assets found and loaded.
    pub loaded_godlikes: Vec<String>,
    /// Godlike item GUIDs whose asset file is missing.
    pub missing_godlikes: Vec<String>,
    /// Non-fatal problems (missing files/elements, trigger parse errors).
    pub warnings: Vec<String>,
}

fn apply_limit_from_balance_file(
    layout: &ResearchLayout,
    cost: &mut CraftingCost,
    balancing_guid: &str,
    warnings: &mut Vec<String>,
) -> Result<(), ResearchError> {
    cost.balancing_guid = balancing_guid.to_owned();
    cost.max_points_cost.clear();
    if balancing_guid.trim().is_empty() {
        return Ok(());
    }
    match find_balance_file(layout, balancing_guid)? {
        Some(path) => {
            let document = read_document(&path)?;
            cost.max_points_cost = absolute_limit_value(&document)?.unwrap_or_default();
        }
        None => warnings.push(format!(
            "ProgressBalancing asset for GUID {balancing_guid} not found in {}",
            layout.work_dir().display()
        )),
    }
    Ok(())
}

/// `UPDATERESEARCH($VERBOSE = 0)` (source 70332–70431): read the working XML
/// files into `data`.
///
/// If the `ResearchFeature` asset is missing, `RESTORERESEARCH()` is executed
/// first (with the current bonus flag), exactly like the original.
///
/// Unlike the original, a missing Godlike asset clears that row and a missing
/// `ResearchCostConfig` clears the stale balancing GUID and limit; both cases
/// are recorded in [`UpdateReport::warnings`].
pub fn update_research_state(
    layout: &ResearchLayout,
    bonus_mods: bool,
    data: &mut ResearchData,
) -> Result<UpdateReport, ResearchError> {
    let mut report = UpdateReport {
        work_dir: layout.work_dir().to_path_buf(),
        ..UpdateReport::default()
    };
    let feature_file = match find_research_feature_file(layout)? {
        Some(file) => file,
        None => {
            restore_research(layout, bonus_mods, true)?;
            report.restored = true;
            report
                .warnings
                .push("ResearchFeature asset was missing; working set restored".to_owned());
            find_research_feature_file(layout)?.ok_or_else(|| {
                ResearchError::MissingFile(layout.work_dir().join(RESEARCH_FEATURE_FILE))
            })?
        }
    };
    report.feature_file = feature_file.clone();

    let feature = read_document(&feature_file)?;
    if let Some(value) = xml_select_value(&feature, "//ResearchFeature/ResearchPopulation")? {
        data.research_population = value;
    }
    if let Some(value) = xml_select_value(&feature, "//ResearchFeature/ItemCraftingWorkforce")? {
        data.item_crafting_workforce = value;
    }

    for quality in Quality::ALL {
        let name = quality.as_str();
        let cost = data.quality_mut(quality);
        let min_amount = xml_select_value(
            &feature,
            &format!("//ItemCraftingConfig/{name}/MinimumWorkforceAmount"),
        )?;
        if let Some(value) = min_amount {
            cost.min_workforce = value;
        }
        let min_time = xml_select_value(
            &feature,
            &format!("//ItemCraftingConfig/{name}/MinimumWorkforceTime"),
        )?;
        if let Some(value) = min_time {
            cost.min_time = TimeValue::from_millis(xml_millis(&value));
        }
        let max_amount = xml_select_value(
            &feature,
            &format!("//ItemCraftingConfig/{name}/MaximumWorkforceAmount"),
        )?;
        if let Some(value) = max_amount {
            cost.max_workforce = value;
        }
        let max_time = xml_select_value(
            &feature,
            &format!("//ItemCraftingConfig/{name}/MaximumWorkforceTime"),
        )?;
        if let Some(value) = max_time {
            cost.max_time = TimeValue::from_millis(xml_millis(&value));
        }
        let research_cost = xml_select_value(
            &feature,
            &format!("//ItemCraftingConfig/{name}/ResearchCostConfig"),
        )?;
        match research_cost {
            Some(guid) => {
                cost.max_points_cost_cleared = false;
                apply_limit_from_balance_file(layout, cost, guid.trim(), &mut report.warnings)?
            }
            None => {
                // Fix: do not keep a balancing GUID/limit from a previous load.
                cost.balancing_guid.clear();
                cost.max_points_cost.clear();
                cost.max_points_cost_cleared = false;
                report.warnings.push(format!(
                    "ResearchCostConfig missing for quality {name} in {}",
                    feature_file.display()
                ));
            }
        }
    }

    for index in 0..data.godlikes.len() {
        let guid = data.godlikes[index].guid.clone();
        let Some(path) = find_godlike_file(layout, &guid)? else {
            // Fix: clear the row instead of silently keeping stale values.
            let static_balance = GODLIKE_BALANCE_GUIDS.get(index).copied().unwrap_or("");
            data.godlikes[index] = GodlikeCost::new(&guid, static_balance);
            report.missing_godlikes.push(guid.clone());
            report
                .warnings
                .push(format!("Godlike asset for GUID {guid} not found"));
            continue;
        };
        report.loaded_godlikes.push(guid.clone());
        let document = read_document(&path)?;
        let cost = &mut data.godlikes[index].cost;
        cost.max_points_cost_cleared = false;
        if let Some(value) = xml_select_value(&document, "//CraftingConfig/MinimumWorkforceAmount")?
        {
            cost.min_workforce = value;
        }
        if let Some(value) = xml_select_value(&document, "//CraftingConfig/MinimumWorkforceTime")? {
            cost.min_time = TimeValue::from_millis(xml_millis(&value));
        }
        if let Some(value) = xml_select_value(&document, "//CraftingConfig/MaximumWorkforceAmount")?
        {
            cost.max_workforce = value;
        }
        if let Some(value) = xml_select_value(&document, "//CraftingConfig/MaximumWorkforceTime")? {
            cost.max_time = TimeValue::from_millis(xml_millis(&value));
        }
        if let Some(guid) = xml_select_value(&document, "//Godlike/CraftingCostBalancing")? {
            apply_limit_from_balance_file(layout, cost, guid.trim(), &mut report.warnings)?;
        } else {
            report.warnings.push(format!(
                "CraftingCostBalancing missing in Godlike asset {guid}"
            ));
        }
    }

    let trigger_file = layout.work_dir().join(RESEARCH_TRIGGER_FILE);
    if trigger_file.is_file() {
        match read_trigger_state_file(&trigger_file) {
            Ok(parsed) => {
                parsed.apply_to(&mut data.trigger_state);
                report.trigger_file = Some(trigger_file);
            }
            Err(error) => report.warnings.push(format!(
                "could not read trigger file {}: {error}",
                trigger_file.display()
            )),
        }
    }
    report.center_file = find_research_center_file(layout)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_xml_dir_lists_files_in_windows_order() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let destination = temp.path().join("destination");
        fs::create_dir_all(&source).unwrap();
        for name in ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"] {
            fs::write(source.join(format!("{name}.xml")), "<ModOps/>").unwrap();
        }
        let mut report = RestoreReport::default();
        copy_xml_dir(&source, &destination, true, &mut report).unwrap();
        let copied: Vec<String> = report
            .copied_files
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            copied,
            [
                "-m.xml", "1.xml", "a.xml", "B1.xml", "b10.xml", "b9.xml", "k.xml", "_u.xml"
            ]
        );
    }
}
