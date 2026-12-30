//! English tests for the AutoIt cost-editor backend port.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_features::costs::{
    COST_PANEL_LAYOUT, CostAppMode, CostEditor, CostError, CostSlot, CostWriteOptions,
    FarmFactoryCosts, MATERIAL_AFRICA, MATERIAL_DEFAULT, MaintenanceSlot, SPECIAL_INACTIVE_PRODUCT,
    StandaloneCosts, inactive_amount, resolve_default_template, write_modop_costs,
};

fn editor_files() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool/EditorFiles")
}

fn template_601470() -> PathBuf {
    editor_files()
        .join("TradeContractFeature")
        .join("601470 [Speicherstadt].xml")
}

fn template_118940() -> PathBuf {
    editor_files()
        .join("Godlike")
        .join("118940 [Forschungsinstitut].xml")
}

const SYNTHETIC_ASSET: &str = r#"<Assets><Asset><Template>Farm</Template><Values>
  <Building><AssociatedRegions>Africa</AssociatedRegions></Building>
  <Cost><Costs>
    <Item><Ingredient>1010017</Ingredient><Amount>100</Amount></Item>
    <Item><Amount>15</Amount></Item>
    <Item><Ingredient>1010205</Ingredient></Item>
    <Item><Ingredient>1010218</Ingredient><Amount>0</Amount></Item>
    <Item><Ingredient>1010207</Ingredient><Amount>30</Amount></Item>
    <Item><Ingredient>1010202</Ingredient><Amount>40</Amount></Item>
  </Costs></Cost>
  <Maintenance><Maintenances>
    <Item><Product>1010117</Product><Amount>5</Amount></Item>
    <Item><Product>1010017</Product></Item>
  </Maintenances></Maintenance>
</Values></Asset></Assets>"#;

fn slot(ingredient: &str, amount: &str) -> CostSlot {
    CostSlot {
        ingredient: ingredient.to_owned(),
        amount: amount.to_owned(),
    }
}

fn maint(product: &str, amount: &str) -> MaintenanceSlot {
    MaintenanceSlot {
        product: product.to_owned(),
        amount: amount.to_owned(),
    }
}

#[test]
fn farm_factory_costs_loads_slots_fallbacks_and_zero_clearing() {
    let costs = FarmFactoryCosts::from_asset_xml(SYNTHETIC_ASSET).unwrap();
    assert!(costs.africa);
    assert_eq!(costs.regions, "Africa");
    assert_eq!(costs.ingredients[0], slot("1010017", "100"));
    // Ingredient missing, Amount present -> region fallback material.
    assert_eq!(costs.ingredients[1], slot(MATERIAL_AFRICA[1], "15"));
    assert_eq!(MATERIAL_AFRICA[1], "114356");
    // Ingredient-only template entry is retained (original dropped it on save).
    assert_eq!(costs.ingredients[2], slot("1010205", ""));
    // Zero amount is cleared in the UI; ingredient remains.
    assert_eq!(costs.ingredients[3], slot("1010218", ""));
    assert_eq!(costs.ingredients[4], slot("1010207", "30"));
    assert_eq!(costs.ingredients[5], slot("1010202", "40"));
    assert_eq!(costs.maintenance[0], maint("1010117", "5"));
    assert_eq!(costs.maintenance[1], maint("1010017", ""));

    // Non-Africa assets use the default material list.
    let moderate = SYNTHETIC_ASSET.replace("Africa", "Moderate");
    let costs = FarmFactoryCosts::from_asset_xml(&moderate).unwrap();
    assert!(!costs.africa);
    assert_eq!(costs.ingredients[1].ingredient, MATERIAL_DEFAULT[1]);
    assert_eq!(MATERIAL_DEFAULT[1], "1010196");

    // $LIMIT1 / $LIMIT2 behaviour (source 51196, 51237-51254).
    let doc = Document::parse(SYNTHETIC_ASSET).unwrap();
    let limited = FarmFactoryCosts::from_document(&doc, 2, 0);
    assert_eq!(limited.ingredients[0], slot("1010017", "100"));
    assert_eq!(limited.ingredients[1], slot("114356", "15"));
    assert!(limited.ingredients[2].is_empty());
    assert!(limited.ingredients[5].is_empty());
    assert!(
        limited.maintenance[0].product.is_empty(),
        "LIMIT2=0 skips maintenance"
    );
    // limit 0 still reads one slot like the AutoIt For/ExitLoop construct.
    let one = FarmFactoryCosts::from_document(&doc, 0, 2);
    assert_eq!(one.ingredients[0], slot("1010017", "100"));
    assert!(one.ingredients[1].is_empty());
    assert_eq!(one.maintenance[0], maint("1010117", "5"));
}

