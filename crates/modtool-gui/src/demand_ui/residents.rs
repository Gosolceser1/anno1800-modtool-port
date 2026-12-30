//! How many residents a building holds (`RESIDENTSMAX` 50272).

use super::*;

/// Index of a population GUID in `$POPPOPULATIONGUIDS` (0..13).
pub fn population_index(population_guid: &str) -> Option<usize> {
    let wanted = population_guid.trim();
    POPULATION_GUIDS.iter().position(|guid| *guid == wanted)
}

/// Working building XML path for a population GUID
/// (`Temp/Population/<building file>`).
pub fn population_building_path(layout: &DemandLayout, population_guid: &str) -> Option<PathBuf> {
    let index = population_index(population_guid)?;
    Some(layout.working_building_path(POPULATION_BUILDING_FILENAMES[index]))
}

fn find_resident_max(doc: &Document) -> Option<NodeId> {
    let modop = elements_including_root(doc, "ModOp").next();
    match modop {
        Some(modop) => doc.child(modop, "ResidentMax"),
        None => doc
            .root_element()
            .and_then(|root| doc.child(root, "ResidentMax")),
    }
}

/// `RESIDENTSMAX($POPGUID)` read part (50272–50297): reads
/// `//ModOp/ResidentMax` from `Temp/Population/<building file>` and returns
/// `Int(value)`; `0` when the population is unknown, the building file is
/// missing/unreadable or has no `ResidentMax`.
pub fn residents_max(layout: &DemandLayout, population_guid: &str) -> i64 {
    let Some(index) = population_index(population_guid) else {
        return 0;
    };
    let path = layout.working_building_path(POPULATION_BUILDING_FILENAMES[index]);
    let Ok(bytes) = fs::read(&path) else {
        return 0;
    };
    let Ok(doc) = Document::parse_bytes(&bytes) else {
        return 0;
    };
    let Some(node) = find_resident_max(&doc) else {
        return 0;
    };
    trimmed_text(&doc, node)
        .map(|value| autoit_int(&value))
        .unwrap_or(0)
}

/// `RESIDENTSMAX($POPGUID, $SET)` write part (50290–50294): replaces the
/// text of `//ModOp/ResidentMax` in `Temp/Population/<building file>`
/// atomically and returns the **previous** value (the original returned the
/// value it had read before the replacement). An empty `value` performs no
/// write and just returns the old value.
pub fn set_residents_max(
    layout: &DemandLayout,
    population_guid: &str,
    value: &str,
) -> Result<i64, String> {
    let index = population_index(population_guid)
        .ok_or_else(|| format!("unknown population GUID {population_guid:?}"))?;
    let path = layout.working_building_path(POPULATION_BUILDING_FILENAMES[index]);
    let bytes =
        fs::read(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let mut doc = Document::parse_bytes(&bytes)
        .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;
    // Source 50289–50296: without a `//ModOp/ResidentMax` value the function
    // returns 0 and does not replace anything.
    let Some(node) = find_resident_max(&doc) else {
        return Ok(0);
    };
    let old = trimmed_text(&doc, node)
        .map(|text| autoit_int(&text))
        .unwrap_or(0);
    let new_value = value.trim();
    if new_value.is_empty() {
        return Ok(old);
    }
    doc.set_text_content(node, new_value)
        .map_err(|error| format!("cannot set ResidentMax in {}: {error}", path.display()))?;
    write_atomic(&path, &doc.to_bytes())?;
    Ok(old)
}

/// `DEMANDSUPPLYSUM` vs `RESIDENTSMAX` balance (the Product list compares
/// `$SUM` with `$MAX`: over → yellow `(!)`, under → red `(!)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplyBalance {
    /// `sum == max`.
    Equal,
    /// `sum > max` (`COL_YELLOW`).
    Over,
    /// `sum < max` (`COL_RED`).
    Under,
}
