//! Production chains: who makes and needs a good.

use super::*;

/// Production-index dictionaries (`$ODICTINPUTS` / `$ODICTOUTPUTS`, built by
/// `CREATEDICTIONARIES` 44448–44477 and `DOREFRESH` 44559–44652 and used by
/// `GETOUTPUT`, `RECURSETIERS`, `CREATETIERS`, `FIXMAINFACTORY`, `PC_CHOOSE_DOUBLE`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FactoryIndex {
    /// `$ODICTOUTPUTS`: output product GUID → producing building GUIDs (in
    /// insertion order, as stored in the cache value `"a;b;c"`).
    pub outputs: BTreeMap<String, Vec<String>>,
    /// `$ODICTINPUTS`: building GUID → input product GUIDs.
    pub inputs: BTreeMap<String, Vec<String>>,
    /// `GETOBJECTREGION` (63106–63123) results: building GUID → region
    /// string; missing values are treated as `"xxx"` by [`get_output`].
    pub regions: BTreeMap<String, String>,
}

impl FactoryIndex {
    /// Empty index.
    pub fn new() -> Self {
        Self::default()
    }

    fn push_output(&mut self, product: &str, factory: &str) {
        if product.is_empty() || factory.is_empty() {
            return;
        }
        let entry = self.outputs.entry(product.to_owned()).or_default();
        if !entry.iter().any(|existing| existing == factory) {
            entry.push(factory.to_owned());
        }
    }

    /// `MODCHECKCOMPATIBILITY` wherever the original fills these lists (44455–44475,
    /// 44837–44848): an object the tool does not support (`res\unsupported.guid`: test
    /// buildings of the game such as 668 "TreePlanter_GGJ_TEST", which says it makes
    /// wood) takes no part in a chain. It makes nothing, nothing makes it, and a building
    /// that needs it is not followed further.
    ///
    /// The original drops a whole line of a cache for one such number - its own caches
    /// hold none - and lets the asset of an installed mod through (44642). Here the rule
    /// holds for every source, also for the lists made from the game data when there are
    /// no caches yet.
    pub fn keep_supported(&mut self, supported: impl Fn(&str) -> bool) {
        self.outputs.retain(|good, makers| {
            makers.retain(|maker| supported(maker));
            supported(good) && !makers.is_empty()
        });
        self.inputs.retain(|building, goods| {
            supported(building) && goods.iter().all(|good| supported(good))
        });
    }

    /// `CREATEDICTIONARIES` cache loading (44448–44477): `inputs.cache` and
    /// `outputs.cache` lines of the form `KEY->VALUE`; `VALUE` is `;`-joined.
    pub fn from_cache_text(inputs_cache: &str, outputs_cache: &str, regions_cache: &str) -> Self {
        let mut index = Self::new();
        for line in regions_cache.lines() {
            if let Some((guid, regions)) = line.split_once("->") {
                index
                    .regions
                    .insert(guid.trim().to_owned(), regions.trim().to_owned());
            }
        }
        for line in inputs_cache.lines() {
            if let Some((key, value)) = line.split_once("->") {
                let key = key.trim();
                let value = value.trim();
                if key.is_empty() || value.is_empty() {
                    continue;
                }
                let inputs: Vec<String> = value
                    .split(';')
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .map(str::to_owned)
                    .collect();
                index.inputs.insert(key.to_owned(), inputs);
            }
        }
        for line in outputs_cache.lines() {
            if let Some((product, value)) = line.split_once("->") {
                let product = product.trim();
                for factory in value
                    .split(';')
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                {
                    index.push_output(product, factory);
                }
            }
        }
        index
    }