#[test]
fn real_templates_load_costs() {
    let costs = StandaloneCosts::from_file(&template_601470()).unwrap();
    assert_eq!(costs.ingredients[0], slot("1010017", "25000"));
    assert_eq!(costs.ingredients[1], slot("1010196", "20"));
    assert_eq!(costs.ingredients[2], slot("1010205", "60"));
    assert_eq!(costs.ingredients[3], slot("1010218", "50"));
    assert_eq!(costs.ingredients[4], slot("1010207", "30"));
    assert_eq!(
        costs.ingredients[5],
        slot("1010202", ""),
        "sixth template item has no Amount"
    );

    let costs = StandaloneCosts::from_file(&template_118940()).unwrap();
    assert_eq!(costs.ingredients[0], slot("1010017", "120000"));
    assert_eq!(costs.ingredients[5], slot("1010202", "195"));

    // The panel loader accepts the same ModOps template (//Asset/Values/...).
    let bytes = fs::read(template_601470()).unwrap();
    let doc = Document::parse_bytes(&bytes).unwrap();
    let panel = FarmFactoryCosts::from_document(&doc, 6, 2);
    assert_eq!(panel.ingredients[0], slot("1010017", "25000"));
    assert_eq!(panel.ingredients[5], slot("1010202", ""));
    assert!(panel.regions.is_empty(), "601470 has no AssociatedRegions");
    assert!(panel.maintenance[0].product.is_empty());
}

const MODEL_OP: &str = r#"<ModOps><ModOp GUID="601470" Type="replace" Path="/"><Asset><Template>Public</Template><Values>
  <Standard><GUID>1500000001</GUID></Standard>
  <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
  <Maintenance>
    <IncomeCategory>AdministrationBuildings</IncomeCategory>
    <Maintenances><Item><Product>999</Product></Item></Maintenances>
    <MaintenanceAmountFactor>1</MaintenanceAmountFactor>
  </Maintenance>
</Values></Asset></ModOp></ModOps>"#;

#[test]
fn write_modop_costs_all_six_rewrites_cost_and_maintenance() {
    let mut doc = Document::parse(MODEL_OP).unwrap();
    let mut costs = FarmFactoryCosts::default();
    costs.ingredients[0] = slot("1010017", "100");
    costs.ingredients[1] = slot("1010196", "20");
    costs.ingredients[2] = slot("1010205", "60");
    costs.ingredients[3] = slot("1010218", "50");
    costs.ingredients[4] = slot("1010207", "30");
    costs.ingredients[5] = slot("", "99"); // amount without ingredient -> skipped
    costs.maintenance[0] = maint(SPECIAL_INACTIVE_PRODUCT, "10");
    costs.maintenance[1] = maint("1010117", "5");
    let options = CostWriteOptions {
        all_six: true,
        app_mode: CostAppMode::Other,
        influence_points: String::new(),
        influence_cost_type: "500".to_owned(),
        influence_cost_points: "120".to_owned(),
    };
    let report = write_modop_costs(&mut doc, &costs, &options).unwrap();
    assert_eq!(report.items_written, 5);
    assert_eq!(report.maintenance_written, 2);
    assert!(report.influence_cost_type_written);
    assert!(report.influence_cost_points_written);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("slot 6")),
        "{:?}",
        report.warnings
    );

    let out = doc.to_string();
    assert!(out.contains("<Standard><GUID>1500000001</GUID></Standard>"));
    assert!(out.contains("<AssociatedRegions>Moderate</AssociatedRegions>"));
    assert!(out.contains("<IncomeCategory>AdministrationBuildings</IncomeCategory>"));
    assert!(out.contains("<MaintenanceAmountFactor>1</MaintenanceAmountFactor>"));
    assert!(
        !out.contains("<Product>999</Product>"),
        "stale maintenance replaced"
    );
    assert!(!out.contains("<Ingredient></Ingredient>"));
    assert!(!out.contains("<Amount></Amount>"));

    let root = doc.root_element().unwrap();
    let values = doc.find_path(root, &["ModOp", "Asset", "Values"]).unwrap();
    let cost = doc.child(values, "Cost").unwrap();
    let costs_node = doc.child(cost, "Costs").unwrap();
    let items: Vec<_> = doc
        .child_elements(costs_node)
        .filter(|&child| doc.name(child) == Some("Item"))
        .collect();
    assert_eq!(items.len(), 5);
    assert_eq!(doc.child_text(items[0], "Ingredient").unwrap(), "1010017");
    assert_eq!(doc.child_text(items[0], "Amount").unwrap(), "100");
    assert_eq!(doc.child_text(cost, "InfluenceCostType").unwrap(), "500");
    assert_eq!(doc.child_text(cost, "InfluenceCostPoints").unwrap(), "120");

    let maintenance = doc.child(values, "Maintenance").unwrap();
    let maintenances = doc.child(maintenance, "Maintenances").unwrap();
    let items: Vec<_> = doc
        .child_elements(maintenances)
        .filter(|&child| doc.name(child) == Some("Item"))
        .collect();
    assert_eq!(items.len(), 2);
    assert_eq!(doc.child_text(items[0], "Product").unwrap(), "1010017");
    assert_eq!(doc.child_text(items[0], "Amount").unwrap(), "10");
    assert_eq!(doc.child_text(items[0], "InactiveAmount").unwrap(), "5");
    assert_eq!(doc.child_text(items[1], "Product").unwrap(), "1010117");
    assert_eq!(doc.child_text(items[1], "Amount").unwrap(), "5");
    assert!(doc.child(items[1], "InactiveAmount").is_none());

    // Round trip through the panel loader.
    let reloaded = FarmFactoryCosts::from_document(&doc, 6, 2);
    assert_eq!(reloaded.ingredients[0], slot("1010017", "100"));
    assert_eq!(reloaded.ingredients[4], slot("1010207", "30"));
    assert!(reloaded.ingredients[5].is_empty(), "slot 5 was not written");
    assert_eq!(reloaded.maintenance[0], maint("1010017", "10"));
    assert_eq!(reloaded.maintenance[1], maint("1010117", "5"));
}

