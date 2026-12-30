//! How many modules of a kind may be built.

use super::*;

fn dockland_node(document: &Document, path: &Path) -> Result<NodeId, DocklandsError> {
    let root = modops_root(document, path)?;
    document
        .descendants_named(root, "Dockland")
        .next()
        .ok_or_else(|| DocklandsError::MissingNode {
            element: "Dockland".to_owned(),
            context: path.display().to_string(),
        })
}

/// Read `ADDMODULES[module][row]` from the Dockland main asset
/// (`UPDATEDOCKLANDS` 69752).
pub(super) fn read_module_limits(
    document: &Document,
    path: &Path,
) -> Result<(ModuleLimits, Vec<String>), DocklandsError> {
    let root = modops_root(document, path)?;
    let dockland = dockland_node(document, path)?;
    let mut limits = ModuleLimits::default();
    let mut warnings = Vec::new();
    for module in 0..MODULE_COUNT {
        let module_name = MODULE_NAMES[module];
        for row in 0..MODULE_EXPORT_LEVELS {
            let quality = ADDITIONAL_LIMIT_QUALITIES[row];
            let amount_path = [
                "AdditionalModuleLimitsPerExportLevel",
                quality,
                "ModuleType",
                module_name,
                "AdditionalAmount",
            ];
            if let Some(node) = document.find_path(dockland, &amount_path) {
                let raw = document
                    .text_content(node)
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                match parse_u32_text(&raw) {
                    Some(value) => limits.values[module][row] = value,
                    None => {
                        warnings.push(format!(
                            "AdditionalModuleLimitsPerExportLevel/{quality}/ModuleType/{module_name}/AdditionalAmount {raw:?} is not an unsigned integer; using 0"
                        ));
                    }
                }
            }
            // Missing branches default to 0, exactly as UPDATEDOCKLANDS set
            // every empty input to 0.
        }
        let base_path = ["ModuleLimits", module_name, "Limit"];
        match document
            .descendants_named(root, "ModuleOwner")
            .next()
            .and_then(|owner| document.find_path(owner, &base_path))
        {
            Some(node) => {
                let raw = document
                    .text_content(node)
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default();
                match parse_u32_text(&raw) {
                    Some(value) => limits.values[module][MODULE_ROWS - 1] = value,
                    None => warnings.push(format!(
                        "ModuleOwner/ModuleLimits/{module_name}/Limit {raw:?} is not an unsigned integer; using 0"
                    )),
                }
            }
            None => warnings.push(format!(
                "ModuleOwner/ModuleLimits/{module_name}/Limit is missing; base limit defaults to 0"
            )),
        }
    }
    Ok((limits, warnings))
}

/// Apply `SAVEDOCKLANDS`' module updates to the Dockland main
/// document. Returns the number of changed/created/removed nodes.
///
/// Existing `<AdditionalAmount>` / `<Limit>` nodes are updated in place even
/// for zero; a missing module branch is created only when a non-zero value is
/// set, so the shipped `601470` does not gain empty Uncommon/Item and
/// Uncommon/Repair branches merely by being saved.
pub(super) fn apply_module_limits(
    document: &mut Document,
    path: &Path,
    limits: &ModuleLimits,
) -> Result<usize, DocklandsError> {
    let root = modops_root(document, path)?;
    let dockland = document
        .descendants_named(root, "Dockland")
        .next()
        .ok_or_else(|| DocklandsError::MissingNode {
            element: "Dockland".to_owned(),
            context: path.display().to_string(),
        })?;
    let mut written = 0usize;
    for module in 0..MODULE_COUNT {
        let module_name = MODULE_NAMES[module];
        for row in 0..MODULE_EXPORT_LEVELS {
            let quality = ADDITIONAL_LIMIT_QUALITIES[row];
            let value = limits.values[module][row];
            let module_path = [
                "AdditionalModuleLimitsPerExportLevel",
                quality,
                "ModuleType",
                module_name,
            ];
            match document.find_path(dockland, &module_path) {
                Some(module_node) => {
                    let (changed, removed) = set_unique_child_text(
                        document,
                        module_node,
                        "AdditionalAmount",
                        &value.to_string(),
                    )
                    .map_err(edit_error)?;
                    if changed {
                        written += 1;
                    }
                    written += removed;
                }
                None if value == 0 => {}
                None => {
                    let module_node =
                        ensure_path(document, dockland, &module_path).map_err(edit_error)?;
                    append_pretty_element(
                        document,
                        module_node,
                        "AdditionalAmount",
                        &value.to_string(),
                    )
                    .map_err(edit_error)?;
                    written += 1;
                }
            }
        }
    }
    let module_owner = document.descendants_named(root, "ModuleOwner").next();
    let any_base_value = (0..MODULE_COUNT).any(|module| limits.values[module][MODULE_ROWS - 1] > 0);
    match module_owner {
        Some(owner) => {
            for module in 0..MODULE_COUNT {
                let module_name = MODULE_NAMES[module];
                let value = limits.values[module][MODULE_ROWS - 1];
                let module_path = ["ModuleLimits", module_name];
                match document.find_path(owner, &module_path) {
                    Some(module_node) => {
                        let (changed, removed) = set_unique_child_text(
                            document,
                            module_node,
                            "Limit",
                            &value.to_string(),
                        )
                        .map_err(edit_error)?;
                        if changed {
                            written += 1;
                        }
                        written += removed;
                    }
                    None if value == 0 => {}
                    None => {
                        let module_node =
                            ensure_path(document, owner, &module_path).map_err(edit_error)?;
                        append_pretty_element(document, module_node, "Limit", &value.to_string())
                            .map_err(edit_error)?;
                        written += 1;
                    }
                }
            }
        }
        None if !any_base_value => {}
        None => {
            return Err(DocklandsError::MissingNode {
                element: "ModuleOwner".to_owned(),
                context: format!("{} (needed for ModuleLimits)", path.display()),
            });
        }
    }
    Ok(written)
}
