//! What a population needs (`GETBASICNEEDS` 72623–72663, `GETLUXURYNEEDS` 72582–72622).

use super::*;

/// `$ARRNEEDFILES[20]` (39100) — `GETLUXURYNEEDS`/`GETBASICNEEDS` index
/// order (0-based `$POPULATION` index).
pub const NEED_FILES: [&str; 14] = [
    "15000000 [Bauern].xml",
    "15000001 [Arbeiter].xml",
    "15000002 [Handwerker].xml",
    "15000003 [Ingenieure].xml",
    "15000004 [Investoren].xml",
    "118745 [Gelehrte].xml",
    "15000005 [Jornaleros].xml",
    "15000006 [Obreros].xml",
    "112642 [Entdecker].xml",
    "112643 [Techniker].xml",
    "114329 [Hirten].xml",
    "114330 [Aelteste].xml",
    "601379 [Touristen].xml",
    "5403 [Artista].xml",
];

/// Population GUIDs in `$ARRNEEDFILES` order (note: `601379` Tourists is
/// index 12 here but index 6 in `$POPPOPULATIONGUIDS`).
pub const NEED_POPULATION_GUIDS: [&str; 14] = [
    "15000000", "15000001", "15000002", "15000003", "15000004", "118745", "15000005", "15000006",
    "112642", "112643", "114329", "114330", "601379", "5403",
];

/// `GETBASICNEEDS` / `GETLUXURYNEEDS` / `GETBOTHNEEDS` result.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupNeeds {
    /// `GETBASICNEEDS`: products with `SupplyWeight > 0` and numeric
    /// product GUID > 0.
    pub basic: Vec<String>,
    /// `GETLUXURYNEEDS`: products with `SupplyWeight = 0` (or absent) and
    /// numeric product GUID > 0.
    pub luxury: Vec<String>,
}

impl GroupNeeds {
    /// `GETBASICNEEDS` joined with `|`.
    pub fn basic_string(&self) -> String {
        self.basic.join("|")
    }

    /// `GETLUXURYNEEDS` joined with `|`.
    pub fn luxury_string(&self) -> String {
        self.luxury.join("|")
    }

    /// `GETBOTHNEEDS`: basic needs then luxury needs.
    pub fn both(&self) -> Vec<String> {
        let mut both = self.basic.clone();
        both.extend(self.luxury.iter().cloned());
        both
    }
}

/// `GETXMLVAL($LINE)` (47416–47424): text between the first `>` and the next
/// `<` after a leading-whitespace strip.
fn get_xml_val(line: &str) -> String {
    let stripped = line.trim_start();
    let Some(gt) = stripped.find('>') else {
        return String::new();
    };
    let rest = &stripped[gt + 1..];
    match rest.find('<') {
        Some(lt) => rest[..lt].to_owned(),
        None => String::new(),
    }
}

/// `XMLISTAGOPEN($LINE, $TAG)` (47425–47430).
fn is_tag_open(line: &str, tag: &str) -> bool {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    line.contains(&open) && !line.contains(&close)
}

/// `XMLISTAGCLOSE($LINE, $TAG)` (47431–47436).
fn is_tag_close(line: &str, tag: &str) -> bool {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    line.contains(&close) && !line.contains(&open)
}

/// Exact line-scanner of `GETBASICNEEDS`/`GETLUXURYNEEDS` over a
/// `EditorFiles/PopulationLevel7/<file>` line array: returns both lists in
/// file order. (The original runs two identical scanners; the port computes
/// both in one pass.)
pub fn parse_need_file(content: &str) -> GroupNeeds {
    let lines: Vec<&str> = content.lines().collect();
    let mut needs = GroupNeeds::default();
    let mut index = 0usize;
    while index < lines.len() {
        if is_tag_open(lines[index], "PopulationInputs") {
            loop {
                index += 1;
                if index >= lines.len() {
                    break;
                }
                if is_tag_close(lines[index], "PopulationInputs") {
                    break;
                }
                if is_tag_open(lines[index], "Item") {
                    let mut supply: f64 = 0.0;
                    let mut product: f64 = 0.0;
                    let mut product_raw = String::new();
                    loop {
                        index += 1;
                        if index >= lines.len() {
                            break;
                        }
                        let line = lines[index];
                        if is_tag_close(line, "Item") {
                            break;
                        }
                        if line.contains("<SupplyWeight>") {
                            supply = autoit_number(&get_xml_val(line)).unwrap_or(0.0);
                        } else if line.contains("<Product>") {
                            let value = get_xml_val(line);
                            product = autoit_number(&value).unwrap_or(0.0);
                            product_raw = value;
                        }
                    }
                    if supply > 0.0 && product > 0.0 {
                        needs.basic.push(product_raw.clone());
                    }
                    if supply == 0.0 && product > 0.0 {
                        needs.luxury.push(product_raw);
                    }
                }
            }
        }
        index += 1;
    }
    needs
}