#[test]
fn vehicle_costs_write_four_items_and_influence_points() {
    let mut doc = Document::parse(MODEL_OP).unwrap();
    let mut costs = FarmFactoryCosts::default();
    for (index, item) in costs.ingredients.iter_mut().enumerate() {
        *item = slot(&format!("101001{index}"), "10");
    }
    costs.maintenance[0] = maint("1010117", "3");
    let options = CostWriteOptions {
        all_six: false,
        app_mode: CostAppMode::Vehicle,
        influence_points: "500".to_owned(),
        influence_cost_type: "ShouldNotAppear".to_owned(),
        influence_cost_points: "ShouldNotAppear".to_owned(),
    };
    let report = write_modop_costs(&mut doc, &costs, &options).unwrap();
    assert_eq!(report.items_written, 4, "ALL=0 writes only slots 1-4");
    assert_eq!(report.maintenance_written, 0);
    assert!(report.influence_cost_points_written);
    assert!(!report.influence_cost_type_written);

    let out = doc.to_string();
    assert!(out.contains("<InfluenceCostPoints>500</InfluenceCostPoints>"));
    assert!(!out.contains("ShouldNotAppear"));
    assert!(
        out.contains("<Product>999</Product>"),
        "maintenance untouched when ALL=0"
    );
    let root = doc.root_element().unwrap();
    let values = doc.find_path(root, &["ModOp", "Asset", "Values"]).unwrap();
    let cost = doc.child(values, "Cost").unwrap();
    let costs_node = doc.child(cost, "Costs").unwrap();
    assert_eq!(
        doc.child_elements(costs_node)
            .filter(|&c| doc.name(c) == Some("Item"))
            .count(),
        4
    );
    assert_eq!(doc.child(cost, "InfluenceCostType"), None);
}

