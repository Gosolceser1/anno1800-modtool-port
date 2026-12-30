//! Writing the mod: SAVERESEARCH.

use super::*;

/// Result of [`save_research_data`] / [`ResearchEditor::save_research`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveReport {
    /// Working directory written.
    pub work_dir: PathBuf,
    /// `ResearchFeature` asset updated.
    pub feature_file: PathBuf,
    /// Research Center asset updated, when present.
    pub center_file: Option<PathBuf>,
    /// Godlike assets updated.
    pub updated_godlike_files: Vec<PathBuf>,
    /// `ProgressBalancing` assets updated or cleared.
    pub updated_balance_files: Vec<PathBuf>,
    /// Number of workforce fields written into the feature asset.
    pub fields_written: usize,
    /// Generated trigger file, when trigger persistence is enabled.
    pub trigger_file: Option<PathBuf>,
    /// Non-fatal problems.
    pub warnings: Vec<String>,
}

/// Write (or delete) `ProgressBalancing/AbsoluteLimit` in one balance asset.
///
/// * Positive values are written as given (AutoIt wrote the raw text).
/// * A non-positive value explicitly entered by the user
///   ([`CraftingCost::max_points_cost_cleared`]) removes every `AbsoluteLimit`
///   node. This is the documented fix for the legacy code, which left the
///   previous limit in place.
/// * An untouched empty value leaves the balancing asset completely alone,
///   preserving the legacy behavior (important when `SAVERESEARCH` forces a
///   different `CraftingCostBalancing` asset, which may carry its own limit).
///
/// Returns `true` when the file content changed and was saved.
fn update_absolute_limit(
    layout: &ResearchLayout,
    balancing_guid: &str,
    limit: &str,
    cleared: bool,
    report: &mut SaveReport,
) -> Result<(), ResearchError> {
    let guid = balancing_guid.trim();
    if guid.is_empty() {
        return Ok(());
    }
    let write_value = autoit_int(limit) > 0;
    if !write_value && !cleared {
        return Ok(());
    }
    let Some(path) = find_balance_file(layout, guid)? else {
        report.warnings.push(format!(
            "ProgressBalancing asset for GUID {guid} not found; limit {limit:?} not saved"
        ));
        return Ok(());
    };
    let mut document = read_document(&path)?;
    let parents = xpath_nodes(&document, "//ProgressBalancing")?;
    if parents.is_empty() {
        report.warnings.push(format!(
            "ProgressBalancing element missing in {}",
            path.display()
        ));
        return Ok(());
    }
    let had_limit = !xpath_nodes(&document, "//ProgressBalancing/AbsoluteLimit")?.is_empty();
    xml_delete_nodes(&mut document, "//ProgressBalancing/AbsoluteLimit")?;
    if write_value {
        for parent in parents {
            let node = document.new_element("AbsoluteLimit")?;
            document.set_text_content(node, limit.trim())?;
            document.append_child(parent, node)?;
        }
    }
    if write_value || had_limit {
        write_modops(&path, &document.to_string())?;
        report.updated_balance_files.push(path);
    }
    Ok(())
}

fn replace_feature_quality_fields(
    document: &mut Document,
    quality: Quality,
    cost: &CraftingCost,
) -> Result<usize, ResearchError> {
    let name = quality.config_name();
    let parent_xpath = format!("//ItemCraftingConfig/{name}");
    let parents = xpath_nodes(document, &parent_xpath)?;
    if parents.is_empty() {
        return Ok(0);
    }
    let values: [(&str, String); 4] = [
        ("MinimumWorkforceAmount", cost.min_workforce.clone()),
        ("MinimumWorkforceTime", cost.min_time.millis().to_string()),
        ("MaximumWorkforceAmount", cost.max_workforce.clone()),
        ("MaximumWorkforceTime", cost.max_time.millis().to_string()),
    ];
    let mut written = 0usize;
    for (field, value) in values {
        let field_xpath = format!("{parent_xpath}/{field}");
        xml_delete_nodes(document, &field_xpath)?;
        for parent in &parents {
            let node = document.new_element(field)?;
            if !value.is_empty() {
                document.set_text_content(node, &value)?;
            }
            document.append_child(*parent, node)?;
        }
        written += 1;
    }
    Ok(written)
}