/// `GETLUXURYNEEDS` 72582–72622 / `GETBASICNEEDS` 72623–72663 /
/// `GETBOTHNEEDS($POPULATION)` 72664–72669 where `$POPULATION` is the 0-based
/// `$ARRNEEDFILES` index.
///
/// If `EditorFiles/PopulationLevel7/<file>` exists in `layout`, it is parsed
/// with the exact line scanner ([`parse_need_file`]); otherwise the rules are
/// evaluated on the working `Temp/Population/000000 [Demands].xml` database
/// (the shipped distribution has no PopulationLevel7 line files). Out-of-range
/// indices return empty lists like the original `FileReadToArray` error path.
pub fn needs_for_index(
    layout: &DemandLayout,
    population_index: usize,
) -> Result<GroupNeeds, String> {
    let (Some(file), Some(guid)) = (
        NEED_FILES.get(population_index),
        NEED_POPULATION_GUIDS.get(population_index),
    ) else {
        return Ok(GroupNeeds::default());
    };
    let legacy = layout.editor_files().join("PopulationLevel7").join(file);
    if legacy.is_file() {
        let content = modtool_core::autoit::read_text(&legacy)
            .map_err(|error| format!("cannot read {}: {error}", legacy.display()))?;
        return Ok(parse_need_file(&content));
    }
    let path = layout.working_demands_path();
    let db = DemandsDatabase::load(&path)?;
    Ok(GroupNeeds {
        basic: db.basic_needs(guid),
        luxury: db.luxury_needs(guid),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn need_file_line_scanner_matches_getbasic_and_getluxury_needs() {
        let content = "\
<ModOps>
  <Asset>
<PopulationLevel7>
  <PopulationInputs>
    <Item>
      <Product>101</Product>
      <SupplyWeight>3</SupplyWeight>
    </Item>
    <Item>
      <Product>102</Product>
      <SupplyWeight>0</SupplyWeight>
      <HappinessValue>5</HappinessValue>
    </Item>
    <Item>
      <SupplyWeight>9</SupplyWeight>
      <Product>103</Product>
    </Item>
    <Item>
      <Product>104</Product>
      <HappinessValue>7</HappinessValue>
    </Item>
    <Item>
      <Product>105</Product>
    </Item>
  </PopulationInputs>
</PopulationLevel7>
  </Asset>
</ModOps>";
        let needs = parse_need_file(content);
        assert_eq!(needs.basic, ["101", "103"]);
        assert_eq!(needs.luxury, ["102", "104", "105"]);
        assert_eq!(needs.both().join("|"), "101|103|102|104|105");
        assert_eq!(needs.both(), ["101", "103", "102", "104", "105"]);
        // Empty item list / no PopulationInputs.
        assert_eq!(parse_need_file("<ModOps/>"), GroupNeeds::default());
    }

    #[test]
    fn need_index_maps_follow_arrneedfiles_order() {
        assert_eq!(NEED_FILES.len(), NEED_POPULATION_GUIDS.len());
        // Tourists index differs between $ARRNEEDFILES and $POPPOPULATIONGUIDS.
        assert_eq!(demand_ui::population_index("601379"), Some(6));
        for guid in NEED_POPULATION_GUIDS {
            assert!(POPULATION_GUIDS.contains(&guid));
        }
    }
}