#[test]
fn all_six_with_empty_maintenance_clears_stale_block_without_empty_nodes() {
    let mut doc = Document::parse(MODEL_OP).unwrap();
    let mut costs = FarmFactoryCosts::default();
    costs.ingredients[0] = slot("1010017", "1");
    costs.ingredients[5] = slot("1010202", "2");
    let options = CostWriteOptions {
        all_six: true,
        app_mode: CostAppMode::Other,
        ..CostWriteOptions::default()
    };
    let report = write_modop_costs(&mut doc, &costs, &options).unwrap();
    assert_eq!(report.items_written, 2);
    assert_eq!(report.maintenance_written, 0);
    let out = doc.to_string();
    assert!(
        !out.contains("<Maintenances>"),
        "stale maintenance block removed"
    );
    assert!(out.contains("<IncomeCategory>AdministrationBuildings</IncomeCategory>"));
    assert!(!out.contains("<InfluenceCostType>"));
    assert!(!out.contains("<InfluenceCostPoints>"));

    // Without a pre-existing Maintenance element, none is invented.
    let mut fresh = Document::parse(
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\"><Asset><Values><Standard><GUID>1</GUID></Standard></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    let report = write_modop_costs(&mut fresh, &costs, &options).unwrap();
    assert_eq!(report.items_written, 2);
    assert!(!fresh.to_string().contains("<Maintenance"));
}

#[test]
fn write_modop_costs_reports_missing_paths() {
    let mut wrong = Document::parse("<Assets/>").unwrap();
    assert!(matches!(
        write_modop_costs(
            &mut wrong,
            &FarmFactoryCosts::default(),
            &CostWriteOptions::default()
        ),
        Err(CostError::MissingElement("ModOps"))
    ));
    let mut no_values =
        Document::parse("<ModOps><ModOp GUID=\"1\"><Asset/></ModOp></ModOps>").unwrap();
    assert!(matches!(
        write_modop_costs(
            &mut no_values,
            &FarmFactoryCosts::default(),
            &CostWriteOptions::default()
        ),
        Err(CostError::MissingElement("Values"))
    ));
}

#[test]
fn standalone_costs_write_preserves_other_nodes_and_skips_invalid_slots() {
    let mut doc = Document::parse(
        r#"<ModOps><!-- top comment --><ModOp GUID="1" Type="replace" Path="/"><Asset><Values><Cost>
  <InfluenceCostType>Money</InfluenceCostType>
  <Costs><Item><Ingredient>1</Ingredient><Amount>2</Amount></Item></Costs>
  <!-- cost comment -->
</Cost><Standard><GUID>7</GUID></Standard></Values></Asset></ModOp></ModOps>"#,
    )
    .unwrap();
    let mut costs = StandaloneCosts::default();
    costs.ingredients[0] = slot("1010017", "25000");
    costs.ingredients[1] = slot("0", "5");
    costs.ingredients[2] = slot("1010205", "0");
    costs.ingredients[3] = slot("abc", "");
    costs.ingredients[5] = slot("1010202", "");
    let report = costs.write_document(&mut doc).unwrap();
    assert_eq!(
        report.items_written, 3,
        "slots 0, 2 and 5 are written; slots 1 and 3 skipped; slot 4 empty"
    );
    assert_eq!(report.skipped_slots, vec![1, 3]);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("slot 3")),
        "{:?}",
        report.warnings
    );
    let out = doc.to_string();
    assert!(out.contains("<!-- top comment -->"));
    assert!(out.contains("<!-- cost comment -->"));
    assert!(out.contains("<InfluenceCostType>Money</InfluenceCostType>"));
    assert!(out.contains("<GUID>7</GUID>"));
    assert!(!out.contains("<Ingredient>1</Ingredient>"));
    assert!(out.contains("<Ingredient>1010017</Ingredient><Amount>25000</Amount>"));
    assert!(out.contains("<Ingredient>1010205</Ingredient>"));
    assert!(out.contains("<Ingredient>1010202</Ingredient>"));
    let reloaded = StandaloneCosts::from_document(&doc);
    assert_eq!(reloaded.ingredients[0], slot("1010017", "25000"));
    assert_eq!(reloaded.ingredients[1], slot("1010205", ""));
    assert_eq!(reloaded.ingredients[2], slot("1010202", ""));
    assert!(reloaded.ingredients[3].is_empty());

    let mut no_cost = Document::parse("<ModOps><ModOp/></ModOps>").unwrap();
    assert!(matches!(
        StandaloneCosts::default().write_document(&mut no_cost),
        Err(CostError::MissingElement("Cost"))
    ));
}