fn update_godlike_asset(
    layout: &ResearchLayout,
    data: &mut ResearchData,
    index: usize,
    report: &mut SaveReport,
) -> Result<(), ResearchError> {
    let guid = data.godlikes[index].guid.clone();
    let static_balance = GODLIKE_BALANCE_GUIDS
        .get(index)
        .copied()
        .unwrap_or_default()
        .to_owned();
    let cost = &mut data.godlikes[index].cost;
    // SAVERESEARCH wrote GODLIKEBALANCEGUIDS[$Q] unconditionally; keep the
    // in-memory row in sync with that forced value.
    cost.balancing_guid = static_balance.clone();
    if let Some(path) = find_godlike_file(layout, &guid)? {
        let mut document = read_document(&path)?;
        let godlike_parents = xpath_nodes(&document, "//Godlike")?;
        let crafting_parents = xpath_nodes(&document, "//CraftingConfig")?;
        if godlike_parents.is_empty() || crafting_parents.is_empty() {
            report.warnings.push(format!(
                "Godlike asset {guid} lacks Godlike/CraftingConfig; not updated"
            ));
        } else {
            xml_delete_nodes(&mut document, "//Godlike/CraftingCostBalancing")?;
            for parent in godlike_parents {
                let node = document.new_element("CraftingCostBalancing")?;
                document.set_text_content(node, &static_balance)?;
                document.append_child(parent, node)?;
            }
            let values: [(&str, String); 4] = [
                ("MinimumWorkforceAmount", cost.min_workforce.clone()),
                ("MinimumWorkforceTime", cost.min_time.millis().to_string()),
                ("MaximumWorkforceAmount", cost.max_workforce.clone()),
                ("MaximumWorkforceTime", cost.max_time.millis().to_string()),
            ];
            for (field, value) in values {
                xml_delete_nodes(&mut document, &format!("//CraftingConfig/{field}"))?;
                for parent in &crafting_parents {
                    let node = document.new_element(field)?;
                    if !value.is_empty() {
                        document.set_text_content(node, &value)?;
                    }
                    document.append_child(*parent, node)?;
                }
            }
            write_modops(&path, &document.to_string())?;
            report.updated_godlike_files.push(path);
        }
    } else {
        report.warnings.push(format!(
            "Godlike asset for GUID {guid} not found; not updated"
        ));
    }
    update_absolute_limit(
        layout,
        &static_balance,
        &cost.max_points_cost,
        cost.max_points_cost_cleared,
        report,
    )
}

/// `SAVERESEARCH` (source 70246–70331): write the workforce configuration into
/// the working ResearchFeature, Godlike, ProgressBalancing and Research Center
/// assets.
///
/// The trigger half of the original (`MODCREATETRIGGER` +
/// `SAVETRIGGERS("118940", 1)`) is performed by
/// [`ResearchEditor::save_research`]; this function handles all research data
/// files. It uses the pretty serializer for every rewritten file (the original
/// ran `BEAUTIFYXML` on the feature, Godlike and limit files and saved the
/// center/feature files through MSXML).
pub fn save_research_data(
    layout: &ResearchLayout,
    data: &mut ResearchData,
) -> Result<SaveReport, ResearchError> {
    layout.validate_work_dir()?;
    fs::create_dir_all(layout.work_dir()).map_err(|source| io_error(layout.work_dir(), source))?;
    let mut report = SaveReport {
        work_dir: layout.work_dir().to_path_buf(),
        ..SaveReport::default()
    };
    let feature_file = find_research_feature_file(layout)?
        .ok_or_else(|| ResearchError::MissingFile(layout.work_dir().join(RESEARCH_FEATURE_FILE)))?;
    report.feature_file = feature_file.clone();

    // 1. Research Center maintenance item.
    if let Some(center_file) = find_research_center_file(layout)? {
        let mut document = read_document(&center_file)?;
        let maintenance_parents = xpath_nodes(&document, "//Maintenance")?;
        if maintenance_parents.is_empty() {
            report.warnings.push(format!(
                "Maintenance element missing in {}; crafting workforce maintenance not written",
                center_file.display()
            ));
        } else {
            xml_delete_nodes(&mut document, "//Maintenance/Maintenances")?;
            for parent in maintenance_parents {
                let maintenances = document.new_element("Maintenances")?;
                let item = document.new_element("Item")?;
                let product = document.new_element("Product")?;
                if !data.item_crafting_workforce.is_empty() {
                    document.set_text_content(product, &data.item_crafting_workforce)?;
                }
                document.append_child(item, product)?;
                document.append_child(maintenances, item)?;
                document.append_child(parent, maintenances)?;
            }
            write_modops(&center_file, &document.to_string())?;
            report.center_file = Some(center_file);
        }
    } else {
        report.warnings.push(format!(
            "Research Center asset missing in {}",
            layout.work_dir().display()
        ));
    }

    // 2. ResearchFeature ItemCraftingConfig per quality.
    let mut feature = read_document(&feature_file)?;
    for quality in Quality::ALL {
        let cost = data.quality(quality).clone();
        let written = replace_feature_quality_fields(&mut feature, quality, &cost)?;
        if written == 0 {
            report.warnings.push(format!(
                "ItemCraftingConfig/{} missing in {}; quality not updated",
                quality.config_name(),
                feature_file.display()
            ));
        } else {
            report.fields_written += written;
        }
    }
    write_modops(&feature_file, &feature.to_string())?;

    // 3. Quality limits (ResearchCostConfig -> ProgressBalancing/AbsoluteLimit).
    for quality in Quality::ALL {
        let (balancing, limit, cleared) = {
            let cost = data.quality(quality);
            (
                cost.balancing_guid.clone(),
                cost.max_points_cost.clone(),
                cost.max_points_cost_cleared,
            )
        };
        update_absolute_limit(layout, &balancing, &limit, cleared, &mut report)?;
    }

    // 4. Each Godlike item and its forced balancing asset.
    for index in 0..data.godlikes.len() {
        update_godlike_asset(layout, data, index, &mut report)?;
    }
    Ok(report)
}
