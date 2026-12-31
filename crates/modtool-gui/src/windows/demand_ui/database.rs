//! The demands of all populations (`000000 [Demands].xml`).

use super::*;

/// One `PopulationInputs/Item` of a `PopulationLevel7` asset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PopulationInput {
    /// `<Product>` GUID.
    pub product: String,
    /// `<Amount>` (raw text, when the element exists).
    pub amount: Option<String>,
    /// `<SupplyWeight>` (raw text, when the element exists).
    pub supply_weight: Option<String>,
    /// `<MoneyValue>`.
    pub money_value: Option<String>,
    /// `<HappinessValue>`.
    pub happiness_value: Option<String>,
    /// `<FullWeightPopulationCount>`.
    pub full_weight_population_count: Option<String>,
    /// `<NoWeightPopulationCount>`.
    pub no_weight_population_count: Option<String>,
    /// `<HeatValue>`.
    pub heat_value: Option<String>,
    /// `<RequiredFloorLevel>`.
    pub required_floor_level: Option<String>,
    /// `<RequiredToBeBuilding>`.
    pub required_to_be_building: Option<String>,
    /// `<ExcludePopulationFromMoneyAndConsumptionCalculation>`.
    pub exclude_population_from_money_and_consumption_calculation: Option<String>,
    /// `RequiredBuildings/Item/RequiredBuilding`, which the game has instead of
    /// `RequiredToBeBuilding` now.
    pub required_buildings: Vec<String>,
    /// All elements the window has no field for, as XML.
    pub others: String,
}

impl PopulationInput {
    /// `UPDATEDEMANDPREVIEW` classification (74967–74985): **Basics** when
    /// `SupplyWeight` exists and `HappinessValue` is absent, otherwise
    /// **Luxury**.
    pub fn is_preview_basic(&self) -> bool {
        self.supply_weight.is_some() && self.happiness_value.is_none()
    }

    /// `Int(SupplyWeight)` or `0` when absent.
    pub fn supply_weight_value(&self) -> i64 {
        self.supply_weight.as_deref().map(autoit_int).unwrap_or(0)
    }

    /// `DEMANDSUPPLYSUM` exclusion (50312–50322): excluded when
    /// `ExcludePopulationFromMoneyAndConsumptionCalculation = 1` or
    /// a hacienda quarter (`24792`, `24793`, or today's `6086`) is required.
    pub fn excluded_from_supply_sum(&self) -> bool {
        let exclude = self
            .exclude_population_from_money_and_consumption_calculation
            .as_deref()
            .map(autoit_int)
            .unwrap_or(0)
            == 1;
        if exclude {
            return true;
        }
        self.required_to_be_building
            .iter()
            .chain(&self.required_buildings)
            .any(|building| matches!(building.trim(), "24792" | "24793" | "6086"))
    }
}

/// Parsed `000000 [Demands].xml`: population GUID → ordered inputs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DemandsDatabase {
    entries: Vec<(String, Vec<PopulationInput>)>,
}

impl DemandsDatabase {
    /// Parse the working demands document (`<ModOps><ModOp><Asset>` with
    /// `Template=PopulationLevel7`). Only `<Asset>` elements with a
    /// `<Values><Standard><GUID>` are read; the first asset wins on duplicate
    /// GUIDs (deviation 12). Item parsing stops at an `<Item>` without
    /// `<Product>` (the source XPath loop exits when `Product` is missing).
    pub fn parse_bytes(bytes: &[u8]) -> Result<Self, String> {
        let doc = Document::parse_bytes(bytes).map_err(|error| error.to_string())?;
        if doc.root_element().is_none() {
            return Err("demands XML has no root element".to_owned());
        }
        let mut database = Self::default();
        for asset in elements_including_root(&doc, "Asset") {
            let Some(guid_node) = doc.find_path(asset, &["Values", "Standard", "GUID"]) else {
                continue;
            };
            let Some(guid) = trimmed_text(&doc, guid_node) else {
                continue;
            };
            if guid.is_empty() || database.entries.iter().any(|(known, _)| *known == guid) {
                continue;
            }
            let Some(values) = doc.child(asset, "Values") else {
                continue;
            };
            let mut inputs = Vec::new();
            if let Some(level) = doc.child(values, "PopulationLevel7")
                && let Some(inputs_node) = doc.child(level, "PopulationInputs")
            {
                for item in doc.children_named(inputs_node, "Item") {
                    let Some(product) = doc
                        .child(item, "Product")
                        .and_then(|node| trimmed_text(&doc, node))
                    else {
                        break;
                    };
                    let field = |name: &str| -> Option<String> {
                        doc.child(item, name)
                            .and_then(|node| trimmed_text(&doc, node))
                    };
                    let required_buildings = doc
                        .descendants_named(item, "RequiredBuilding")
                        .filter_map(|node| trimmed_text(&doc, node))
                        .collect();
                    let others = doc
                        .child_elements(item)
                        .filter(|&node| {
                            doc.name(node)
                                .is_some_and(|name| !POP_XML_TAGS.contains(&name))
                        })
                        .map(|node| compact_xml(&doc, node))
                        .collect();
                    inputs.push(PopulationInput {
                        product,
                        amount: field("Amount"),
                        supply_weight: field("SupplyWeight"),
                        money_value: field("MoneyValue"),
                        happiness_value: field("HappinessValue"),
                        full_weight_population_count: field("FullWeightPopulationCount"),
                        no_weight_population_count: field("NoWeightPopulationCount"),
                        heat_value: field("HeatValue"),
                        required_floor_level: field("RequiredFloorLevel"),
                        required_to_be_building: field("RequiredToBeBuilding"),
                        exclude_population_from_money_and_consumption_calculation: field(
                            "ExcludePopulationFromMoneyAndConsumptionCalculation",
                        ),
                        required_buildings,
                        others,
                    });
                }
            }
            database.entries.push((guid, inputs));
        }
        Ok(database)
    }