    /// Scan a document for `<Asset>` elements like `DOREFRESH` (44600–44650):
    /// fills inputs/outputs for non-`_BuildPermit` templates and region
    /// strings via `GETOBJECTREGION`. Also usable to build a complete index
    /// from the live `assets.xml`.
    pub fn insert_assets_from_document(&mut self, doc: &Document) {
        for asset in doc.descendants_named(doc.root(), "Asset") {
            let Some(guid) = path_text(doc, asset, &["Values", "Standard", "GUID"]) else {
                continue;
            };
            if guid.is_empty() {
                continue;
            }
            let template = path_text(doc, asset, &["Template"]).unwrap_or_default();
            let region = path_text(doc, asset, &["Values", "Building", "AssociatedRegions"])
                .unwrap_or_default();
            let region = if region.is_empty() && template.contains("Arctic") {
                "Arctic".to_owned()
            } else {
                region
            };
            if !region.is_empty() {
                self.regions.insert(guid.clone(), region);
            }
            if template.contains("_BuildPermit") {
                continue;
            }
            if let Some(base) = doc.find_path(asset, &["Values", "FactoryBase"]) {
                if let Some(inputs) = doc.child(base, "FactoryInputs") {
                    let mut products = Vec::new();
                    for item in doc.children_named(inputs, "Item") {
                        if let Some(product) = doc
                            .child_text(item, "Product")
                            .map(|text| text.trim().to_owned())
                            .filter(|text| !text.is_empty())
                        {
                            products.push(product);
                        }
                    }
                    if !products.is_empty() {
                        self.inputs.insert(guid.clone(), products);
                    }
                }
                if let Some(outputs) = doc.child(base, "FactoryOutputs")
                    && let Some(item) = doc.child(outputs, "Item")
                    && let Some(product) = doc
                        .child_text(item, "Product")
                        .map(|text| text.trim().to_owned())
                        .filter(|text| !text.is_empty())
                {
                    // A changed good leaves the old one (`DICTDELETEITEM`).
                    for (good, makers) in &mut self.outputs {
                        if *good != product {
                            makers.retain(|maker| *maker != guid);
                        }
                    }
                    self.push_output(&product, &guid);
                }
            }
        }
    }

    /// Convenience: build an index from a parsed `assets.xml` document.
    pub fn from_document(doc: &Document) -> Self {
        let mut index = Self::new();
        index.insert_assets_from_document(doc);
        index
    }
}

/// One tier item of `RECURSETIERS` (48562–48596): building GUID plus its
/// nested inputs (present only when the building has entries in
/// `$ODICTINPUTS`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TierItem {
    /// `<Building>` GUID (the producing building returned by `GETOUTPUT`).
    pub building: String,
    /// Nested `Tier{depth+1}` items, when `$ODICTINPUTS` has an entry.
    pub children: Option<TierLevel>,
}

/// One `<TierN>` level emitted by `RECURSETIERS`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TierLevel {
    /// Tier depth (2 or 3 in `CREATETIERS`; rendered as `<Tier{depth}>`).
    pub depth: usize,
    /// Items in emission order.
    pub items: Vec<TierItem>,
}

/// Result of `RECURSETIERS`: the produced level (absent for depth > 3) and
/// whether the depth guard set `$FLCHAINOVERFLOW`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RecurseTiersOutcome {
    /// `None` when `tier_depth > 3` (the original sets `$FLCHAINOVERFLOW = 1`
    /// and writes nothing).
    pub level: Option<TierLevel>,
    /// `$FLCHAINOVERFLOW`.
    pub overflow: bool,
}

/// Tier-3 building list under a tier-2 branch (`GOODSx[2]`/`GOODSx[3]`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Tier2Branch {
    /// Tier-2 building GUID.
    pub building: String,
    /// Tier-3 building GUIDs (at most two are emitted).
    pub tier3: Vec<String>,
    /// Whether the original emitted `<Tier3>` even with no non-empty
    /// building (e.g. `$ODICTINPUTS.Exists` but no resolvable producer).
    pub tier3_emitted: bool,
}

