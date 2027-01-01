//! `SAVEDEMANDDATA` (56238): the demands of a product as mod operations.

use super::*;

/// One ModOp of [`DemandDataPlan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandDataModOp {
    /// Canonical `Type` attribute (`addNextSibling`, `add`, `remove`, `replace`).
    pub op_type: &'static str,
    /// `GUID` attribute (population GUID).
    pub guid: String,
    /// `Path` attribute.
    pub path: String,
    /// `<Item>` child (absent for `remove` ops).
    pub item: Option<DemandDataItem>,
}

/// `<Item>` payload of a [`DemandDataModOp`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandDataItem {
    /// `<Product>` text (product GUID, or `999999999` for the placeholder).
    pub product: String,
    /// XML comment after `<Item>` (`TEXTFORID($PRODGUID)`, 56287).
    pub comment: Option<String>,
    /// Fields `$POP_XMLTAGS[1..9]` (non-empty, in tag order).
    pub fields: Vec<(&'static str, String)>,
    /// XML of all other elements of the demand. The original leaves them out, so a bonus need
    /// becomes a normal one and conditions on buildings are lost.
    pub others: String,
}

impl DemandDataItem {
    /// Fields in `$POP_XMLTAGS` order including `<Product>` at index 0.
    pub fn all_fields(&self) -> Vec<(&'static str, String)> {
        let mut all = Vec::with_capacity(self.fields.len() + 1);
        all.push(("Product", self.product.clone()));
        all.extend(self.fields.iter().cloned());
        all
    }
}

/// ModOps plan produced by `SAVEDEMANDDATA($FNAME1, $TYPE)` (56238–56309)
/// for the listed populations (`$PRODPOP_LRESIDENTSLIST`) and the product
/// currently edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandDataPlan {
    /// Product GUID.
    pub product_guid: String,
    /// Population GUIDs in list order.
    pub populations: Vec<String>,
    /// ModOps in source creation order.
    pub ops: Vec<DemandDataModOp>,
}

impl DemandDataPlan {
    /// `<ModOp>…</ModOp>` fragment (no `<ModOps>` wrapper, no XML
    /// declaration). Well-formed XML; comments sanitised for XML 1.0.
    pub fn to_fragment_xml(&self) -> String {
        let mut out = String::new();
        for op in &self.ops {
            let attrs = format!(
                "Type=\"{}\" GUID=\"{}\" Path=\"{}\"",
                op.op_type,
                xml_escape_attr(&op.guid),
                xml_escape_attr(&op.path)
            );
            match &op.item {
                Some(item) => {
                    out.push_str(&format!("<ModOp {attrs}>\n<Item>\n"));
                    if let Some(comment) = &item.comment {
                        out.push_str(&format!("<!--{}-->\n", sanitize_comment(comment)));
                    }
                    out.push_str(&format!(
                        "<Product>{}</Product>\n",
                        xml_escape_text(&item.product)
                    ));
                    for (tag, value) in &item.fields {
                        out.push_str(&format!("<{tag}>{}</{tag}>\n", xml_escape_text(value)));
                    }
                    if !item.others.is_empty() {
                        out.push_str(&item.others);
                        out.push('\n');
                    }
                    out.push_str("</Item>\n</ModOp>\n");
                }
                None => out.push_str(&format!("<ModOp {attrs}/>\n")),
            }
        }
        out
    }

    /// Complete `<ModOps>` document (`<?xml version="1.0"?>` + fragment).
    pub fn to_modops_xml(&self) -> String {
        format!(
            "<?xml version=\"1.0\"?>\n<ModOps>\n{}</ModOps>\n",
            self.to_fragment_xml()
        )
    }
}

fn xml_escape_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn xml_escape_attr(text: &str) -> String {
    xml_escape_text(text).replace('"', "&quot;")
}

fn sanitize_comment(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .filter(|ch| *ch == '\t' || *ch == '\n' || *ch == '\r' || (*ch >= ' ' && *ch != '\u{7f}'))
        .collect();
    let mut out = cleaned.replace("--", "- -");
    if out.ends_with('-') {
        out.push(' ');
    }
    out
}