    /// Load and parse a demands XML file.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes =
            fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        Self::parse_bytes(&bytes)
            .map_err(|error| format!("cannot parse {}: {error}", path.display()))
    }

    /// Number of population assets in the database.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no population asset was parsed.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `PopulationInputs/Item` list for a population GUID (empty when
    /// unknown).
    pub fn inputs(&self, population_guid: &str) -> &[PopulationInput] {
        self.entries
            .iter()
            .find(|(guid, _)| guid == population_guid.trim())
            .map(|(_, inputs)| inputs.as_slice())
            .unwrap_or(&[])
    }

    /// Items shown in the **Basics** grid by `UPDATEDEMANDPREVIEW`
    /// (74967–74976).
    pub fn preview_basics(&self, population_guid: &str) -> Vec<&PopulationInput> {
        self.inputs(population_guid)
            .iter()
            .filter(|input| input.is_preview_basic())
            .collect()
    }

    /// Items shown in the **Luxury** grid by `UPDATEDEMANDPREVIEW`
    /// (74977–74985).
    pub fn preview_luxuries(&self, population_guid: &str) -> Vec<&PopulationInput> {
        self.inputs(population_guid)
            .iter()
            .filter(|input| !input.is_preview_basic())
            .collect()
    }

    /// `GETBASICNEEDS` (72623–72663): products with `SupplyWeight > 0` and
    /// numeric product GUID (`> 0`), in item order.
    pub fn basic_needs(&self, population_guid: &str) -> Vec<String> {
        self.inputs(population_guid)
            .iter()
            .filter(|input| autoit_int(&input.product) > 0 && input.supply_weight_value() > 0)
            .map(|input| input.product.clone())
            .collect()
    }

    /// `GETLUXURYNEEDS` (72582–72622): products with `SupplyWeight = 0`
    /// (absent counts as `0`) and numeric product GUID (`> 0`).
    pub fn luxury_needs(&self, population_guid: &str) -> Vec<String> {
        self.inputs(population_guid)
            .iter()
            .filter(|input| autoit_int(&input.product) > 0 && input.supply_weight_value() == 0)
            .map(|input| input.product.clone())
            .collect()
    }

    /// `GETBOTHNEEDS` (72664–72669): basic needs then luxury needs.
    pub fn both_needs(&self, population_guid: &str) -> Vec<String> {
        let mut both = self.basic_needs(population_guid);
        both.extend(self.luxury_needs(population_guid));
        both
    }

    /// Exact `GETBOTHNEEDS` string: `GETBASICNEEDS & "|" & GETLUXURYNEEDS`
    /// (72667).
    pub fn both_needs_string(&self, population_guid: &str) -> String {
        format!(
            "{}|{}",
            self.basic_needs(population_guid).join("|"),
            self.luxury_needs(population_guid).join("|")
        )
    }

    /// `DEMANDSUPPLYSUM($POPGUID)` (50298–50326): sum of
    /// `Int(SupplyWeight)` over items that have `SupplyWeight` and are not
    /// excluded (see [`PopulationInput::excluded_from_supply_sum`]).
    pub fn demand_supply_sum(&self, population_guid: &str) -> i64 {
        self.inputs(population_guid)
            .iter()
            .filter(|input| input.supply_weight.is_some() && !input.excluded_from_supply_sum())
            .map(|input| input.supply_weight_value())
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_classification_and_needs_rules_differ_like_the_source() {
        let input = PopulationInput {
            product: "1010200".to_owned(),
            supply_weight: Some("3".to_owned()),
            happiness_value: None,
            ..PopulationInput::default()
        };
        assert!(input.is_preview_basic());
        assert_eq!(input.supply_weight_value(), 3);
        let both = PopulationInput {
            product: "1010206".to_owned(),
            supply_weight: Some("2".to_owned()),
            happiness_value: Some("5".to_owned()),
            ..PopulationInput::default()
        };
        assert!(!both.is_preview_basic());
        let none = PopulationInput {
            product: "1010216".to_owned(),
            happiness_value: Some("8".to_owned()),
            ..PopulationInput::default()
        };
        assert!(!none.is_preview_basic());
        assert_eq!(none.supply_weight_value(), 0);
    }
}