/// One tier-1 branch (`GOODS1` / `GOODS2`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Tier1Branch {
    /// Tier-1 building GUID.
    pub building: String,
    /// Tier-2 branches (at most two are emitted).
    pub tier2: Vec<Tier2Branch>,
    /// Whether the original emitted `<Tier2>` (set by `CREATETIERS` when
    /// `$ODICTINPUTS.Exists`; `CREATETIERDATA` derives it from non-empty
    /// `GOODSx[1]`/`GOODSx[4]`).
    pub tier2_emitted: bool,
}

/// The `<Tier1>` recipe produced by `CREATETIERDATA` (48597–48732) and
/// `CREATETIERS` (49040–49199).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TierRecipe {
    /// Up to two tier-1 branches.
    pub branches: Vec<Tier1Branch>,
}

impl TierRecipe {}

/// `FIXMAINFACTORY($FGUID, $FACGUID)` (49303–49319) as a pure suggestion.
///
/// * `None` when `$G_HANDLEMAINFAC = "0"` (the checkbox is not auto-managed).
///   The same without an output, or when the factory already produces it: the
///   mark it has is right. The original marks it then as well, so that a good
///   with several factories gets a second main factory.
/// * `Some(true)` when `$ODICTOUTPUTS` has no entry for the output product
///   (novel output → this factory is the main one).
/// * `Some(false)` when the output is already produced by other factories.
///
/// Deviation 14: exact GUID-token membership instead of `StringInStr`
/// substring matching (which could match `101030` inside `1010304`).
pub fn fix_main_factory(
    output_guid: &str,
    factory_guid: &str,
    index: &FactoryIndex,
    handle_main_factory: bool,
) -> Option<bool> {
    if !handle_main_factory || output_guid.trim().is_empty() {
        return None;
    }
    match index.outputs.get(output_guid) {
        Some(factories) if factories.iter().any(|factory| factory == factory_guid) => None,
        producers => Some(producers.is_none()),
    }
}

/// `GETOUTPUT($INP)` (48532–48561): resolve an input/product GUID to the
/// producing building GUID for the selected region and participant combo.
///
/// `$ODICTOUTPUTS` maps product GUID → `;`-joined producing building GUIDs.
/// The original starts with the first candidate, walks the candidates looking
/// for one whose `AssociatedRegions` matches a ticked region (skipping
/// `124737`/`124738`/`124739`/`2000006000`), then applies the coal-mine
/// participant swap (`1010304` below 2 participants → `1010298`; `1010298`
/// for 2..5 participants → `1010304`). Returns `None` when the input has no
/// entry at all (`$ODICTOUTPUTS.Exists` false ⇒ `Return` without a value).
pub fn get_output(index: &FactoryIndex, input: &str, selection: &ChainSelection) -> Option<String> {
    let candidates = index.outputs.get(input)?;
    let mut chosen = candidates.first()?.clone();
    for candidate in candidates {
        if OUTPUT_SPECIAL_CASES.contains(&candidate.as_str()) {
            continue;
        }
        let region = index
            .regions
            .get(candidate)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
            .unwrap_or("xxx");
        if selection.regions.matches_object_region(region) {
            chosen = candidate.clone();
            break;
        }
    }
    let result = if chosen == COAL_MINE_A && selection.participants < PARTICIPANTS_COAL_SWAP_LOW {
        COAL_MINE_B.to_owned()
    } else if chosen == COAL_MINE_B
        && selection.participants >= PARTICIPANTS_COAL_SWAP_LOW
        && selection.participants < PARTICIPANTS_COAL_SWAP_HIGH
    {
        COAL_MINE_A.to_owned()
    } else {
        chosen
    };
    Some(result)
}