/// Build the `SAVEDEMANDDATA` ModOps plan for `product_guid` and the listed
/// `populations` (`$PRODPOP_LRESIDENTSLIST` column 1).
///
/// For every listed population: reads the item fields for the product from
/// the working demands database and emits the four ModOps of 56274–56291
/// (placeholder `addnextsibling` → `add` → `remove` → `replace` with the
/// `TEXTFORID` comment and `Product` + non-empty fields). For every
/// population of `$POPPOPULATIONGUIDS` not listed: emits `add` + `remove`
/// (56297–56308) so the product is removed from it.
///
/// Demands that are as in the game are left out. The original writes all of them.
pub fn build_demand_data_plan(
    layout: &DemandLayout,
    product_guid: &str,
    populations: &[String],
    texts: &GameTexts,
) -> Result<DemandDataPlan, String> {
    let product = product_guid.trim();
    if product.is_empty() {
        return Err("err: SaveDemandData(): empty product GUID".to_owned());
    }
    let path = layout.working_demands_path();
    let db = DemandsDatabase::load(&path)
        .map_err(|error| format!("err: SaveDemandData() {}: {error}", path.display()))?;
    let game = modtool_features::buildmenu::game_demands(&layout.editor_files())
        .map_err(|error| error.to_string())?
        .map(|text| DemandsDatabase::parse_bytes(text.as_bytes()))
        .transpose()?;
    let in_game = |population: &str| {
        let inputs = game.as_ref()?.inputs(population);
        inputs.iter().find(|input| input.product.trim() == product)
    };
    let mut flagged = [false; POPULATION_GUIDS.len()];
    let mut ops = Vec::new();
    let mut listed: Vec<String> = Vec::new();
    for population in populations {
        let population = population.trim();
        if population.is_empty() {
            continue;
        }
        listed.push(population.to_owned());
        if let Some(index) = demand_ui::population_index(population) {
            flagged[index] = true;
        }
        let item = db
            .inputs(population)
            .iter()
            .find(|input| input.product.trim() == product);
        if item.is_some() && item == in_game(population) {
            continue;
        }
        let mut fields: Vec<(&'static str, String)> = Vec::new();
        for q in 1..=9usize {
            if let Some(value) = item.and_then(|input| input_field(input, q)) {
                let value = value.trim();
                if !value.is_empty() {
                    fields.push((POP_XML_TAGS[q], value.to_owned()));
                }
            }
        }
        ops.push(DemandDataModOp {
            op_type: modtool_core::modop_type::ADD_NEXT_SIBLING,
            guid: population.to_owned(),
            path: format!(
                "/Values/PopulationLevel7/PopulationInputs/Item[Product={product} or (not(../Item/Product={product}))][last()]"
            ),
            item: Some(DemandDataItem {
                product: "999999999".to_owned(),
                comment: None,
                fields: Vec::new(),
others: String::new(),
            }),
        });
        ops.push(DemandDataModOp {
            op_type: modtool_core::modop_type::ADD,
            guid: population.to_owned(),
            path: "/Values/PopulationLevel7/PopulationInputs".to_owned(),
            item: Some(DemandDataItem {
                product: product.to_owned(),
                comment: None,
                fields: Vec::new(),
                others: String::new(),
            }),
        });
        ops.push(DemandDataModOp {
            op_type: modtool_core::modop_type::REMOVE,
            guid: population.to_owned(),
            path: format!("/Values/PopulationLevel7/PopulationInputs/Item[Product={product}]"),
            item: None,
        });
        ops.push(DemandDataModOp {
            op_type: modtool_core::modop_type::REPLACE,
            guid: population.to_owned(),
            path: "/Values/PopulationLevel7/PopulationInputs/Item[Product=999999999]".to_owned(),
            item: Some(DemandDataItem {
                product: product.to_owned(),
                comment: Some(texts.text_for_id(product)),
                fields,
                others: item.map(|input| input.others.clone()).unwrap_or_default(),
            }),
        });
    }
    for (index, population) in POPULATION_GUIDS.iter().enumerate() {
        if flagged[index] || (game.is_some() && in_game(population).is_none()) {
            continue;
        }
        ops.push(DemandDataModOp {
            op_type: modtool_core::modop_type::ADD,
            guid: (*population).to_owned(),
            path: "/Values/PopulationLevel7/PopulationInputs".to_owned(),
            item: Some(DemandDataItem {
                product: product.to_owned(),
                comment: None,
                fields: Vec::new(),
                others: String::new(),
            }),
        });
        ops.push(DemandDataModOp {
            op_type: modtool_core::modop_type::REMOVE,
            guid: (*population).to_owned(),
            path: format!("/Values/PopulationLevel7/PopulationInputs/Item[Product={product}]"),
            item: None,
        });
    }
    Ok(DemandDataPlan {
        product_guid: product.to_owned(),
        populations: listed,
        ops,
    })
}