#[test]
fn standalone_roundtrip_on_real_template_with_beautify() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("601470 [Speicherstadt].xml");
    fs::copy(template_601470(), &target).unwrap();
    let original = fs::read_to_string(&target).unwrap();

    let mut costs = StandaloneCosts::from_file(&target).unwrap();
    costs.ingredients[1] = slot("1010196", "25");
    costs.ingredients[4] = slot("", "");
    costs.ingredients[5] = slot("1010202", "5");
    let report = costs.save_to_file(&target, true).unwrap();
    assert_eq!(report.items_written, 5);
    assert!(report.skipped_slots.is_empty());

    let saved = fs::read_to_string(&target).unwrap();
    assert_ne!(saved, original);
    assert!(!saved.contains("<Ingredient></Ingredient>"));
    assert!(
        saved.starts_with("<ModOps>") || saved.starts_with("<?xml"),
        "{saved:.80}"
    );
    // Beautify indents nested elements with leading spaces on their own lines.
    assert!(saved.contains("\n") && saved.contains("  <ModOp"));
    let doc = Document::parse(&saved).unwrap();
    assert!(doc.is_well_formed());
    let root = doc.root_element().unwrap();
    assert_eq!(
        doc.path_text(root, &["ModOp", "Asset", "Template"])
            .unwrap(),
        "DocklandMain"
    );
    assert_eq!(
        doc.path_text(
            root,
            &["ModOp", "Asset", "Values", "Maintenance", "IncomeCategory"]
        )
        .unwrap(),
        "AdministrationBuildings"
    );
    assert!(
        doc.find_path(root, &["ModOp", "Asset", "Values", "Dockland"])
            .is_some()
    );
    let values = doc.find_path(root, &["ModOp", "Asset", "Values"]).unwrap();
    let cost = doc.child(values, "Cost").unwrap();
    let costs_node = doc.child(cost, "Costs").unwrap();
    let items: Vec<_> = doc
        .child_elements(costs_node)
        .filter(|&child| doc.name(child) == Some("Item"))
        .collect();
    assert_eq!(items.len(), 5, "slot 5 (1010207) removed");
    assert_eq!(doc.child_text(items[4], "Ingredient").unwrap(), "1010202");
    assert_eq!(doc.child_text(items[4], "Amount").unwrap(), "5");

    let reloaded = StandaloneCosts::from_file(&target).unwrap();
    assert_eq!(reloaded.ingredients[0], slot("1010017", "25000"));
    assert_eq!(reloaded.ingredients[1], slot("1010196", "25"));
    assert_eq!(reloaded.ingredients[2], slot("1010205", "60"));
    assert_eq!(reloaded.ingredients[3], slot("1010218", "50"));
    assert_eq!(reloaded.ingredients[4], slot("1010202", "5"));
    assert!(reloaded.ingredients[5].is_empty());
    assert!(Document::parse(&saved).unwrap().is_well_formed());
}

#[test]
fn cost_editor_load_save_restore_and_errors() {
    let dir = tempfile::tempdir().unwrap();
    let current = dir.path().join("118940 [Forschungsinstitut].xml");
    fs::copy(template_118940(), &current).unwrap();

    let mut editor = CostEditor::default();
    assert!(matches!(editor.save(false), Err(CostError::NoTargetFile)));
    editor.load(&current).unwrap();
    assert_eq!(editor.file.as_deref(), Some(current.as_path()));
    assert_eq!(editor.costs.ingredients[0], slot("1010017", "120000"));
    assert!(editor.set_cost(0, "1010017", "999"));
    assert!(editor.set_ingredient(1, "1010196"));
    assert!(!editor.set_cost(99, "1", "1"));
    editor.save(true).unwrap();
    assert_eq!(
        StandaloneCosts::from_file(&current).unwrap().ingredients[0],
        slot("1010017", "999")
    );

    let templates = editor_files().join("TradeContractFeature");
    let report = editor.restore_defaults("601470", &templates).unwrap();
    assert_eq!(report.items_written, 6);
    let restored = StandaloneCosts::from_file(&current).unwrap();
    assert_eq!(
        restored,
        StandaloneCosts::from_file(&template_601470()).unwrap()
    );
    assert_eq!(editor.costs, restored);
    let text = fs::read_to_string(&current).unwrap();
    assert!(
        text.contains("<Attackable>"),
        "non-cost sections of the current file kept"
    );

    assert!(matches!(
        editor.restore_defaults("does-not-exist", &templates),
        Err(CostError::TemplateNotFound(_))
    ));
    assert!(matches!(
        editor.restore_defaults("601470", &dir.path().join("missing")),
        Err(CostError::Io { .. })
    ));
    assert_eq!(
        resolve_default_template(
            &template_601470().to_string_lossy(),
            &dir.path().join("missing")
        )
        .unwrap(),
        template_601470()
    );
    assert_eq!(
        resolve_default_template("601470", &templates).unwrap(),
        template_601470()
    );
    assert_eq!(
        resolve_default_template("118940", &editor_files().join("Godlike")).unwrap(),
        template_118940()
    );
}

#[test]
fn cost_panel_layout_constants_match_source() {
    assert_eq!(COST_PANEL_LAYOUT.title, "Costs");
    assert_eq!(COST_PANEL_LAYOUT.group_width, 212);
    assert_eq!(COST_PANEL_LAYOUT.group_height, 164);
    assert_eq!(COST_PANEL_LAYOUT.icon_size, 28);
    assert_eq!(COST_PANEL_LAYOUT.restore_bitmap, "bt_reload.bmp");
    assert_eq!(COST_PANEL_LAYOUT.save_tooltip, "Save settings");
    assert_eq!(inactive_amount("10"), "5");
}