/// `RECURSETIERS($INP, ByRef $TIERDATA, $TIERDEPTH, $LOCKED = 0)`
/// (48562–48596).
///
/// `inputs` is the `;`-separated input-product list of a factory
/// (`$ODICTINPUTS.Item($building)`). For up to two inputs, the producing
/// building is resolved with [`get_output`]; `Int($DICTOUT) > 0` is required
/// (`autoit_int`). When `$ODICTINPUTS` has an entry for that building, the
/// call recurses to `tier_depth + 1`. Depths above 3 emit nothing and set
/// `overflow` (`$FLCHAINOVERFLOW = 1`). The `$LOCKED` parameter is dead in
/// the original body and therefore has no Rust counterpart.
pub fn recurse_tiers(
    index: &FactoryIndex,
    inputs: &str,
    tier_depth: usize,
    selection: &ChainSelection,
) -> RecurseTiersOutcome {
    if tier_depth > 3 {
        return RecurseTiersOutcome {
            level: None,
            overflow: true,
        };
    }
    let mut items = Vec::new();
    let mut overflow = false;
    for input in inputs.split(';').take(2) {
        let Some(building) = get_output(index, input.trim(), selection) else {
            continue;
        };
        if autoit_int(&building) <= 0 {
            continue;
        }
        let (children, child_overflow) = match index.inputs.get(&building) {
            Some(child_inputs) => {
                let joined = child_inputs.join(";");
                let child = recurse_tiers(index, &joined, tier_depth + 1, selection);
                (child.level, child.overflow)
            }
            None => (None, false),
        };
        overflow |= child_overflow;
        items.push(TierItem { building, children });
    }
    RecurseTiersOutcome {
        level: Some(TierLevel {
            depth: tier_depth,
            items,
        }),
        overflow,
    }
}

/// Result of `CREATETIERS` (49040–49199).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TierBuildOutcome {
    /// Tier recipe rendered by [`create_tier_data`] / `OUTPUTPRODUCTIONCHAIN`.
    pub recipe: TierRecipe,
    /// `$FLCHAINOVERFLOW`.
    pub overflow: bool,
}

/// `CREATETIERS` (49040–49199) data part: build the tier tree for the two
/// factory input product GUIDs (`$IINPUTGUID1`, `$IINPUTGUID2`) from the
/// production index. The tier-icon refresh in the original is GUI-only.
///
/// `Tier1` is emitted only when at least one input exists in `$ODICTOUTPUTS`;
/// each branch normally resolves its producer with [`get_output`]. The
/// original would emit an empty `<Building>` if `GETOUTPUT` returned nothing;
/// the port skips such a branch (deviation 14).
pub fn create_tiers(
    index: &FactoryIndex,
    input_guid_1: &str,
    input_guid_2: &str,
    selection: &ChainSelection,
) -> TierBuildOutcome {
    let mut branches = Vec::new();
    let mut overflow = false;
    if index.outputs.contains_key(input_guid_1) || index.outputs.contains_key(input_guid_2) {
        for input in [input_guid_1, input_guid_2] {
            if !index.outputs.contains_key(input) {
                continue;
            }
            let Some(building) = get_output(index, input, selection) else {
                continue;
            };
            let mut tier2 = Vec::new();
            let mut tier2_emitted = false;
            if let Some(child_inputs) = index.inputs.get(&building) {
                let joined = child_inputs.join(";");
                let child = recurse_tiers(index, &joined, 2, selection);
                overflow |= child.overflow;
                if let Some(level) = child.level {
                    tier2_emitted = true;
                    for item in level.items {
                        let mut tier3 = Vec::new();
                        let mut tier3_emitted = false;
                        if let Some(children) = item.children {
                            tier3_emitted = true;
                            tier3 = children
                                .items
                                .into_iter()
                                .map(|child| child.building)
                                .collect();
                        }
                        tier2.push(Tier2Branch {
                            building: item.building,
                            tier3,
                            tier3_emitted,
                        });
                    }
                }
            }
            branches.push(Tier1Branch {
                building,
                tier2,
                tier2_emitted,
            });
        }
    }
    TierBuildOutcome {
        recipe: TierRecipe { branches },
        overflow,
    }
}
