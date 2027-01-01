//! Integration tests for the Product editor population/demand module
//! (`product_demand.rs`): `REFRESHDEMAND`, `REFRESHDEMANDVALUES`,
//! `SAVEDEMANDVALUES`, `DEMANDSUPPLYSUM`, `RESIDENTSMAX`, `GET*NEEDS`,
//! `ADDCONSUMER`/`DELCONSUMER`/`RESETPOPULATION`, `SAVEDEMANDDATA` and the
//! `$DEFPOPULATION` preview glue.
//!
//! Fixtures are temporary copies of the shipped `EditorFiles/Population`
//! directory plus synthetic XML; the shipped `ModTool_5.5/` tree is only ever
//! read.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use modtool_core::asset_xml::{Document, NodeId};
use modtool_gui::data::texts::GameTexts;
use modtool_gui::editors::product::ProductApp;
use modtool_gui::editors::product::demand::{
    self, COL_BACKCOLOR, COL_GREEN, COL_RED, COL_YELLOW, DemandCategory, DemandControlsState,
    DemandDataItem, DemandDataModOp, DemandDataPlan, DemandInputValues, GroupNeeds, IMAGE_DELETE,
    IMAGE_DELETE_DISABLED, NEED_FILES, NEED_POPULATION_GUIDS, PopulationDemandEditor,
    RATE_IMAGE_DOWN1, RATE_IMAGE_DOWN1_DISABLED, RATE_IMAGE_DOWN2, RATE_IMAGE_DOWN2_DISABLED,
    RATE_IMAGE_UP1, RATE_IMAGE_UP1_DISABLED, RATE_IMAGE_UP2, RATE_IMAGE_UP2_DISABLED,
};
use modtool_gui::program::app::{EditorKind, LaunchOptions};
use modtool_gui::program::resources::Resources;
use modtool_gui::ui::form::Lang;
use modtool_gui::ui::native::UiEvent;
use modtool_gui::windows::demand_ui::{
    self, DemandLayout, DemandsDatabase, POPVAL_AMOUNT, POPVAL_HAPPINESSVALUE, POPVAL_HEATVALUE,
    POPVAL_MONEYVALUE, POPVAL_NOWEIGHTPOPULATIONCOUNT, POPVAL_SUPPLYWEIGHT, PreviewHighlight,
    SupplyBalance, ensure_population_copy, population_building_path,
};

// ---------------------------------------------------------------------------
// Fixture helpers
// ---------------------------------------------------------------------------

fn shipped_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool")
}

fn copy_dir_all(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            copy_dir_all(&path, &destination.join(entry.file_name()));
        } else {
            fs::copy(&path, destination.join(entry.file_name())).unwrap();
        }
    }
}

fn write_texts(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    let english = [
        ("15000000", "Farmers"),
        ("15000001", "Workers"),
        ("15000002", "Artisans"),
        ("15000003", "Engineers"),
        ("15000004", "Investors"),
        ("118745", "Scholars"),
        ("15000005", "Jornaleros"),
        ("15000006", "Obreros"),
        ("112642", "Explorers"),
        ("112643", "Technicians"),
        ("114329", "Shepherds"),
        ("114330", "Elders"),
        ("601379", "Tourists"),
        ("120020", "Marketplace"),
        ("1010200", "Fish"),
        ("1010216", "Schnapps"),
        ("1010237", "Work Clothes"),
        ("1010349", "Pub"),
        ("114890", "Canteen"),
        ("112705", "Pemmican"),
        ("112702", "Oil Lamps"),
        ("112708", "Heat"),
        ("112701", "Sleeping Bags"),
    ];
    let german = [
        ("15000000", "Bauern"),
        ("15000001", "Arbeiter"),
        ("15000002", "Handwerker"),
        ("15000003", "Ingenieure"),
        ("15000004", "Investoren"),
        ("118745", "Gelehrte"),
        ("15000005", "Jornaleros"),
        ("15000006", "Obreros"),
        ("112642", "Entdecker"),
        ("112643", "Techniker"),
        ("114329", "Hirten"),
        ("114330", "Älteste"),
        ("601379", "Touristen"),
        ("120020", "Markt"),
        ("1010200", "Fische"),
        ("1010216", "Schnaps"),
        ("1010237", "Arbeitskleidung"),
        ("1010349", "Wirtshaus"),
        ("114890", "Kantine"),
        ("112705", "Pemmikan"),
        ("112702", "Öllampen"),
        ("112708", "Wärme"),
        ("112701", "Schlafsäcke"),
    ];
    let render = |rows: &[(&str, &str)]| {
        let mut xml = String::from("<TextExport><Texts>");
        for (guid, text) in rows {
            xml.push_str(&format!(
                "<Text><GUID>{guid}</GUID><Text>{text}</Text></Text>"
            ));
        }
        xml.push_str("</Texts></TextExport>");
        xml
    };
    fs::write(dir.join("texts_english.xml"), render(&english)).unwrap();
    fs::write(dir.join("texts_german.xml"), render(&german)).unwrap();
}

struct Fixture {
    _temp: tempfile::TempDir,
    app: PathBuf,
    layout: DemandLayout,
    resources: Resources,
}

/// Temporary ModTool layout with a copy of the shipped
/// `EditorFiles/Population` fixture, synthetic texts and the shipped `res/`
/// bitmaps (read-only). The shipped tree itself is never a layout.
fn fixture() -> Option<Fixture> {
    let source = shipped_root().join("EditorFiles/Population");
    let res = shipped_root().join("res");
    if !source.is_dir() || !res.is_dir() {
        return None;
    }
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    copy_dir_all(&source, &app.join("EditorFiles/Population"));
    let texts_dir = temp.path().join("texts");
    write_texts(&texts_dir);
    let layout = DemandLayout::new(&app);
    let resources = Resources::discover(
        None,
        Some(&res),
        Some(&app.join("EditorFiles")),
        Some(&texts_dir),
        Some(&app),
    );
    Some(Fixture {
        _temp: temp,
        app,
        layout,
        resources,
    })
}

fn editor_for(f: &Fixture, product: &str) -> PopulationDemandEditor {
    let mut editor = PopulationDemandEditor::new(f.layout.clone());
    editor.reload_texts(&f.resources, Lang::English);
    editor.set_product_guid(product);
    editor
}

fn select_and_load(
    editor: &mut PopulationDemandEditor,
    population: &str,
) -> Result<Option<demand::DemandValuesView>, String> {
    if !editor.select_population(population) {
        return Ok(None);
    }
    editor.refresh_demand_values().map(Some)
}

fn guids(list: &str) -> Vec<String> {
    list.split(';')
        .map(str::trim)
        .filter(|guid| !guid.is_empty())
        .map(str::to_owned)
        .collect()
}

/// What the demands file and the building file say about a population.
struct Demands {
    basics: Vec<String>,
    luxuries: Vec<String>,
    supply_sum: i64,
    residents_max: i64,
}

fn demands_of(editor: &PopulationDemandEditor, population: &str) -> Result<Demands, String> {
    let layout = editor.layout();
    let db = DemandsDatabase::load(&layout.working_demands_path())?;
    let products = |inputs: Vec<&demand_ui::PopulationInput>| {
        inputs.iter().map(|input| input.product.clone()).collect()
    };
    Ok(Demands {
        basics: products(db.preview_basics(population)),
        luxuries: products(db.preview_luxuries(population)),
        supply_sum: db.demand_supply_sum(population),
        residents_max: demand_ui::residents_max(layout, population),
    })
}

fn snapshot_tree(root: &Path) -> BTreeMap<String, (Vec<u8>, SystemTime)> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, (Vec<u8>, SystemTime)>) {
        let mut entries: Vec<_> = fs::read_dir(dir).unwrap().flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let metadata = fs::metadata(&path).unwrap();
            if metadata.is_dir() {
                walk(root, &path, out);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.insert(
                    relative,
                    (fs::read(&path).unwrap(), metadata.modified().unwrap()),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn parse_valid_xml(bytes: &[u8]) -> Document {
    let doc = Document::parse_bytes(bytes).expect("valid XML");
    assert!(doc.is_well_formed(), "XML must be well-formed");
    doc
}

/// First `<Item>` under the population asset (`Values/Standard/GUID`) with
/// `<Product>` equal to `product`.
fn item_element(doc: &Document, population: &str, product: &str) -> Option<NodeId> {
    for asset in doc.descendants_named(doc.root(), "Asset") {
        let is_population = doc
            .find_path(asset, &["Values", "Standard", "GUID"])
            .and_then(|guid| doc.text_content(guid))
            .is_some_and(|text| text.trim() == population);
        if !is_population {
            continue;
        }
        let inputs = doc.find_path(asset, &["Values", "PopulationLevel7", "PopulationInputs"])?;
        for item in doc.children_named(inputs, "Item") {
            if doc
                .child_text(item, "Product")
                .is_some_and(|text| text.trim() == product)
            {
                return Some(item);
            }
        }
    }
    None
}

fn item_child_names(doc: &Document, item: NodeId) -> Vec<String> {
    doc.children(item)
        .filter_map(|child| doc.name(child).map(str::to_owned))
        .collect()
}

/// Byte range of the `<!-- START <guid> … -->` … `<!-- END <guid> … -->`
/// asset block in the raw demands XML.
/// The part of one population. BeautifyXML sets new line breaks everywhere, so
/// they do not count.
fn asset_block(text: &str, guid: &str) -> String {
    let start_marker = format!("<!-- START {guid} ");
    let end_marker = format!("<!-- END {guid} ");
    let start = text
        .find(&start_marker)
        .unwrap_or_else(|| panic!("missing start marker for {guid}"));
    let tail = &text[start..];
    let end_rel = tail
        .find(&end_marker)
        .unwrap_or_else(|| panic!("missing end marker for {guid}"));
    let end = start + end_rel + tail[end_rel..].find("-->").expect("end marker close") + 3;
    text[start..end].split_whitespace().collect()
}

// ---------------------------------------------------------------------------
// 1. REFRESHDEMAND: rows, labels, colours, column widths, German texts
// ---------------------------------------------------------------------------

#[test]
fn shipped_fixture_refresh_population_levels_builds_rows_and_labels() {
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "1010200");
    assert!(editor.rows().is_empty());
    assert_eq!(editor.selected_population(), None);
    assert_eq!(editor.category(), DemandCategory::SelectPopulation);
    assert_eq!(editor.controls_state(), DemandControlsState::default());

    // Product 1010200 (Fish) is consumed by Farmers (15000000) and Workers
    // (15000001), in $POPPOPULATIONGUIDS order.
    let report = editor.refresh_demand().unwrap();
    assert_eq!(report.column_widths, [80, 0, 80]);
    assert!(report.warnings.is_empty());
    assert_eq!(report.rows.len(), 2);
    assert_eq!(report.selected_population.as_deref(), Some("15000000"));
    let farmers = &report.rows[0];
    assert_eq!(farmers.population_guid, "15000000");
    assert_eq!(farmers.name, "Farmers");
    assert_eq!((farmers.sum, farmers.max), (10, 10));
    assert_eq!(farmers.balance, SupplyBalance::Equal);
    assert!(farmers.balance == SupplyBalance::Equal);
    assert_eq!(farmers.text, "10/10");
    assert_eq!(farmers.colour, None);
    assert_eq!(farmers.cells(), ["Farmers", "15000000", "10/10"]);
    let workers = &report.rows[1];
    assert_eq!(workers.population_guid, "15000001");
    assert_eq!(workers.name, "Workers");
    assert_eq!((workers.sum, workers.max), (20, 20));
    assert_eq!(workers.text, "20/20");
    assert_eq!(workers.colour, None);
    assert_eq!(editor.selected_population(), Some("15000000"));
    assert_eq!(editor.rows(), report.rows);
    assert_eq!(editor.row("15000001"), Some(workers));
    assert_eq!(editor.row("nope"), None);

    // rows() hands out an owned copy.
    let mut cloned = editor.rows();
    cloned.clear();
    assert_eq!(editor.rows().len(), 2);

    // Controls after REFRESHDEMAND (selection auto-picked, not abstract).
    let controls = editor.controls_state();
    assert!(controls.inputs_enabled);
    assert!(controls.amount_enabled);
    assert!(controls.rate_buttons_enabled);
    assert!(controls.delete_enabled);
    assert_eq!(controls.rate_down1_image, RATE_IMAGE_DOWN1);
    assert_eq!(controls.rate_down2_image, RATE_IMAGE_DOWN2);
    assert_eq!(controls.rate_up1_image, RATE_IMAGE_UP1);
    assert_eq!(controls.rate_up2_image, RATE_IMAGE_UP2);
    assert_eq!(controls.delete_image, IMAGE_DELETE);

    // REFRESHDEMANDVALUES reloads the selected (first) row: Farmers Fish
    // amount is 2400, not the 1200 of the last row.
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(editor.value(POPVAL_AMOUNT), "2400");
    assert_eq!(view.population_guid.as_deref(), Some("15000000"));
    assert_eq!(view.category, DemandCategory::Basics);

    // 1010213 is consumed by Workers, Artisans and Tourists.
    editor.set_product_guid("1010213");
    let report = editor.refresh_demand().unwrap();
    let guids: Vec<&str> = report
        .rows
        .iter()
        .map(|row| row.population_guid.as_str())
        .collect();
    assert_eq!(guids, ["15000001", "15000002", "601379"]);
    let names: Vec<&str> = report.rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["Workers", "Artisans", "Tourists"]);
    let sums: Vec<(i64, i64)> = report.rows.iter().map(|row| (row.sum, row.max)).collect();
    assert_eq!(sums, [(20, 20), (30, 30), (500, 500)]);
    let texts: Vec<&str> = report.rows.iter().map(|row| row.text.as_str()).collect();
    assert_eq!(texts, ["20/20", "30/30", "500/500"]);
    assert!(report.rows.iter().all(|row| row.colour.is_none()));
    assert_eq!(report.selected_population.as_deref(), Some("15000001"));
    assert_eq!(editor.demand_supply_sum("15000000").unwrap(), 10);
    assert_eq!(editor.demand_supply_sum("15000001").unwrap(), 20);
    assert_eq!(editor.demand_supply_sum("601379").unwrap(), 500);
    assert_eq!(editor.demand_supply_sum("nope").unwrap(), 0);

    // Unknown product → empty list, no selection.
    editor.set_product_guid("99999999");
    let report = editor.refresh_demand().unwrap();
    assert!(report.rows.is_empty());
    assert_eq!(report.selected_population, None);
    assert_eq!(editor.selected_population(), None);

    // German TEXTFORID labels.
    let mut german = PopulationDemandEditor::new(f.layout.clone());
    german.reload_texts(&f.resources, Lang::German);
    german.set_product_guid("1010200");
    let report = german.refresh_demand().unwrap();
    let names: Vec<&str> = report.rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["Bauern", "Arbeiter"]);
    assert_eq!(german.row("15000000").unwrap().name, "Bauern");
}

// ---------------------------------------------------------------------------
// 2. REFRESHDEMANDVALUES: inputs, controls, category, Tourists ×20
// ---------------------------------------------------------------------------

#[test]
fn refresh_demand_values_loads_inputs_controls_and_category() {
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "1010200");
    editor.refresh_demand().unwrap();

    // Farmers Fish (15000000): Basics, all fields loaded from the item.
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.population_guid.as_deref(), Some("15000000"));
    assert_eq!(view.category, DemandCategory::Basics);
    assert!(view.notes.is_empty());
    assert_eq!(view.values.amount, "2400");
    assert_eq!(view.values.supply_weight, "3");
    assert_eq!(view.values.money_value, "10");
    assert_eq!(view.values.happiness_value, "");
    assert_eq!(view.values.full_weight_population_count, "100");
    assert_eq!(view.values.no_weight_population_count, "49");
    assert_eq!(view.values.heat_value, "");
    assert_eq!(view.values.required_floor_level, "");
    assert_eq!(view.values.required_to_be_building, "");
    assert_eq!(editor.values(), &view.values);
    assert!(view.controls.inputs_enabled);
    assert!(view.controls.amount_enabled);
    assert!(view.controls.rate_buttons_enabled);
    assert!(view.controls.delete_enabled);
    assert_eq!(view.controls.rate_down1_image, RATE_IMAGE_DOWN1);
    assert_eq!(view.controls.delete_image, IMAGE_DELETE);
    assert_eq!(editor.category(), DemandCategory::Basics);

    // DemandInputValues indices: 1..=9 are editable, 0/10 are not.
    let mut values = DemandInputValues::default();
    assert!(!values.set(0, "x"));
    assert!(!values.set(10, "x"));
    assert!(values.set(POPVAL_SUPPLYWEIGHT, "2"));
    assert!(values.set(9, "24792"));
    assert_eq!(values.get(POPVAL_SUPPLYWEIGHT), "2");
    assert_eq!(values.get(9), "24792");
    assert_eq!(values.get(0), "");
    assert_eq!(values.get(10), "");
    assert!(!values.is_empty());
    values.clear();
    assert!(values.is_empty());
    assert!(!editor.set_value(0, "x"));
    assert_eq!(editor.value(0), "");
    assert_eq!(editor.value(10), "");

    // $CISABSTRACT: amount + rate buttons disabled (`*_d` images), delete
    // still active, other inputs still enabled, values loaded unchanged.
    editor.set_abstract(true);
    let view = editor.refresh_demand_values().unwrap();
    assert!(view.controls.inputs_enabled);
    assert!(!view.controls.amount_enabled);
    assert!(!view.controls.rate_buttons_enabled);
    assert!(view.controls.delete_enabled);
    assert_eq!(view.controls.rate_down1_image, RATE_IMAGE_DOWN1_DISABLED);
    assert_eq!(view.controls.rate_down2_image, RATE_IMAGE_DOWN2_DISABLED);
    assert_eq!(view.controls.rate_up1_image, RATE_IMAGE_UP1_DISABLED);
    assert_eq!(view.controls.rate_up2_image, RATE_IMAGE_UP2_DISABLED);
    assert_eq!(view.controls.delete_image, IMAGE_DELETE);
    assert_eq!(view.values.amount, "2400");
    editor.set_abstract(false);

    // Workers Fish: 0.0008333334 → 1200.
    assert!(editor.select_population("15000001"));
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.population_guid.as_deref(), Some("15000001"));
    assert_eq!(view.category, DemandCategory::Basics);
    assert_eq!(view.values.amount, "1200");
    assert_eq!(view.values.supply_weight, "3");
    assert_eq!(view.values.money_value, "10");
    assert_eq!(view.values.full_weight_population_count, "");
    assert_eq!(view.values.no_weight_population_count, "");

    // click handler 81811: select + load in one step.
    let view = select_and_load(&mut editor, "15000000").unwrap().unwrap();
    assert_eq!(view.values.amount, "2400");
    assert_eq!(editor.values().money_value, "10");
    assert!(select_and_load(&mut editor, "nope").unwrap().is_none());
    assert_eq!(editor.selected_population(), Some("15000000"));

    // Schnapps (1010216) on Farmers: HappinessValue present → Luxury.
    editor.set_product_guid("1010216");
    editor.refresh_demand().unwrap();
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.population_guid.as_deref(), Some("15000000"));
    assert_eq!(view.category, DemandCategory::Luxury);
    assert_eq!(view.values.amount, "1800");
    assert_eq!(view.values.supply_weight, "");
    assert_eq!(view.values.money_value, "30");
    assert_eq!(view.values.happiness_value, "8");
    assert_eq!(view.values.full_weight_population_count, "150");
    assert_eq!(view.values.no_weight_population_count, "99");
    assert_eq!(view.values.heat_value, "");

    // Explorers (112642) Schnapps: money/full/noWeight/heat loaded, no
    // SupplyWeight and no HappinessValue → Basics per 50266–50270.
    editor.refresh_demand().unwrap();
    let rows = editor.rows();
    let guids: Vec<&str> = rows
        .iter()
        .map(|row| row.population_guid.as_str())
        .collect();
    assert_eq!(
        guids,
        ["15000000", "15000001", "15000005", "112642", "112643"]
    );
    assert!(editor.select_population("112642"));
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.category, DemandCategory::Basics);
    assert_eq!(view.values.amount, "4000");
    assert_eq!(view.values.money_value, "35");
    assert_eq!(view.values.full_weight_population_count, "500");
    assert_eq!(view.values.no_weight_population_count, "499");
    assert_eq!(view.values.heat_value, "12");
    assert_eq!(view.values.happiness_value, "");
    assert_eq!(view.values.supply_weight, "");

    // Tourists (601379) 1010213: 0.008333333 → Round(1/x) = 120, ×20 = 2400.
    editor.set_product_guid("1010213");
    editor.refresh_demand().unwrap();
    let view = select_and_load(&mut editor, "601379").unwrap().unwrap();
    assert_eq!(view.category, DemandCategory::Basics);
    assert_eq!(view.values.amount, "2400");
    assert_eq!(view.values.supply_weight, "55");
    assert_eq!(view.values.money_value, "55");
    assert_eq!(view.values.full_weight_population_count, "30");
    assert_eq!(view.values.no_weight_population_count, "29");

    // Tourists 1010247: 0.01666667 → 60 ×20 = 1200; HappinessValue 3 → Luxury.
    editor.set_product_guid("1010247");
    editor.refresh_demand().unwrap();
    let view = select_and_load(&mut editor, "601379").unwrap().unwrap();
    assert_eq!(view.category, DemandCategory::Luxury);
    assert_eq!(view.values.amount, "1200");
    assert_eq!(view.values.money_value, "120");
    assert_eq!(view.values.happiness_value, "3");
    assert_eq!(view.values.full_weight_population_count, "75");
    assert_eq!(view.values.no_weight_population_count, "49");
    assert_eq!(view.values.supply_weight, "");

    // No rows → "Select a population" state (50205–50219).
    editor.set_product_guid("99999999");
    editor.refresh_demand().unwrap();
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.population_guid, None);
    assert_eq!(view.category, DemandCategory::SelectPopulation);
    assert_eq!(view.controls, DemandControlsState::default());
    assert!(view.notes.is_empty());
    assert!(!view.controls.inputs_enabled);
    assert!(!view.controls.amount_enabled);
    assert!(!view.controls.rate_buttons_enabled);
    assert!(!view.controls.delete_enabled);
    assert_eq!(view.controls.rate_down1_image, RATE_IMAGE_DOWN1_DISABLED);
    assert_eq!(view.controls.rate_down2_image, RATE_IMAGE_DOWN2_DISABLED);
    assert_eq!(view.controls.rate_up1_image, RATE_IMAGE_UP1_DISABLED);
    assert_eq!(view.controls.rate_up2_image, RATE_IMAGE_UP2_DISABLED);
    assert_eq!(view.controls.delete_image, IMAGE_DELETE_DISABLED);
    assert_eq!(editor.category(), DemandCategory::SelectPopulation);

    // Translated captions (GUI_TRANSLATE keys).
    assert_eq!(
        DemandCategory::SelectPopulation.label(Lang::English),
        "Select a population"
    );
    assert_eq!(DemandCategory::Basics.label(Lang::English), "Basics");
    assert_eq!(DemandCategory::Luxury.label(Lang::English), "Luxury");
    assert_eq!(
        DemandCategory::SelectPopulation.label(Lang::German),
        "Wähle Bevölkerung"
    );
    assert_eq!(
        DemandCategory::Basics.label(Lang::German),
        "Grundbedürfnisse"
    );
    assert_eq!(
        DemandCategory::Luxury.label(Lang::German),
        "Luxusbedürfnisse"
    );
    assert_eq!(DemandCategory::Basics.label_key(), "Basics");
    assert_eq!(DemandCategory::Luxury.label_key(), "Luxury");
    assert_eq!(
        DemandCategory::SelectPopulation.label_key(),
        "Select a population"
    );
}

// ---------------------------------------------------------------------------
// 3. RESIDENTSMAX read/write + row colour rules
// ---------------------------------------------------------------------------

#[test]
fn residents_max_read_write_and_row_colours() {
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "1010200");
    editor.refresh_demand().unwrap();
    let temp_building = f.app.join("Temp/Population/1010343 [Bauernhaus].xml");
    let shipped_building = shipped_root().join("EditorFiles/Population/1010343 [Bauernhaus].xml");
    assert_eq!(
        population_building_path(&f.layout, "15000000"),
        Some(temp_building.clone())
    );
    assert_eq!(editor.residents_max("15000000"), 10);
    assert_eq!(editor.residents_max("15000000"), 10);
    assert_eq!(editor.residents_max("nope"), 0);
    assert_eq!(editor.residents_max("15000001"), 20);

    // Write new max: returns the old value, edits only the temp copy.
    let old = editor.set_residents_max("15000000", "5").unwrap();
    assert_eq!(old, 10);
    assert_eq!(editor.residents_max("15000000"), 5);
    let temp_text = fs::read_to_string(&temp_building).unwrap();
    assert!(
        temp_text.contains("<ResidentMax>5</ResidentMax>"),
        "{temp_text}"
    );
    let shipped_text = fs::read_to_string(&shipped_building).unwrap();
    assert!(
        shipped_text.contains("<ResidentMax>10</ResidentMax>"),
        "shipped fixture must stay untouched: {shipped_text}"
    );
    // REFRESHDEMAND: 10 > 5 → yellow, text "sum/max" (no "(!)").
    let report = editor.refresh_demand().unwrap();
    assert_eq!((report.rows[0].sum, report.rows[0].max), (10, 5));
    assert_eq!(report.rows[0].balance, SupplyBalance::Over);
    assert_eq!(report.rows[0].text, "10/5");
    assert_eq!(report.rows[0].colour, Some(COL_YELLOW));
    assert_eq!(report.rows[1].colour, None);

    // 10 < 20 → red; equal → no explicit colour.
    assert_eq!(editor.set_residents_max("15000000", "20").unwrap(), 5);
    let report = editor.refresh_demand().unwrap();
    assert_eq!((report.rows[0].sum, report.rows[0].max), (10, 20));
    assert_eq!(report.rows[0].balance, SupplyBalance::Under);
    assert_eq!(report.rows[0].text, "10/20");
    assert_eq!(report.rows[0].colour, Some(COL_RED));
    // Empty $SET is read-only (source `If $SET <> ""`, 50291).
    let before = fs::read(&temp_building).unwrap();
    assert_eq!(editor.set_residents_max("15000000", "").unwrap(), 20);
    assert_eq!(fs::read(&temp_building).unwrap(), before);
    assert_eq!(editor.residents_max("15000000"), 20);

    // $IDDBLCLK = 952 flow (71615–71625): set selected + REFRESHDEMAND(0).
    let report = editor.set_selected_residents_max("12").unwrap();
    assert_eq!(report.rows[0].max, 12);
    assert_eq!(report.rows[0].balance, SupplyBalance::Under);
    assert_eq!(report.rows[0].text, "10/12");
    assert_eq!(report.rows[0].colour, Some(COL_RED));
    assert_eq!(report.selected_population.as_deref(), Some("15000000"));
    assert_eq!(editor.selected_population(), Some("15000000"));
    let temp_text = fs::read_to_string(&temp_building).unwrap();
    assert!(
        temp_text.contains("<ResidentMax>12</ResidentMax>"),
        "{temp_text}"
    );
    assert!(
        fs::read_to_string(&shipped_building)
            .unwrap()
            .contains("<ResidentMax>10</ResidentMax>")
    );

    // Selecting Workers and using the selected-set handler affects only it.
    assert!(editor.select_population("15000001"));
    let report = editor.set_selected_residents_max("25").unwrap();
    assert_eq!(report.rows[0].max, 12);
    assert_eq!(report.rows[1].max, 25);
    assert_eq!(report.rows[1].sum, 20);
    assert_eq!(report.rows[1].balance, SupplyBalance::Under);
    assert_eq!(report.rows[1].text, "20/25");
    assert_eq!(report.rows[1].colour, Some(COL_RED));
    assert_eq!(report.selected_population.as_deref(), Some("15000000"));

    // Missing building file: warning, max 0, setter error.
    fs::remove_file(&temp_building).unwrap();
    let report = editor.refresh_demand().unwrap();
    assert_eq!(report.rows[0].max, 0);
    assert_eq!(report.rows[0].balance, SupplyBalance::Over);
    assert_eq!(report.rows[0].colour, Some(COL_YELLOW));
    assert_eq!(report.rows[0].text, "10/0");
    assert_eq!(report.warnings.len(), 1);
    assert!(report.warnings[0].contains("15000000"));
    assert_eq!(editor.residents_max("15000000"), 0);
    assert!(editor.set_residents_max("15000000", "7").is_err());

    // Wrong / unknown population, and no selection for the selected setter.
    assert!(editor.set_residents_max("nope", "1").is_err());
    editor.set_product_guid("99999999");
    editor.refresh_demand().unwrap();
    assert_eq!(editor.selected_population(), None);
    let err = editor.set_selected_residents_max("9").unwrap_err();
    assert!(err.contains("no population selected"), "{err}");
}

// ---------------------------------------------------------------------------
// 4. GETLUXURYNEEDS / GETBASICNEEDS / GETBOTHNEEDS
// ---------------------------------------------------------------------------

#[test]
fn needs_follow_arrneedfiles_order_and_line_scanner() {
    let Some(f) = fixture() else {
        return;
    };
    ensure_population_copy(&f.layout).unwrap();
    assert_eq!(NEED_FILES.len(), 14);
    assert_eq!(NEED_POPULATION_GUIDS.len(), 14);
    assert_eq!(NEED_POPULATION_GUIDS[12], "601379");
    assert_eq!(demand::NEED_FILES[6], "15000005 [Jornaleros].xml");
    assert_eq!(demand::NEED_FILES[12], "601379 [Touristen].xml");

    // Shipped distribution has no EditorFiles/PopulationLevel7 line files →
    // documented fallback to the DemandsDatabase rules.
    assert!(!f.app.join("EditorFiles/PopulationLevel7").exists());
    let farmers = demand::needs_for_index(&f.layout, 0).unwrap();
    assert_eq!(farmers.basic, ["120020", "1010200", "1010237"]);
    assert_eq!(farmers.luxury, ["1010216", "1010349"]);
    assert_eq!(farmers.basic_string(), "120020|1010200|1010237");
    assert_eq!(farmers.luxury_string(), "1010216|1010349");
    assert_eq!(
        farmers.both().join("|"),
        "120020|1010200|1010237|1010216|1010349"
    );
    assert_eq!(farmers.both().len(), 5);

    // Index 8 is Explorers (112642 — its $POPPOPULATIONGUIDS index is 9).
    let explorers = demand::needs_for_index(&f.layout, 8).unwrap();
    assert_eq!(explorers.basic, ["114890", "112705", "112702"]);
    assert_eq!(explorers.luxury, ["112708", "112701", "1010216"]);
    assert_eq!(
        explorers.both().join("|"),
        "114890|112705|112702|112708|112701|1010216"
    );

    // Index 12 is Tourists (601379 — $POPPOPULATIONGUIDS index 6).
    let tourists = demand::needs_for_index(&f.layout, 12).unwrap();
    assert_eq!(tourists.basic.len(), 9);
    assert_eq!(tourists.luxury.len(), 11);
    assert_eq!(tourists.both().len(), 20);
    assert_eq!(tourists.basic[0], "133891");
    assert_eq!(tourists.luxury[0], "1010247");
    assert_eq!(
        tourists.both().join("|"),
        format!("{}|{}", tourists.basic_string(), tourists.luxury_string())
    );

    // Out-of-range index: original FileReadToArray error path → empty.
    assert_eq!(
        demand::needs_for_index(&f.layout, 13).unwrap(),
        GroupNeeds::default()
    );
    assert_eq!(
        demand::needs_for_index(&f.layout, 99).unwrap(),
        GroupNeeds::default()
    );

    // Legacy line files: exact GET*NEEDS scanner, $ARRNEEDFILES index order.
    let legacy_dir = f.app.join("EditorFiles/PopulationLevel7");
    fs::create_dir_all(&legacy_dir).unwrap();
    fs::write(
        legacy_dir.join("601379 [Touristen].xml"),
        "<?xml version=\"1.0\"?>\n\
<ModOps>\n\
<ModOp GUID=\"601379\" Type=\"replace\" Path=\"/\">\n\
<Asset>\n\
<Template>PopulationLevel7</Template>\n\
<Values>\n\
<Standard><GUID>601379</GUID></Standard>\n\
<PopulationLevel7>\n\
<PopulationInputs>\n\
  <Item>\n\
    <Product>900001</Product>\n\
    <SupplyWeight>2</SupplyWeight>\n\
  </Item>\n\
  <Item>\n\
    <Product>900002</Product>\n\
    <SupplyWeight>0</SupplyWeight>\n\
  </Item>\n\
  <Item>\n\
    <Product>900004</Product>\n\
    <SupplyWeight>-1</SupplyWeight>\n\
  </Item>\n\
  <Item>\n\
    <Product>abc</Product>\n\
    <SupplyWeight>3</SupplyWeight>\n\
  </Item>\n\
  <Item>\n\
    <SupplyWeight>4</SupplyWeight>\n\
  </Item>\n\
  <Item>\n\
    <Product>900005</Product>\n\
  </Item>\n\
</PopulationInputs>\n\
</PopulationLevel7>\n\
</Values>\n\
</Asset>\n\
</ModOp>\n\
</ModOps>\n",
    )
    .unwrap();
    fs::write(
        legacy_dir.join("15000005 [Jornaleros].xml"),
        "<ModOps>\n<PopulationInputs>\n<Item>\n<Product>900003</Product>\n<SupplyWeight>5</SupplyWeight>\n</Item>\n</PopulationInputs>\n</ModOps>\n",
    )
    .unwrap();
    let line = demand::needs_for_index(&f.layout, 12).unwrap();
    assert_eq!(line.basic, ["900001"]);
    assert_eq!(line.luxury, ["900002", "900005"]);
    assert_eq!(line.both().join("|"), "900001|900002|900005");
    // Index 6 uses 15000005 [Jornaleros].xml, not the Tourists file.
    let jornaleros = demand::needs_for_index(&f.layout, 6).unwrap();
    assert_eq!(jornaleros.basic, ["900003"]);
    assert!(jornaleros.luxury.is_empty());
    assert_eq!(jornaleros.both(), ["900003"]);
    // No legacy file for Farmers → still falls back to the database.
    assert_eq!(demand::needs_for_index(&f.layout, 0).unwrap(), farmers);
    // Files with the characters of Windows 1252 are read as well.
    let old = legacy_dir.join("15000001 [Arbeiter].xml");
    let mut bytes = b"<!-- K\xe4se -->\n".to_vec();
    bytes.extend(fs::read(legacy_dir.join("15000005 [Jornaleros].xml")).unwrap());
    fs::write(old, bytes).unwrap();
    let workers = demand::needs_for_index(&f.layout, 1).unwrap();
    assert_eq!(workers.basic, ["900003"]);
}

// ---------------------------------------------------------------------------
// 5. SAVEDEMANDVALUES: round-trip, temp-only writes, row recompute
// ---------------------------------------------------------------------------

#[test]
fn save_demand_values_round_trips_and_recomputes_rows() {
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "1010216");
    editor.refresh_demand().unwrap();
    let working_path = f.layout.working_demands_path();
    let before_bytes = fs::read(&working_path).unwrap();
    let before_text = String::from_utf8(before_bytes.clone()).unwrap();
    let explorers_block_before = asset_block(&before_text, "112642");
    let workers_block_before = asset_block(&before_text, "15000001");

    let view = select_and_load(&mut editor, "15000000").unwrap().unwrap();
    assert_eq!(view.values.amount, "1800");
    assert_eq!(view.values.money_value, "30");
    assert_eq!(view.values.happiness_value, "8");
    assert_eq!(view.values.supply_weight, "");

    // Edit all nine inputs.
    assert!(editor.set_value(POPVAL_AMOUNT, "3600"));
    assert!(editor.set_value(POPVAL_SUPPLYWEIGHT, "4"));
    assert!(editor.set_value(POPVAL_MONEYVALUE, "35"));
    assert!(editor.set_value(POPVAL_HAPPINESSVALUE, "12"));
    assert!(editor.set_value(5, "160"));
    assert!(editor.set_value(POPVAL_NOWEIGHTPOPULATIONCOUNT, "75"));
    assert!(editor.set_value(POPVAL_HEATVALUE, "2"));
    assert!(editor.set_value(8, "3"));
    assert!(editor.set_value(9, "101254"));

    let report = editor.save_demand_values().unwrap();
    assert_eq!(report.population_guid, "15000000");
    assert_eq!(report.product_guid, "1010216");
    assert!(!report.item_created);
    assert_eq!(
        report.fields_written,
        [
            "Amount",
            "SupplyWeight",
            "MoneyValue",
            "HappinessValue",
            "FullWeightPopulationCount",
            "NoWeightPopulationCount",
            "HeatValue",
            "RequiredFloorLevel",
            "RequiredToBeBuilding"
        ]
    );
    assert!(report.fields_removed.is_empty());
    assert_eq!(report.amount_written.as_deref(), Some("0.00027778"));
    assert_eq!(report.preview_population.as_deref(), Some("15000000"));
    assert_eq!(report.category, DemandCategory::Luxury);
    assert!(report.notes.is_empty());
    assert!(report.modified);
    assert_eq!(report.path, working_path);
    assert!(report.path.starts_with(f.app.join("Temp")));
    assert_ne!(f.layout.app_dir(), shipped_root());
    let after_bytes = fs::read(&working_path).unwrap();
    assert_ne!(after_bytes, before_bytes);
    assert_eq!(report.bytes_written, after_bytes.len());
    assert_eq!(fs::read(&report.path).unwrap(), after_bytes);

    // Rows recomputed for every listed row (50130–50146): Farmers 5+3+2+4=14
    // vs max 10 → yellow "14/10(!)"; balanced rows get COL_BACKCOLOR and no
    // "(!)".
    assert_eq!(report.rows.len(), 5);
    let farmers = &report.rows[0];
    assert_eq!(farmers.population_guid, "15000000");
    assert_eq!((farmers.sum, farmers.max), (14, 10));
    assert_eq!(farmers.balance, SupplyBalance::Over);
    assert_eq!(farmers.text, "14/10(!)");
    assert_eq!(farmers.colour, Some(COL_YELLOW));
    let others = &report.rows[1..];
    assert_eq!(
        others
            .iter()
            .map(|row| (row.population_guid.as_str(), row.sum, row.max))
            .collect::<Vec<_>>(),
        [
            ("15000001", 20, 20),
            ("15000005", 10, 10),
            ("112642", 10, 10),
            ("112643", 20, 20)
        ]
    );
    for row in others {
        assert_eq!(row.balance, SupplyBalance::Equal);
        assert_eq!(row.text, format!("{}/{}", row.sum, row.max));
        assert_eq!(row.colour, Some(COL_BACKCOLOR));
    }
    assert_eq!(editor.rows().len(), 5);
    assert_eq!(editor.category(), DemandCategory::Luxury);
    assert_eq!(editor.selected_population(), Some("15000000"));

    // Written XML is valid, item fields are in $POP_XMLTAGS order at the end
    // of the item, and the item parses back to the new values.
    let after_text = String::from_utf8(after_bytes.clone()).unwrap();
    let doc = parse_valid_xml(&after_bytes);
    let item = item_element(&doc, "15000000", "1010216").expect("farmers schnapps item");
    assert_eq!(
        item_child_names(&doc, item),
        [
            "Product",
            "Amount",
            "SupplyWeight",
            "MoneyValue",
            "HappinessValue",
            "FullWeightPopulationCount",
            "NoWeightPopulationCount",
            "HeatValue",
            "RequiredFloorLevel",
            "RequiredToBeBuilding"
        ]
    );
    let field = |name: &str| {
        doc.child_text(item, name)
            .map(|text| text.into_owned())
            .unwrap_or_default()
    };
    assert_eq!(field("Product"), "1010216");
    assert_eq!(field("Amount"), "0.00027778");
    assert_eq!(field("SupplyWeight"), "4");
    assert_eq!(field("MoneyValue"), "35");
    assert_eq!(field("HappinessValue"), "12");
    assert_eq!(field("FullWeightPopulationCount"), "160");
    assert_eq!(field("NoWeightPopulationCount"), "75");
    assert_eq!(field("HeatValue"), "2");
    assert_eq!(field("RequiredFloorLevel"), "3");
    assert_eq!(field("RequiredToBeBuilding"), "101254");

    // The other populations keep their values.
    assert_eq!(asset_block(&after_text, "112642"), explorers_block_before);
    assert_eq!(asset_block(&after_text, "15000001"), workers_block_before);
    assert_ne!(
        asset_block(&after_text, "15000000"),
        asset_block(&before_text, "15000000")
    );

    // Round-trip through REFRESHDEMANDVALUES: 1/0.00027778 = 3599.97 → 3600.
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.values.amount, "3600");
    assert_eq!(view.values.supply_weight, "4");
    assert_eq!(view.values.money_value, "35");
    assert_eq!(view.values.happiness_value, "12");
    assert_eq!(view.values.full_weight_population_count, "160");
    assert_eq!(view.values.no_weight_population_count, "75");
    assert_eq!(view.values.heat_value, "2");
    assert_eq!(view.values.required_floor_level, "3");
    assert_eq!(view.values.required_to_be_building, "101254");
    assert_eq!(view.category, DemandCategory::Luxury);
    assert!(view.notes.is_empty());

    // A second save without changes keeps the same values and the file valid.
    let report2 = editor.save_demand_values().unwrap();
    assert_eq!(report2.amount_written.as_deref(), Some("0.00027778"));
    assert_eq!(report2.rows, report.rows);
    parse_valid_xml(&fs::read(&working_path).unwrap());

    // Explorer item untouched by both saves.
    let db = DemandsDatabase::load(&working_path).unwrap();
    let explorer_item = db
        .inputs("112642")
        .iter()
        .find(|input| input.product == "1010216")
        .expect("explorers schnapps item");
    assert_eq!(explorer_item.amount.as_deref(), Some("0.00025"));
    assert_eq!(explorer_item.money_value.as_deref(), Some("35"));
    assert_eq!(explorer_item.heat_value.as_deref(), Some("12"));
}

#[test]
fn tourist_amount_factor_round_trips() {
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "1010247");
    let initial = editor.refresh_demand().unwrap();
    let guids: Vec<&str> = initial
        .rows
        .iter()
        .map(|row| row.population_guid.as_str())
        .collect();
    assert_eq!(guids, ["15000002", "15000003", "601379"]);

    let view = select_and_load(&mut editor, "601379").unwrap().unwrap();
    assert_eq!(view.category, DemandCategory::Luxury);
    assert_eq!(view.values.amount, "1200"); // Round(1/0.01666667)=60 ×20
    assert_eq!(view.values.money_value, "120");
    assert_eq!(view.values.happiness_value, "3");
    assert_eq!(view.values.full_weight_population_count, "75");
    assert_eq!(view.values.no_weight_population_count, "49");

    assert!(editor.set_value(POPVAL_AMOUNT, "600"));
    let report = editor.save_demand_values().unwrap();
    // Tourists: StringFormat("%1.8f", 1 / (600 / 20)) = 1/30. Every non-empty
    // input is rewritten (SAVEDEMANDVALUES loops over all $POP_XMLTAGS[1..9]).
    assert_eq!(report.amount_written.as_deref(), Some("0.03333333"));
    assert_eq!(
        report.fields_written,
        [
            "Amount",
            "MoneyValue",
            "HappinessValue",
            "FullWeightPopulationCount",
            "NoWeightPopulationCount"
        ]
    );
    assert!(report.fields_removed.is_empty());
    assert_eq!(report.category, DemandCategory::Luxury);
    assert_eq!(report.rows.len(), 3);
    let tourists = &report.rows[2];
    assert_eq!(tourists.population_guid, "601379");
    assert_eq!((tourists.sum, tourists.max), (500, 500));
    assert_eq!(tourists.text, "500/500");
    assert_eq!(tourists.colour, Some(COL_BACKCOLOR));

    let xml = fs::read_to_string(f.layout.working_demands_path()).unwrap();
    assert!(xml.contains("<Amount>0.03333333</Amount>"), "{xml:.200}");
    let db = DemandsDatabase::load(&f.layout.working_demands_path()).unwrap();
    let item = db
        .inputs("601379")
        .iter()
        .find(|input| input.product == "1010247")
        .unwrap();
    assert_eq!(item.amount.as_deref(), Some("0.03333333"));

    // Display round-trip: Round(1/0.03333333)=30 ×20 = 600.
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.values.amount, "600");

    // A refresh selects the first row; the tourists still have their 600.
    let report = editor.refresh_demand().unwrap();
    assert_eq!(report.selected_population.as_deref(), Some("15000002"));
    let view = select_and_load(&mut editor, "601379").unwrap().unwrap();
    assert_eq!(view.values.amount, "600");
}

#[test]
fn save_category_rules_and_abstract_amount_handling() {
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "1010200");
    editor.refresh_demand().unwrap();
    editor.refresh_demand_values().unwrap();

    // Clear everything, then SupplyWeight only → Basics
    // (HappinessValue empty AND SupplyWeight non-empty, 50150–50151).
    for index in 1..=9 {
        assert!(editor.set_value(index, ""));
    }
    assert!(editor.set_value(POPVAL_SUPPLYWEIGHT, "2"));
    let report = editor.save_demand_values().unwrap();
    assert_eq!(report.category, DemandCategory::Basics);
    assert_eq!(report.fields_written, ["SupplyWeight"]);
    assert_eq!(
        report.fields_removed,
        [
            "Amount",
            "MoneyValue",
            "FullWeightPopulationCount",
            "NoWeightPopulationCount"
        ]
    );
    assert_eq!(report.amount_written, None);
    assert!(report.notes.iter().any(|note| note.contains("Amount")));
    // 5 + 2 + 2 = 9 vs max 10 → red "9/10(!)".
    let farmers = &report.rows[0];
    assert_eq!((farmers.sum, farmers.max), (9, 10));
    assert_eq!(farmers.balance, SupplyBalance::Under);
    assert_eq!(farmers.text, "9/10(!)");
    assert_eq!(farmers.colour, Some(COL_RED));
    let doc = parse_valid_xml(&fs::read(f.layout.working_demands_path()).unwrap());
    let item = item_element(&doc, "15000000", "1010200").unwrap();
    assert_eq!(item_child_names(&doc, item), ["Product", "SupplyWeight"]);
    assert_eq!(doc.child_text(item, "SupplyWeight").as_deref(), Some("2"));

    // SupplyWeight empty AND HappinessValue empty → Luxury (else branch).
    assert!(editor.set_value(POPVAL_SUPPLYWEIGHT, ""));
    let report = editor.save_demand_values().unwrap();
    assert_eq!(report.category, DemandCategory::Luxury);
    assert!(report.fields_removed.contains(&"SupplyWeight"));
    assert_eq!(report.rows[0].sum, 7);
    assert_eq!(report.rows[0].text, "7/10(!)");
    assert_eq!(report.rows[0].colour, Some(COL_RED));

    // HappinessValue non-empty with SupplyWeight → Luxury.
    assert!(editor.set_value(POPVAL_SUPPLYWEIGHT, "1"));
    assert!(editor.set_value(POPVAL_HAPPINESSVALUE, "5"));
    let report = editor.save_demand_values().unwrap();
    assert_eq!(report.category, DemandCategory::Luxury);
    assert_eq!(report.rows[0].sum, 8);
    assert_eq!(report.rows[0].text, "8/10(!)");

    // Non-abstract with an Amount: 1/1800 = 0.00055556 is written.
    assert!(editor.set_value(POPVAL_AMOUNT, "1800"));
    let report = editor.save_demand_values().unwrap();
    assert_eq!(report.category, DemandCategory::Luxury);
    assert_eq!(report.amount_written.as_deref(), Some("0.00055556"));
    assert_eq!(
        report.fields_written,
        ["Amount", "SupplyWeight", "HappinessValue"]
    );
    assert_eq!(report.rows[0].sum, 8);

    // Abstract: <Amount> and <HappinessValue> are removed regardless of the
    // inputs and Basics applies when happiness is empty and supply is set.
    editor.set_abstract(true);
    assert!(editor.set_value(POPVAL_AMOUNT, "3600"));
    assert!(editor.set_value(POPVAL_SUPPLYWEIGHT, "1"));
    assert!(editor.set_value(POPVAL_HAPPINESSVALUE, ""));
    let report = editor.save_demand_values().unwrap();
    assert_eq!(report.category, DemandCategory::Basics);
    assert_eq!(report.amount_written, None);
    assert_eq!(report.fields_written, ["SupplyWeight"]);
    assert!(report.fields_removed.contains(&"Amount"));
    assert!(report.fields_removed.contains(&"HappinessValue"));
    assert!(!report.fields_written.contains(&"Amount"));
    assert_eq!(report.rows[0].sum, 8);
    let db = DemandsDatabase::load(&f.layout.working_demands_path()).unwrap();
    let saved = db
        .inputs("15000000")
        .iter()
        .find(|input| input.product == "1010200")
        .unwrap();
    assert_eq!(saved.amount, None);
    assert_eq!(saved.supply_weight.as_deref(), Some("1"));
    assert_eq!(saved.happiness_value, None);

    // Non-abstract again: 1/1800 = 0.00055556.
    editor.set_abstract(false);
    assert!(editor.set_value(POPVAL_AMOUNT, "1800"));
    let report = editor.save_demand_values().unwrap();
    assert_eq!(report.amount_written.as_deref(), Some("0.00055556"));
    assert_eq!(report.fields_written, ["Amount", "SupplyWeight"]);
    assert_eq!(report.category, DemandCategory::Basics);
    assert_eq!(report.rows[0].sum, 8);

    // Zero / non-numeric amount is removed instead of dividing by zero.
    assert!(editor.set_value(POPVAL_AMOUNT, "0"));
    let report = editor.save_demand_values().unwrap();
    assert_eq!(report.amount_written, None);
    assert!(report.fields_removed.contains(&"Amount"));
    assert!(report.notes.iter().any(|note| note.contains("zero")));
    assert!(editor.set_value(POPVAL_AMOUNT, "abc"));
    let report = editor.save_demand_values().unwrap();
    assert_eq!(report.amount_written, None);
    assert!(report.notes.iter().any(|note| note.contains("non-numeric")));
}

// ---------------------------------------------------------------------------
// 6. ADDCONSUMER / DELCONSUMER
// ---------------------------------------------------------------------------

#[test]
fn add_and_delete_consumer_flow() {
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "424242");
    let working_path = f.layout.working_demands_path();
    // Refresh creates the working copy (startup does this in AutoIt).
    let report = editor.refresh_demand().unwrap();
    assert!(report.rows.is_empty());
    assert_eq!(report.selected_population, None);

    // Stale hidden values must not leak into the new population item.
    assert!(editor.set_value(9, "24792"));
    assert!(editor.set_value(POPVAL_SUPPLYWEIGHT, "4"));
    assert!(editor.set_value(POPVAL_HEATVALUE, "7"));

    // ADDCONSUMER with the raw QuickLoad string "15000001;601379".
    let add = editor.add_consumer(&guids("15000001;601379")).unwrap();
    assert_eq!(add.added, ["15000001", "601379"]);
    assert!(add.duplicates.is_empty());
    assert_eq!(add.selected_population.as_deref(), Some("601379"));
    let save = add.save.as_ref().expect("embedded SAVEDEMANDVALUES(0)");
    assert_eq!(save.population_guid, "601379");
    assert_eq!(save.product_guid, "424242");
    assert!(save.item_created);
    assert_eq!(save.fields_written, ["Amount", "HappinessValue"]);
    assert!(save.fields_removed.is_empty());
    // Tourists: StringFormat("%1.8f", 1 / (3600 / 20)) = 1/180.
    assert_eq!(save.amount_written.as_deref(), Some("0.00555556"));
    assert_eq!(save.category, DemandCategory::Luxury);
    assert_eq!(save.preview_population.as_deref(), Some("601379"));
    assert_eq!(add.category, DemandCategory::Luxury);
    assert_eq!(add.values.amount, "3600");
    assert_eq!(add.values.happiness_value, "5");
    assert_eq!(add.values.supply_weight, "");
    assert_eq!(add.values.heat_value, "");
    assert_eq!(add.values.required_to_be_building, "");
    // Embedded save recomputed both rows (50130–50146).
    assert_eq!(add.rows.len(), 2);
    assert_eq!(add.rows[0].population_guid, "15000001");
    assert_eq!(add.rows[0].name, "Workers");
    assert_eq!(add.rows[0].text, "20/20");
    assert_eq!(add.rows[0].colour, Some(COL_BACKCOLOR));
    assert_eq!(add.rows[1].population_guid, "601379");
    assert_eq!(add.rows[1].name, "Tourists");
    assert_eq!(add.rows[1].text, "500/500");
    assert_eq!(add.rows[1].colour, Some(COL_BACKCOLOR));
    assert_eq!(editor.rows().len(), 2);

    // Both were saved; the original loses all but the last one.
    let doc = parse_valid_xml(&fs::read(&working_path).unwrap());
    let item = item_element(&doc, "15000001", "424242").expect("new workers item");
    assert_eq!(doc.child_text(item, "HappinessValue").as_deref(), Some("5"));
    let item = item_element(&doc, "601379", "424242").expect("new tourists item");
    assert_eq!(
        item_child_names(&doc, item),
        ["Product", "Amount", "HappinessValue"]
    );
    assert_eq!(doc.child_text(item, "Product").as_deref(), Some("424242"));
    assert_eq!(
        doc.child_text(item, "Amount").as_deref(),
        Some("0.00555556")
    );
    assert_eq!(doc.child_text(item, "HappinessValue").as_deref(), Some("5"));
    assert!(doc.child(item, "RequiredToBeBuilding").is_none());
    assert!(doc.child(item, "SupplyWeight").is_none());

    let report = editor.refresh_demand().unwrap();
    assert_eq!(report.rows.len(), 2);
    assert!(editor.select_population("15000001"));
    assert!(editor.delete_consumer().unwrap().removed_from_xml);

    // Caller then runs REFRESHDEMAND(0) (71675): only Tourists remains.
    let report = editor.refresh_demand().unwrap();
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].population_guid, "601379");
    assert_eq!(report.rows[0].text, "500/500");
    assert_eq!(report.rows[0].colour, None);
    assert_eq!(report.selected_population.as_deref(), Some("601379"));
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.population_guid.as_deref(), Some("601379"));
    assert_eq!(view.category, DemandCategory::Luxury);
    assert_eq!(view.values.amount, "3600");
    assert_eq!(view.values.happiness_value, "5");
    assert_eq!(view.values.supply_weight, "");
    assert_eq!(view.values.heat_value, "");
    assert_eq!(view.values.required_to_be_building, "");

    // Duplicate GUID check aborts the whole add without side effects.
    let before = fs::read(&working_path).unwrap();
    let dup = editor.add_consumer(&guids("601379;15000000")).unwrap();
    assert!(dup.added.is_empty());
    assert_eq!(dup.duplicates, ["601379"]);
    assert_eq!(dup.save, None);
    assert_eq!(dup.selected_population.as_deref(), Some("601379"));
    assert_eq!(dup.rows, editor.rows());
    assert_eq!(dup.values, editor.values().clone());
    assert_eq!(dup.category, DemandCategory::Luxury);
    assert!(dup.notes[0].contains("601379"));
    assert_eq!(fs::read(&working_path).unwrap(), before);
    let db = DemandsDatabase::load(&working_path).unwrap();
    assert!(
        db.inputs("15000000")
            .iter()
            .all(|input| input.product != "424242")
    );

    // Abstract add: no Amount default, only HappinessValue = 5 written.
    editor.set_abstract(true);
    let add = editor.add_consumer(&guids("112642")).unwrap();
    assert_eq!(add.added, ["112642"]);
    assert_eq!(add.selected_population.as_deref(), Some("112642"));
    let save = add.save.as_ref().unwrap();
    assert!(save.item_created);
    assert_eq!(save.fields_written, ["HappinessValue"]);
    assert_eq!(save.amount_written, None);
    assert_eq!(save.category, DemandCategory::Luxury);
    assert_eq!(add.values.amount, "");
    assert_eq!(add.values.happiness_value, "5");
    assert_eq!(add.rows.len(), 2);
    assert_eq!(
        add.rows
            .iter()
            .map(|row| row.population_guid.as_str())
            .collect::<Vec<_>>(),
        ["601379", "112642"]
    );
    assert_eq!(add.rows[1].text, "10/10");
    assert_eq!(add.rows[1].colour, Some(COL_BACKCOLOR));
    let doc = parse_valid_xml(&fs::read(&working_path).unwrap());
    let item = item_element(&doc, "112642", "424242").expect("new explorers item");
    assert_eq!(item_child_names(&doc, item), ["Product", "HappinessValue"]);
    assert_eq!(doc.child_text(item, "HappinessValue").as_deref(), Some("5"));

    // Caller REFRESHDEMAND(0) selects row 0 again (601379 before 112642).
    editor.set_abstract(false);
    let report = editor.refresh_demand().unwrap();
    assert_eq!(
        report
            .rows
            .iter()
            .map(|row| row.population_guid.as_str())
            .collect::<Vec<_>>(),
        ["601379", "112642"]
    );
    assert_eq!(report.selected_population.as_deref(), Some("601379"));
    // Tourists display the ×20 factor again: Round(1/0.00555556) = 180 → 3600.
    assert_eq!(
        editor.refresh_demand_values().unwrap().values.amount,
        "3600"
    );

    // DELCONSUMER: delete 601379's item, remove the row, clamp selection.
    let deleted = editor.delete_consumer().unwrap();
    assert_eq!(deleted.population_guid, "601379");
    assert!(deleted.removed_from_xml);
    assert_eq!(deleted.selected_index, Some(0));
    assert_eq!(deleted.selected_population.as_deref(), Some("112642"));
    assert_eq!(editor.selected_population(), Some("112642"));
    assert_eq!(deleted.rows.len(), 1);
    assert_eq!(deleted.rows[0].population_guid, "112642");
    assert_eq!(deleted.rows[0].sum, 10);
    assert_eq!(deleted.rows[0].max, 10);
    assert!(deleted.notes.is_empty());
    assert!(deleted.controls.inputs_enabled);
    assert!(deleted.controls.amount_enabled);
    assert!(deleted.controls.delete_enabled);
    assert_eq!(deleted.controls.delete_image, IMAGE_DELETE);
    let db = DemandsDatabase::load(&working_path).unwrap();
    assert!(
        db.inputs("601379")
            .iter()
            .all(|input| input.product != "424242")
    );
    assert!(
        db.inputs("112642")
            .iter()
            .any(|input| input.product == "424242")
    );

    // Caller runs REFRESHDEMANDVALUES() (71678) for the new selection.
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.population_guid.as_deref(), Some("112642"));
    assert_eq!(view.category, DemandCategory::Luxury);
    assert_eq!(view.values.happiness_value, "5");
    assert_eq!(view.values.amount, "");
    assert_eq!(view.values.full_weight_population_count, "");
    assert!(view.controls.amount_enabled);

    // Delete the last row: empty list, disabled controls.
    let deleted = editor.delete_consumer().unwrap();
    assert_eq!(deleted.population_guid, "112642");
    assert!(deleted.removed_from_xml);
    assert_eq!(deleted.selected_index, None);
    assert_eq!(deleted.selected_population, None);
    assert!(deleted.rows.is_empty());
    assert!(deleted.notes.is_empty());
    assert_eq!(deleted.controls, DemandControlsState::default());
    assert_eq!(editor.selected_population(), None);
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.population_guid, None);
    assert_eq!(view.category, DemandCategory::SelectPopulation);
    assert_eq!(view.controls, DemandControlsState::default());
    let db = DemandsDatabase::load(&working_path).unwrap();
    assert!(demand_ui::POPULATION_GUIDS.into_iter().all(|guid| {
        db.inputs(guid)
            .iter()
            .all(|input| input.product != "424242")
    }));
    parse_valid_xml(&fs::read(&working_path).unwrap());

    // No selection → descriptive error for DELCONSUMER.
    let err = editor.delete_consumer().unwrap_err();
    assert!(err.contains("no population selected"), "{err}");
    assert_eq!(editor.last_error(), Some(err.as_str()));

    // Empty QuickLoad selection is a no-op with a note.
    let empty = editor.add_consumer(&[]).unwrap();
    assert!(empty.added.is_empty());
    assert!(empty.save.is_none());
    assert!(empty.notes[0].contains("no GUID selected"));
    let empty = editor.add_consumer(&guids(" ; ")).unwrap();
    assert!(empty.added.is_empty());
    assert!(empty.save.is_none());
}

#[test]
fn a_new_product_takes_over_the_demands_of_its_source() {
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "1010200");
    let source = editor.refresh_demand().unwrap().rows;
    assert!(!source.is_empty());
    editor.copy_product("1010200", "1400000005").unwrap();
    let working_path = f.layout.working_demands_path();
    let once = fs::read(&working_path).unwrap();
    editor.copy_product("1010200", "1400000005").unwrap();
    assert_eq!(fs::read(&working_path).unwrap(), once, "copied only once");

    let doc = parse_valid_xml(&once);
    for row in &source {
        let population = &row.population_guid;
        let old = item_element(&doc, population, "1010200").expect("source item");
        let new = item_element(&doc, population, "1400000005").expect("copied item");
        assert_eq!(item_child_names(&doc, old), item_child_names(&doc, new));
        assert_eq!(doc.child_text(old, "Amount"), doc.child_text(new, "Amount"));
    }
    editor.set_product_guid("1400000005");
    assert_eq!(editor.refresh_demand().unwrap().rows.len(), source.len());
}

// ---------------------------------------------------------------------------
// 7. RESETPOPULATION
// ---------------------------------------------------------------------------

#[test]
fn reset_population_patches_working_demands_from_org() {
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "1010200");
    editor.refresh_demand().unwrap();
    let working_path = f.layout.working_demands_path();
    let before_bytes = fs::read(&working_path).unwrap();
    let before_text = String::from_utf8(before_bytes.clone()).unwrap();
    let explorers_before = asset_block(&before_text, "112642");

    // Shipped distribution has an empty EditorFiles/PopulationLevel7/org.
    let org_dir = f.app.join("EditorFiles/PopulationLevel7/org");
    assert!(!f.app.join("EditorFiles/PopulationLevel7").exists());
    let err = editor.reset_population("15000000").unwrap_err();
    assert!(err.contains("no reset file"), "{err}");
    assert!(err.contains("15000000"), "{err}");
    assert_eq!(editor.last_error(), Some(err.as_str()));
    let err = editor.reset_population("  ").unwrap_err();
    assert!(err.contains("empty population GUID"), "{err}");

    // Provide a reset patch for Farmers: replace its PopulationInputs.
    fs::create_dir_all(&org_dir).unwrap();
    let patch_path = org_dir.join("15000000 [Bauern].xml");
    fs::write(
        &patch_path,
        "<?xml version=\"1.0\"?>\n\
<ModOps>\n\
<ModOp Type=\"replace\" GUID=\"15000000\" Path=\"/Values/PopulationLevel7/PopulationInputs\">\n\
<PopulationInputs>\n\
  <Item>\n\
    <Product>1010200</Product>\n\
    <Amount>0.0005</Amount>\n\
    <SupplyWeight>7</SupplyWeight>\n\
  </Item>\n\
</PopulationInputs>\n\
</ModOp>\n\
</ModOps>\n",
    )
    .unwrap();
    // A _MOD variant is skipped by FILENAMEWILD when a plain file exists.
    fs::write(
        org_dir.join("15000000 [Bauern_MOD].xml"),
        "<ModOps><ModOp Type=\"replace\" GUID=\"15000000\" Path=\"/Values/PopulationLevel7/PopulationInputs\"><PopulationInputs><Item><Product>1010200</Product><SupplyWeight>9</SupplyWeight></Item></PopulationInputs></ModOp></ModOps>",
    )
    .unwrap();

    let report = editor.reset_population("15000000").unwrap();
    assert_eq!(report.population_guid, "15000000");
    assert_eq!(report.source_file.as_deref(), Some(patch_path.as_path()));
    assert_eq!(report.ops_seen, 1);
    assert_eq!(report.ops_applied, 1);
    assert_eq!(report.ops_skipped_no_match, 0);
    assert_eq!(report.ops_skipped_unsupported, 0);
    assert!(report.changed);
    assert_eq!(editor.last_error(), None);
    let after_bytes = fs::read(&working_path).unwrap();
    assert_ne!(after_bytes, before_bytes);
    let after_text = String::from_utf8(after_bytes.clone()).unwrap();
    parse_valid_xml(&after_bytes);
    // Only Farmers changed; Explorers keeps its values.
    assert_eq!(asset_block(&after_text, "112642"), explorers_before);

    // Caller flow 71686–71687: REFRESHDEMAND(0) + REFRESHDEMANDVALUES().
    // Farmers still consumes Fish (now with SupplyWeight 7); Workers (which
    // was untouched) still consumes Fish as well.
    let report = editor.refresh_demand().unwrap();
    assert_eq!(report.rows.len(), 2);
    let farmers = &report.rows[0];
    assert_eq!(farmers.population_guid, "15000000");
    assert_eq!(farmers.sum, 7);
    assert_eq!(farmers.max, 10);
    assert_eq!(farmers.balance, SupplyBalance::Under);
    assert_eq!(farmers.text, "7/10");
    assert_eq!(farmers.colour, Some(COL_RED));
    let workers = &report.rows[1];
    assert_eq!(workers.population_guid, "15000001");
    assert_eq!((workers.sum, workers.max), (20, 20));
    assert_eq!(workers.balance, SupplyBalance::Equal);
    assert_eq!(workers.text, "20/20");
    assert_eq!(workers.colour, None);
    assert_eq!(report.selected_population.as_deref(), Some("15000000"));
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.values.amount, "2000"); // 1/0.0005
    assert_eq!(view.values.supply_weight, "7");
    assert_eq!(view.values.money_value, "");
    assert_eq!(view.category, DemandCategory::Basics);
    let db = DemandsDatabase::load(&working_path).unwrap();
    let inputs = db.inputs("15000000");
    assert_eq!(inputs.len(), 1);
    assert_eq!(inputs[0].product, "1010200");
    assert_eq!(db.demand_supply_sum("15000000"), 7);
    // Other populations untouched.
    // 11 PopulationInputs items + 1 PopulationOutputs item in the XML.
    assert_eq!(db.inputs("15000001").len(), 11);
    assert_eq!(db.inputs("15000001")[0].product, "120020");
    assert_eq!(db.demand_supply_sum("15000001"), 20);

    // Corrupt patch (DTD rejected) → error, working file unchanged.
    let good_after = fs::read(&working_path).unwrap();
    fs::write(&patch_path, "<!DOCTYPE ModOps><ModOps/>").unwrap();
    let err = editor.reset_population("15000000").unwrap_err();
    assert!(err.contains("cannot parse"), "{err}");
    assert_eq!(fs::read(&working_path).unwrap(), good_after);

    // Patch with no matching target (supported positional path, item 9 does
    // not exist) → ops_skipped_no_match, no change.
    fs::write(
        &patch_path,
        "<ModOps><ModOp Type=\"remove\" GUID=\"15000000\" Path=\"/Values/PopulationLevel7/PopulationInputs/Item[9]\"/></ModOps>",
    )
    .unwrap();
    let report = editor.reset_population("15000000").unwrap();
    assert_eq!(report.ops_seen, 1);
    assert_eq!(report.ops_applied, 0);
    assert_eq!(report.ops_skipped_no_match, 1);
    assert_eq!(report.ops_skipped_unsupported, 0);
    assert!(!report.changed);
    assert_eq!(fs::read(&working_path).unwrap(), good_after);

    // Patch with an XPath predicate the in-process patcher does not support
    // (contains) is reported instead of failing silently; no change.
    fs::write(
        &patch_path,
        "<ModOps><ModOp Type=\"remove\" GUID=\"15000000\" Path=\"/Values/PopulationLevel7/PopulationInputs/Item[contains(Product,123)]\"/></ModOps>",
    )
    .unwrap();
    let report = editor.reset_population("15000000").unwrap();
    assert_eq!(report.ops_seen, 1);
    assert_eq!(report.ops_applied, 0);
    assert_eq!(report.ops_skipped_no_match, 0);
    assert_eq!(report.ops_skipped_unsupported, 1);
    assert!(!report.warnings.is_empty());
    assert!(!report.changed);
    assert_eq!(fs::read(&working_path).unwrap(), good_after);
}

// ---------------------------------------------------------------------------
// 8. Rate buttons / wheel / amount colour
// ---------------------------------------------------------------------------

#[test]
fn rate_buttons_wheel_and_amount_colour_flow() {
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "1010200");
    editor.refresh_demand().unwrap();

    // No selection yet? refresh_demand selects Farmers, so first test the
    // abstract/unknown-button refusals with a valid selection.
    assert!(demand::rate_button_delta("$PRODPOP_BTRATEDOWN2", false) == Some(10));
    assert_eq!(
        demand::rate_button_delta("$PRODPOP_BTDELCONSUMER", false),
        None
    );
    editor.set_abstract(true);
    assert_eq!(
        editor.apply_rate_button("$PRODPOP_BTRATEDOWN2", false),
        None
    );
    assert_eq!(editor.apply_wheel(1, false), None);
    editor.set_abstract(false);

    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.values.amount, "2400");

    // 71564–71597: DOWN2 +10, DOWN1 +1, UP1 −1, UP2 −10.
    assert_eq!(
        editor
            .apply_rate_button("$PRODPOP_BTRATEDOWN2", false)
            .as_deref(),
        Some("2410")
    );
    assert_eq!(
        editor
            .apply_rate_button("$PRODPOP_BTRATEDOWN1", false)
            .as_deref(),
        Some("2411")
    );
    assert_eq!(
        editor
            .apply_rate_button("$PRODPOP_BTRATEUP1", false)
            .as_deref(),
        Some("2410")
    );
    assert_eq!(
        editor
            .apply_rate_button("$PRODPOP_BTRATEUP2", false)
            .as_deref(),
        Some("2400")
    );
    assert_eq!(
        editor.apply_rate_button("$PRODPOP_BTDELCONSUMER", false),
        None
    );
    assert_eq!(editor.value(POPVAL_AMOUNT), "2400");
    // Clamp at 0 (71569–71571 / 71578–71580).
    assert!(editor.set_value(POPVAL_AMOUNT, "5"));
    assert_eq!(
        editor
            .apply_rate_button("$PRODPOP_BTRATEUP2", false)
            .as_deref(),
        Some("0")
    );
    assert_eq!(
        editor
            .apply_rate_button("$PRODPOP_BTRATEUP1", false)
            .as_deref(),
        Some("0")
    );
    // Fractional input is kept numeric (AutoIt $FLOAT arithmetic).
    assert!(editor.set_value(POPVAL_AMOUNT, "10.5"));
    assert_eq!(
        editor
            .apply_rate_button("$PRODPOP_BTRATEDOWN1", false)
            .as_deref(),
        Some("11.5")
    );

    // Mouse wheel (71543–71562): up −10/−100, down +10/+100.
    assert_eq!(demand::wheel_delta(1, false), Some(-10));
    assert_eq!(demand::wheel_delta(-1, false), Some(10));
    assert_eq!(demand::wheel_delta(1, true), Some(-100));
    assert_eq!(demand::wheel_delta(-1, true), Some(100));
    assert_eq!(demand::wheel_delta(0, false), None);
    assert!(editor.set_value(POPVAL_AMOUNT, "200"));
    assert_eq!(editor.apply_wheel(1, false).as_deref(), Some("190"));
    assert_eq!(editor.apply_wheel(1, true).as_deref(), Some("90"));
    assert_eq!(editor.apply_wheel(-1, true).as_deref(), Some("190"));
    assert_eq!(editor.apply_wheel(-1, false).as_deref(), Some("200"));
    assert_eq!(editor.apply_wheel(0, false), None);
    assert_eq!(editor.apply_wheel(2, false), None);
    assert!(editor.set_value(POPVAL_AMOUNT, "15"));
    assert_eq!(editor.apply_wheel(1, false).as_deref(), Some("5"));
    assert_eq!(editor.apply_wheel(1, false).as_deref(), Some("0"));

    // Rate button changes are persisted by the caller's SAVEDEMANDVALUES(0)
    // (71600–71603) and `$IDDBLCLK = 951` sets the amount colour.
    editor.refresh_demand_values().unwrap(); // back to 2400
    let changed = editor.apply_rate_button("$PRODPOP_BTRATEDOWN2", false);
    assert_eq!(changed.as_deref(), Some("2410"));
    assert_eq!(editor.amount_colour(), COL_BACKCOLOR);
    assert_eq!(editor.amount_colour(), COL_BACKCOLOR);
    let report = editor.save_demand_values().unwrap();
    // 1/2410 = 0.0004149377… → "%1.8f" = 0.00041494.
    assert_eq!(report.amount_written.as_deref(), Some("0.00041494"));
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.values.amount, "2410");

    // Colour thresholds (71629–71636): Int(amount) < 1000/2000/8000.
    assert!(editor.set_value(POPVAL_AMOUNT, "999"));
    assert_eq!(editor.amount_colour(), COL_RED);
    assert_eq!(editor.amount_colour(), COL_RED);
    assert!(editor.set_value(POPVAL_AMOUNT, "1000"));
    assert_eq!(editor.amount_colour(), COL_YELLOW);
    assert_eq!(editor.amount_colour(), COL_YELLOW);
    assert!(editor.set_value(POPVAL_AMOUNT, "1999.9"));
    assert_eq!(editor.amount_colour(), COL_YELLOW);
    assert!(editor.set_value(POPVAL_AMOUNT, "2000"));
    assert_eq!(editor.amount_colour(), COL_BACKCOLOR);
    assert!(editor.set_value(POPVAL_AMOUNT, "7999"));
    assert_eq!(editor.amount_colour(), COL_BACKCOLOR);
    assert!(editor.set_value(POPVAL_AMOUNT, "8000"));
    assert_eq!(editor.amount_colour(), COL_GREEN);
    assert_eq!(editor.amount_colour(), COL_GREEN);
    assert_eq!(demand::amount_colour_rgb(""), COL_RED);

    // No selection: rate buttons / wheel are refused.
    editor.set_product_guid("99999999");
    editor.refresh_demand().unwrap();
    assert!(editor.set_value(POPVAL_AMOUNT, "100"));
    assert_eq!(
        editor.apply_rate_button("$PRODPOP_BTRATEDOWN2", false),
        None
    );
    assert_eq!(editor.apply_wheel(-1, false), None);
}

// ---------------------------------------------------------------------------
// 9. $DEFPOPULATION / UPDATEDEMANDPREVIEW glue (real Win32 panel)
// ---------------------------------------------------------------------------

#[test]
fn preview_glue_updates_panel_and_summaries_from_database() {
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "1010200");
    editor.refresh_demand().unwrap();
    editor.refresh_demand_values().unwrap();

    // $DEFPOPULATION (71704–71709): CREATE + UPDATE(selected) + SHOW.
    let mut panel = editor
        .open_preview(std::ptr::null_mut(), Lang::English, &f.resources)
        .expect("preview panel opens");
    assert_eq!(panel.population_guid(), Some("15000000"));
    assert_eq!(panel.product_guid(), "1010200");
    assert_eq!(panel.layout(), &f.layout);
    let basics: Vec<&str> = panel
        .basic_buttons()
        .iter()
        .take_while(|visual| !visual.is_empty())
        .map(|visual| visual.product.as_deref().unwrap())
        .collect();
    let luxuries: Vec<&str> = panel
        .luxury_buttons()
        .iter()
        .take_while(|visual| !visual.is_empty())
        .map(|visual| visual.product.as_deref().unwrap())
        .collect();
    assert_eq!(*basics, ["120020", "1010200", "1010237"]);
    assert_eq!(*luxuries, ["1010216", "1010349"]);
    assert_eq!(
        panel.basic_buttons()[1].highlight,
        Some(PreviewHighlight::Legendary)
    );
    assert_eq!(
        panel.basic_buttons()[1].tooltip,
        "Fish\r\nGUID: 1010200\r\n+3 Residents"
    );
    assert_eq!(
        panel.luxury_buttons()[0].tooltip,
        "Schnapps\r\nGUID: 1010216"
    );

    // Summary rows from the DemandsDatabase .
    let summary = demands_of(&editor, "15000000").unwrap();
    assert_eq!(summary.basics.len(), 3);
    assert_eq!(summary.luxuries.len(), 2);
    assert_eq!(summary.basics[1], "1010200");
    assert_eq!(summary.luxuries[0], "1010216");
    assert_eq!(summary.supply_sum, 10);
    assert_eq!(summary.residents_max, 10);

    // Edit Fish into a luxury item (HappinessValue set, SupplyWeight cleared)
    // and save (SAVEDEMANDVALUES → UPDATEDEMANDPREVIEW($ID), 50149).
    assert!(editor.set_value(POPVAL_AMOUNT, "3600"));
    assert!(editor.set_value(POPVAL_SUPPLYWEIGHT, ""));
    assert!(editor.set_value(POPVAL_MONEYVALUE, "12"));
    assert!(editor.set_value(POPVAL_HAPPINESSVALUE, "7"));
    let saved = editor.save_demand_values().unwrap();
    assert_eq!(saved.category, DemandCategory::Luxury);
    assert_eq!(saved.preview_population.as_deref(), Some("15000000"));
    let summary = demands_of(&editor, "15000000").unwrap();
    let basics = &summary.basics;
    let luxuries = &summary.luxuries;
    assert_eq!(*basics, ["120020", "1010237"]);
    assert_eq!(*luxuries, ["1010200", "1010216", "1010349"]);
    // Fish lost its SupplyWeight 3: sum 5 + 2 = 7 vs max 10 → Under.
    assert_eq!(summary.supply_sum, 7);
    assert_eq!(summary.residents_max, 10);
    // GET*NEEDS fallback on the updated DB (luxury needs are SupplyWeight =
    // 0/absent, in item order).

    // UPDATEDEMANDPREVIEW($ID): panel re-targets the product and shows Fish
    // in the Luxury grid with the Uncommon highlight.
    let update = editor.update_preview(&mut panel).unwrap().unwrap();
    assert_eq!(update.population_guid, "15000000");
    assert_eq!((update.basics, update.luxuries), (2, 3));
    assert_eq!((update.overflow_basics, update.overflow_luxuries), (0, 0));
    assert_eq!(panel.population_guid(), Some("15000000"));
    assert_eq!(panel.product_guid(), "1010200");
    let basics: Vec<&str> = panel
        .basic_buttons()
        .iter()
        .take_while(|visual| !visual.is_empty())
        .map(|visual| visual.product.as_deref().unwrap())
        .collect();
    let luxuries: Vec<&str> = panel
        .luxury_buttons()
        .iter()
        .take_while(|visual| !visual.is_empty())
        .map(|visual| visual.product.as_deref().unwrap())
        .collect();
    assert_eq!(*basics, ["120020", "1010237"]);
    assert_eq!(*luxuries, ["1010200", "1010216", "1010349"]);
    assert_eq!(
        panel.luxury_buttons()[0].highlight,
        Some(PreviewHighlight::Uncommon)
    );
    assert_eq!(panel.luxury_buttons()[0].tooltip, "Fish\r\nGUID: 1010200");
    assert_eq!(panel.basic_buttons()[0].highlight, None);

    // Switch product to 1010216 (Schnapps): highlights follow $IGUID.
    editor.set_product_guid("1010216");
    let report = editor.refresh_demand().unwrap();
    assert_eq!(report.rows.len(), 5);
    assert_eq!(report.selected_population.as_deref(), Some("15000000"));
    let update = editor.update_preview(&mut panel).unwrap().unwrap();
    assert_eq!(update.population_guid, "15000000");
    assert_eq!((update.basics, update.luxuries), (2, 3));
    assert_eq!(panel.product_guid(), "1010216");
    assert_eq!(
        panel.luxury_buttons()[1].product.as_deref(),
        Some("1010216")
    );
    assert_eq!(
        panel.luxury_buttons()[1].highlight,
        Some(PreviewHighlight::Uncommon)
    );
    assert_eq!(
        panel.luxury_buttons()[1].tooltip,
        "Schnapps\r\nGUID: 1010216"
    );
    assert_eq!(panel.luxury_buttons()[0].highlight, None);

    // No selection: update_preview only re-targets $IGUID (source only calls
    // UPDATEDEMANDPREVIEW when $SELID is non-empty, 71707).
    editor.set_product_guid("99999999");
    let report = editor.refresh_demand().unwrap();
    assert!(report.rows.is_empty());
    assert_eq!(editor.selected_population(), None);
    assert_eq!(editor.update_preview(&mut panel).unwrap(), None);
    assert_eq!(panel.product_guid(), "99999999");
    assert_eq!(panel.population_guid(), Some("15000000"));

    // Fresh $DEFPOPULATION without a selection: panel opens empty.
    let mut empty_panel = editor
        .open_preview(std::ptr::null_mut(), Lang::English, &f.resources)
        .unwrap();
    assert_eq!(empty_panel.product_guid(), "99999999");
    assert_eq!(empty_panel.population_guid(), None);
    assert!(empty_panel.basic_buttons().iter().all(|b| b.is_empty()));
    assert!(empty_panel.luxury_buttons().iter().all(|b| b.is_empty()));
    empty_panel.close();
    panel.close();
}

// ---------------------------------------------------------------------------
// 10. SAVEDEMANDDATA ($FNAME1 ModOps plan)
// ---------------------------------------------------------------------------

#[test]
fn demand_data_plan_matches_savedemanddata_and_is_valid_xml() {
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "1010216");
    editor.refresh_demand().unwrap();
    let working_path = f.layout.working_demands_path();
    let before = fs::read(&working_path).unwrap();

    let plan = editor.demand_data_plan().unwrap();
    assert_eq!(plan.product_guid, "1010216");
    assert_eq!(
        plan.populations,
        [
            "15000000".to_owned(),
            "15000001".to_owned(),
            "15000005".to_owned(),
            "112642".to_owned(),
            "112643".to_owned()
        ]
    );
    // Nothing was changed; the original writes all of it again.
    assert_eq!(plan.ops, []);
    // Without the table of the game everything is written:
    // 5 listed populations × 4 ops + 9 unlisted × 2 ops.
    fs::remove_file(
        f.layout
            .population_source_dir()
            .join("000000 [Demands].xml"),
    )
    .unwrap();
    let plan = editor.demand_data_plan().unwrap();
    assert_eq!(plan.ops.len(), 5 * 4 + 9 * 2);

    // Farmers block: addnextsibling → add → remove → replace.
    let farmers = &plan.ops[0..4];
    assert_eq!(farmers[0].op_type, "addNextSibling");
    assert_eq!(farmers[0].guid, "15000000");
    assert_eq!(
        farmers[0].path,
        "/Values/PopulationLevel7/PopulationInputs/Item[Product=1010216 or (not(../Item/Product=1010216))][last()]"
    );
    let placeholder = farmers[0].item.as_ref().unwrap();
    assert_eq!(placeholder.product, "999999999");
    assert_eq!(placeholder.comment, None);
    assert!(placeholder.fields.is_empty());
    assert_eq!(farmers[1].op_type, "add");
    assert_eq!(farmers[1].guid, "15000000");
    assert_eq!(farmers[1].path, "/Values/PopulationLevel7/PopulationInputs");
    assert_eq!(farmers[1].item.as_ref().unwrap().product, "1010216");
    assert_eq!(farmers[2].op_type, "remove");
    assert_eq!(farmers[2].guid, "15000000");
    assert_eq!(
        farmers[2].path,
        "/Values/PopulationLevel7/PopulationInputs/Item[Product=1010216]"
    );
    assert_eq!(farmers[2].item, None);
    assert_eq!(farmers[3].op_type, "replace");
    assert_eq!(farmers[3].guid, "15000000");
    assert_eq!(
        farmers[3].path,
        "/Values/PopulationLevel7/PopulationInputs/Item[Product=999999999]"
    );
    let replace = farmers[3].item.as_ref().unwrap();
    assert_eq!(replace.product, "1010216");
    assert_eq!(replace.comment.as_deref(), Some("Schnapps"));
    assert_eq!(
        replace.fields,
        [
            ("Amount", "0.000555556".to_owned()),
            ("MoneyValue", "30".to_owned()),
            ("HappinessValue", "8".to_owned()),
            ("FullWeightPopulationCount", "150".to_owned()),
            ("NoWeightPopulationCount", "99".to_owned()),
        ]
    );
    assert_eq!(
        replace
            .all_fields()
            .first()
            .map(|(tag, value)| (*tag, value.as_str())),
        Some(("Product", "1010216"))
    );

    // Explorers block (112642) fields.
    let explorers = &plan.ops[12..16];
    assert_eq!(explorers[0].guid, "112642");
    let explore_fields = &explorers[3].item.as_ref().unwrap().fields;
    assert_eq!(
        explore_fields
            .iter()
            .map(|(tag, value)| (*tag, value.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Amount", "0.00025"),
            ("MoneyValue", "35"),
            ("FullWeightPopulationCount", "500"),
            ("NoWeightPopulationCount", "499"),
            ("HeatValue", "12"),
        ]
    );

    // Jornaleros (15000005) includes SupplyWeight + RequiredToBeBuilding 24792.
    let jornaleros = &plan.ops[8..12];
    assert_eq!(jornaleros[0].guid, "15000005");
    let fields = &jornaleros[3].item.as_ref().unwrap().fields;
    assert_eq!(
        fields
            .iter()
            .map(|(tag, value)| (*tag, value.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Amount", "0.000555556"),
            ("SupplyWeight", "4"),
            ("MoneyValue", "25"),
            ("FullWeightPopulationCount", "300"),
            ("NoWeightPopulationCount", "299"),
            ("RequiredToBeBuilding", "24792"),
        ]
    );

    // Unlisted populations: add + remove pairs in $POPPOPULATIONGUIDS order.
    let unlisted = &plan.ops[20..];
    let expected_unlisted = [
        "15000002", "15000003", "15000004", "118745", "601379", "15000006", "114329", "114330",
        "5403",
    ];
    assert_eq!(unlisted.len(), expected_unlisted.len() * 2);
    for (chunk, guid) in unlisted.chunks(2).zip(expected_unlisted) {
        assert_eq!(chunk[0].op_type, "add");
        assert_eq!(chunk[0].guid, guid);
        assert_eq!(chunk[0].path, "/Values/PopulationLevel7/PopulationInputs");
        let item = chunk[0].item.as_ref().unwrap();
        assert_eq!(item.product, "1010216");
        assert_eq!(item.comment, None);
        assert!(item.fields.is_empty());
        assert_eq!(chunk[1].op_type, "remove");
        assert_eq!(chunk[1].guid, guid);
        assert_eq!(
            chunk[1].path,
            "/Values/PopulationLevel7/PopulationInputs/Item[Product=1010216]"
        );
        assert_eq!(chunk[1].item, None);
    }

    // XML output is well-formed and carries the same ModOps.
    let fragment = plan.to_fragment_xml();
    assert!(!fragment.contains("<ModOps>"));
    let wrapped = format!("<ModOps>{fragment}</ModOps>");
    let wrapped_doc = parse_valid_xml(wrapped.as_bytes());
    assert_eq!(
        wrapped_doc
            .descendants_named(wrapped_doc.root(), "ModOp")
            .count(),
        38
    );
    let full = plan.to_modops_xml();
    assert!(full.starts_with("<?xml version=\"1.0\"?>\n<ModOps>\n"));
    let full_doc = parse_valid_xml(full.as_bytes());
    assert_eq!(
        full_doc.descendants_named(full_doc.root(), "ModOp").count(),
        38
    );
    assert!(full.contains("<!--Schnapps-->"));
    assert!(full.contains(
        "<ModOp Type=\"replace\" GUID=\"15000000\" Path=\"/Values/PopulationLevel7/PopulationInputs/Item[Product=999999999]\">"
    ));
    assert!(full.contains("<Item>\n<!--Schnapps-->\n<Product>1010216</Product>"));
    assert!(full.contains("<RequiredToBeBuilding>24792</RequiredToBeBuilding>"));
    // The first replace path with "[last()]" is escaped only where needed.
    assert!(full.contains("Item[Product=1010216 or (not(../Item/Product=1010216))][last()]"));

    // Planning never touches the working file.
    assert_eq!(fs::read(&working_path).unwrap(), before);

    // Plan reflects edited values: update Farmers Schnapps and re-plan.
    // The rate 1800 is not touched, so the exact amount stays; the original saves
    // 1/1800 with 8 digits.
    select_and_load(&mut editor, "15000000").unwrap();
    assert!(editor.set_value(POPVAL_SUPPLYWEIGHT, "4"));
    assert!(editor.set_value(POPVAL_HEATVALUE, "2"));
    assert!(editor.save_demand_values().unwrap().modified);
    let plan = editor.demand_data_plan().unwrap();
    let replace = plan.ops[3].item.as_ref().unwrap();
    assert_eq!(
        replace.fields,
        [
            ("Amount", "0.000555556".to_owned()),
            ("SupplyWeight", "4".to_owned()),
            ("MoneyValue", "30".to_owned()),
            ("HappinessValue", "8".to_owned()),
            ("FullWeightPopulationCount", "150".to_owned()),
            ("NoWeightPopulationCount", "99".to_owned()),
            ("HeatValue", "2".to_owned()),
        ]
    );

    // Escaping/sanitising keeps the XML well-formed for hostile strings.
    let hostile = DemandDataPlan {
        product_guid: "A&B".to_owned(),
        populations: vec!["x".to_owned()],
        ops: vec![
            DemandDataModOp {
                op_type: "replace",
                guid: "G\"1".to_owned(),
                path: "/Item[Product=A&B]".to_owned(),
                item: Some(DemandDataItem {
                    product: "A&B".to_owned(),
                    comment: Some("Tom & Jerry -- <b> -".to_owned()),
                    fields: vec![("MoneyValue", "1 < 2 & 3 > 2".to_owned())],
                    others: String::new(),
                }),
            },
            DemandDataModOp {
                op_type: "remove",
                guid: "g".to_owned(),
                path: "/p".to_owned(),
                item: None,
            },
        ],
    };
    let xml = hostile.to_modops_xml();
    let doc = parse_valid_xml(xml.as_bytes());
    assert_eq!(doc.descendants_named(doc.root(), "ModOp").count(), 2);
    assert!(xml.contains("GUID=\"G&quot;1\""), "{xml}");
    assert!(xml.contains("<Product>A&amp;B</Product>"), "{xml}");
    assert!(xml.contains("<MoneyValue>1 &lt; 2 &amp; 3 &gt; 2</MoneyValue>"));
    let comment_start = xml.find("<!--").unwrap() + 4;
    let comment_end = xml[comment_start..].find("-->").unwrap() + comment_start;
    let comment = &xml[comment_start..comment_end];
    assert!(!comment.ends_with('-'), "{comment:?}");
    assert!(!comment.contains("--"), "{comment:?}");
    assert_eq!(hostile.ops[0].item.as_ref().unwrap().all_fields().len(), 2);

    // Missing / empty product cases.
    let empty =
        demand::build_demand_data_plan(&f.layout, "  ", &[], &GameTexts::default()).unwrap_err();
    assert!(empty.contains("empty product GUID"), "{empty}");
    assert_eq!(editor.rows().len(), 5);
}

// ---------------------------------------------------------------------------
// 10b. Synthetic temp-dir demands/population XML: exclusions, basic/luxury
// classification, save + resident max
// ---------------------------------------------------------------------------

#[test]
fn synthetic_demands_supply_sum_exclusions_and_save_flow() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let population_dir = app.join("EditorFiles/Population");
    fs::create_dir_all(&population_dir).unwrap();
    let demands = "<?xml version=\"1.0\"?>\n\
<ModOps>\n\
  <!-- START 15000000 [Bauern].xml -->\n\
  <ModOp GUID=\"15000000\" Type=\"replace\" Path=\"/\">\n\
    <Asset>\n\
      <Template>PopulationLevel7</Template>\n\
      <Values>\n\
        <Standard><GUID>15000000</GUID></Standard>\n\
        <PopulationLevel7>\n\
          <PopulationInputs>\n\
            <Item>\n\
              <Product>1001</Product>\n\
              <SupplyWeight>4</SupplyWeight>\n\
            </Item>\n\
            <Item>\n\
              <Product>1002</Product>\n\
              <SupplyWeight>7</SupplyWeight>\n\
              <ExcludePopulationFromMoneyAndConsumptionCalculation>1</ExcludePopulationFromMoneyAndConsumptionCalculation>\n\
            </Item>\n\
            <Item>\n\
              <Product>1003</Product>\n\
              <SupplyWeight>9</SupplyWeight>\n\
              <RequiredToBeBuilding>24792</RequiredToBeBuilding>\n\
            </Item>\n\
            <Item>\n\
              <Product>1004</Product>\n\
              <SupplyWeight>8</SupplyWeight>\n\
              <RequiredToBeBuilding>24793</RequiredToBeBuilding>\n\
            </Item>\n\
            <Item>\n\
              <Product>1005</Product>\n\
              <SupplyWeight>2</SupplyWeight>\n\
              <RequiredToBeBuilding>112091</RequiredToBeBuilding>\n\
            </Item>\n\
            <Item>\n\
              <Product>1006</Product>\n\
              <SupplyWeight>5</SupplyWeight>\n\
              <HappinessValue>5</HappinessValue>\n\
            </Item>\n\
            <Item>\n\
              <Product>1007</Product>\n\
              <HappinessValue>6</HappinessValue>\n\
            </Item>\n\
          </PopulationInputs>\n\
        </PopulationLevel7>\n\
      </Values>\n\
    </Asset>\n\
  </ModOp>\n\
  <!-- END 15000000 [Bauern].xml -->\n\
  <!-- START 15000001 [Arbeiter].xml -->\n\
  <ModOp GUID=\"15000001\" Type=\"replace\" Path=\"/\">\n\
    <Asset>\n\
      <Template>PopulationLevel7</Template>\n\
      <Values>\n\
        <Standard><GUID>15000001</GUID></Standard>\n\
        <PopulationLevel7>\n\
          <PopulationInputs>\n\
            <Item>\n\
              <Product>1001</Product>\n\
              <Amount>0.001</Amount>\n\
              <SupplyWeight>3</SupplyWeight>\n\
              <MoneyValue>10</MoneyValue>\n\
              <HappinessValue>4</HappinessValue>\n\
            </Item>\n\
            <Item>\n\
              <Product>2002</Product>\n\
              <MoneyValue>12</MoneyValue>\n\
            </Item>\n\
          </PopulationInputs>\n\
        </PopulationLevel7>\n\
      </Values>\n\
    </Asset>\n\
  </ModOp>\n\
  <!-- END 15000001 [Arbeiter].xml -->\n\
</ModOps>\n";
    fs::write(population_dir.join("000000 [Demands].xml"), demands).unwrap();
    let building = |guid: &str, max: &str| {
        format!(
            "<ModOps><ModOp GUID=\"{guid}\" Type=\"replace\" Path=\"//Residence7/ResidentMax\"><ResidentMax>{max}</ResidentMax></ModOp></ModOps>"
        )
    };
    fs::write(
        population_dir.join("1010343 [Bauernhaus].xml"),
        building("1010343", "15"),
    )
    .unwrap();
    fs::write(
        population_dir.join("1010344 [Arbeiterhaus].xml"),
        building("1010344", "20"),
    )
    .unwrap();

    let layout = DemandLayout::new(&app);
    let mut editor = PopulationDemandEditor::new(layout.clone());
    editor.set_product_guid("1001");

    // REFRESHDEMAND via the startup-style copy; names fall back to GUIDs
    // (empty TEXTFORID dictionary).
    let report = editor.refresh_demand().unwrap();
    assert_eq!(report.rows.len(), 2);
    let farmers = &report.rows[0];
    assert_eq!(farmers.population_guid, "15000000");
    assert_eq!(farmers.name, "15000000");
    // 4 + 2 + 5 = 11: 1002 excluded flag, 1003/1004 required buildings
    // 24792/24793; 1005 (other required building) and 1006 count.
    assert_eq!((farmers.sum, farmers.max), (11, 15));
    assert_eq!(farmers.balance, SupplyBalance::Under);
    assert_eq!(farmers.text, "11/15");
    assert_eq!(farmers.colour, Some(COL_RED));
    let workers = &report.rows[1];
    assert_eq!(workers.population_guid, "15000001");
    assert_eq!((workers.sum, workers.max), (3, 20));
    assert_eq!(workers.text, "3/20");
    assert_eq!(workers.colour, Some(COL_RED));
    assert_eq!(report.selected_population.as_deref(), Some("15000000"));
    assert_eq!(editor.demand_supply_sum("15000000").unwrap(), 11);
    assert_eq!(editor.demand_supply_sum("15000001").unwrap(), 3);
    assert_eq!(editor.demand_supply_sum("nope").unwrap(), 0);

    // Preview classification: Basics = SupplyWeight present AND
    // HappinessValue absent; GET*NEEDS: basic = SupplyWeight > 0, luxury =
    // SupplyWeight 0/absent.
    let summary = demands_of(&editor, "15000000").unwrap();
    let basics = &summary.basics;
    let luxuries = &summary.luxuries;
    assert_eq!(*basics, ["1001", "1002", "1003", "1004", "1005"]);
    assert_eq!(*luxuries, ["1006", "1007"]);
    assert_eq!(summary.supply_sum, 11);
    assert_eq!(summary.residents_max, 15);
    assert_eq!(
        demand::needs_for_index(editor.layout(), 0)
            .unwrap()
            .both()
            .join("|"),
        "1001|1002|1003|1004|1005|1006|1007"
    );

    // REFRESHDEMANDVALUES on Farmers 1001: no Amount element → empty field
    // (not an error, no note); SupplyWeight 4 → Basics.
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.category, DemandCategory::Basics);
    assert_eq!(view.values.amount, "");
    assert_eq!(view.values.supply_weight, "4");
    assert_eq!(view.values.happiness_value, "");
    assert!(view.notes.is_empty());

    // Edit 1001 and save: 1/1800 = 0.00055556; new sum 6 + 2 + 5 = 13.
    assert!(editor.set_value(POPVAL_AMOUNT, "1800"));
    assert!(editor.set_value(POPVAL_SUPPLYWEIGHT, "6"));
    assert!(editor.set_value(POPVAL_MONEYVALUE, "25"));
    assert!(editor.set_value(POPVAL_HAPPINESSVALUE, "9"));
    let report = editor.save_demand_values().unwrap();
    assert_eq!(report.product_guid, "1001");
    assert!(!report.item_created);
    assert_eq!(
        report.fields_written,
        ["Amount", "SupplyWeight", "MoneyValue", "HappinessValue"]
    );
    assert!(report.fields_removed.is_empty());
    assert_eq!(report.amount_written.as_deref(), Some("0.00055556"));
    assert_eq!(report.category, DemandCategory::Luxury);
    assert_eq!(report.rows.len(), 2);
    assert_eq!((report.rows[0].sum, report.rows[0].max), (13, 15));
    assert_eq!(report.rows[0].text, "13/15(!)");
    assert_eq!(report.rows[0].colour, Some(COL_RED));
    assert_eq!((report.rows[1].sum, report.rows[1].max), (3, 20));
    assert_eq!(report.rows[1].text, "3/20(!)");
    assert_eq!(report.rows[1].colour, Some(COL_RED));
    assert!(report.path.starts_with(app.join("Temp/Population")));

    let after = fs::read(&report.path).unwrap();
    let after_text = String::from_utf8(after.clone()).unwrap();
    let doc = parse_valid_xml(&after);
    let item = item_element(&doc, "15000000", "1001").unwrap();
    assert_eq!(
        item_child_names(&doc, item),
        [
            "Product",
            "Amount",
            "SupplyWeight",
            "MoneyValue",
            "HappinessValue"
        ]
    );
    assert_eq!(
        doc.child_text(item, "Amount").as_deref(),
        Some("0.00055556")
    );
    assert_eq!(doc.child_text(item, "SupplyWeight").as_deref(), Some("6"));
    assert_eq!(doc.child_text(item, "MoneyValue").as_deref(), Some("25"));
    assert_eq!(doc.child_text(item, "HappinessValue").as_deref(), Some("9"));
    assert!(doc.child(item, "SupplyWeight").is_some());
    assert!(doc.child(item, "HappinessValue").is_some());
    let before_text = String::from_utf8(
        fs::read(layout.population_source_dir().join("000000 [Demands].xml")).unwrap(),
    )
    .unwrap();
    // The workers keep their values.
    assert_eq!(
        asset_block(&after_text, "15000001"),
        asset_block(&before_text, "15000001")
    );

    // Updated summary: 1001 moved to the Luxury preview, sum 13.
    let summary = demands_of(&editor, "15000000").unwrap();
    let luxuries = &summary.luxuries;
    assert_eq!(*luxuries, ["1001", "1006", "1007"]);
    assert_eq!(summary.supply_sum, 13);

    // Round-trip + Workers item (Amount 0.001 → 1000, HappinessValue 4).
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.values.amount, "1800");
    assert_eq!(view.values.supply_weight, "6");
    assert_eq!(view.values.money_value, "25");
    assert_eq!(view.values.happiness_value, "9");
    let view = select_and_load(&mut editor, "15000001").unwrap().unwrap();
    assert_eq!(view.category, DemandCategory::Luxury);
    assert_eq!(view.values.amount, "1000");
    assert_eq!(view.values.supply_weight, "3");
    assert_eq!(view.values.money_value, "10");
    assert_eq!(view.values.happiness_value, "4");

    // RESIDENTSMAX on the synthetic building XML + row colours.
    assert_eq!(editor.set_residents_max("15000000", "20").unwrap(), 15);
    let report = editor.refresh_demand().unwrap();
    assert_eq!((report.rows[0].sum, report.rows[0].max), (13, 20));
    assert_eq!(report.rows[0].balance, SupplyBalance::Under);
    assert_eq!(report.rows[0].text, "13/20");
    assert_eq!(report.rows[0].colour, Some(COL_RED));
    assert_eq!(editor.set_residents_max("15000000", "5").unwrap(), 20);
    let report = editor.refresh_demand().unwrap();
    assert_eq!((report.rows[0].sum, report.rows[0].max), (13, 5));
    assert_eq!(report.rows[0].balance, SupplyBalance::Over);
    assert_eq!(report.rows[0].text, "13/5");
    assert_eq!(report.rows[0].colour, Some(COL_YELLOW));
    assert_eq!(editor.set_residents_max("15000000", "13").unwrap(), 5);
    let report = editor.set_selected_residents_max("13").unwrap();
    // set_selected_residents_max runs REFRESHDEMAND(0), selecting row 0.
    assert_eq!(report.selected_population.as_deref(), Some("15000000"));
    assert_eq!((report.rows[0].sum, report.rows[0].max), (13, 13));
    assert_eq!(report.rows[0].balance, SupplyBalance::Equal);
    assert_eq!(report.rows[0].text, "13/13");
    assert_eq!(report.rows[0].colour, None);
    let temp_building =
        fs::read_to_string(app.join("Temp/Population/1010343 [Bauernhaus].xml")).unwrap();
    assert!(
        temp_building.contains("<ResidentMax>13</ResidentMax>"),
        "{temp_building}"
    );
    let original_building =
        fs::read_to_string(population_dir.join("1010343 [Bauernhaus].xml")).unwrap();
    assert!(original_building.contains("<ResidentMax>15</ResidentMax>"));
}

// ---------------------------------------------------------------------------
// 11. Error paths: missing / corrupt XML, missing assets, errors stored
// ---------------------------------------------------------------------------

#[test]
fn error_paths_missing_and_corrupt_xml() {
    // Empty layout: no EditorFiles/Population, no working copy.
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let layout = DemandLayout::new(&app);
    let mut editor = PopulationDemandEditor::new(layout.clone());
    editor.set_product_guid("1010200");
    let err = editor.refresh_demand().unwrap_err();
    assert!(err.contains("refreshDemand"), "{err}");
    assert!(editor.rows().is_empty());
    assert_eq!(editor.selected_population(), None);
    assert_eq!(editor.last_error(), Some(err.as_str()));
    assert!(!app.join("Temp/Population").exists());
    assert!(editor.refresh_demand().is_err());
    assert!(editor.refresh_demand().is_err());
    // No selection: REFRESHDEMANDVALUES returns the empty state without
    // touching the missing working file (50205–50219).
    let view = editor.refresh_demand_values().unwrap();
    assert_eq!(view.category, DemandCategory::SelectPopulation);
    assert_eq!(view.population_guid, None);
    let err = editor.save_demand_values().unwrap_err();
    assert!(err.contains("no population selected"), "{err}");
    let err = editor.delete_consumer().unwrap_err();
    assert!(err.contains("no population selected"), "{err}");
    let err = editor.reset_population("15000000").unwrap_err();
    assert!(err.contains("no reset file"), "{err}");
    assert!(editor.demand_supply_sum("15000000").is_err());
    assert!(demands_of(&editor, "15000000").is_err());
    assert!(editor.demand_data_plan().is_err());
    assert!(demand::needs_for_index(editor.layout(), 0).is_err());
    assert_eq!(editor.residents_max("15000000"), 0);
    assert!(editor.set_residents_max("15000000", "5").is_err());
    assert!(
        demand::build_demand_data_plan(
            &layout,
            "1010200",
            &["15000000".to_owned()],
            &GameTexts::default(),
        )
        .is_err()
    );
    // Nothing was created in the empty layout.
    assert!(!app.exists());

    // Corrupt working demands on the shipped fixture.
    let Some(f) = fixture() else {
        return;
    };
    let mut editor = editor_for(&f, "1010200");
    editor.refresh_demand().unwrap();
    select_and_load(&mut editor, "15000000").unwrap();
    let working_path = f.layout.working_demands_path();
    let good = fs::read(&working_path).unwrap();
    // DTD declaration → rejected by DemandsDatabase::parse_bytes (same
    // validation as demand_ui); rootless/truncated files are rejected too.
    let corrupt = b"<!DOCTYPE ModOps><ModOps/>".to_vec();
    fs::write(&working_path, &corrupt).unwrap();

    let err = editor.refresh_demand_values().unwrap_err();
    assert!(err.contains("refreshDemandValues"), "{err}");
    assert_eq!(editor.last_error(), Some(err.as_str()));
    // 50229–50230: returns before clearing/loading the values.
    assert_eq!(editor.value(POPVAL_AMOUNT), "2400");
    assert_eq!(editor.selected_population(), Some("15000000"));
    assert_eq!(editor.category(), DemandCategory::Basics);

    let err = editor.save_demand_values().unwrap_err();
    assert!(err.contains("saveDemandValues"), "{err}");
    assert_eq!(fs::read(&working_path).unwrap(), corrupt);
    let err = editor.delete_consumer().unwrap_err();
    assert!(err.contains("delConsumer"), "{err}");
    assert_eq!(fs::read(&working_path).unwrap(), corrupt);
    assert_eq!(editor.rows().len(), 2);
    assert_eq!(editor.selected_population(), Some("15000000"));
    assert!(demands_of(&editor, "15000000").is_err());
    assert!(editor.demand_supply_sum("15000000").is_err());
    assert!(editor.demand_data_plan().is_err());

    let err = editor.refresh_demand().unwrap_err();
    assert!(err.contains("refreshDemand"), "{err}");
    assert!(editor.rows().is_empty());
    assert_eq!(editor.selected_population(), None);

    // Restore the good file, select a row, then remove the working file.
    fs::write(&working_path, &good).unwrap();
    editor.refresh_demand().unwrap();
    select_and_load(&mut editor, "15000000").unwrap();
    fs::remove_file(&working_path).unwrap();
    let err = editor.refresh_demand_values().unwrap_err();
    assert!(err.contains("refreshDemandValues"), "{err}");
    let err = editor.save_demand_values().unwrap_err();
    assert!(err.contains("saveDemandValues"), "{err}");
    assert!(
        !working_path.exists(),
        "save must not create the demands file"
    );
    let err = editor.delete_consumer().unwrap_err();
    assert!(err.contains("delConsumer"), "{err}");
    assert!(!working_path.exists());
    assert!(editor.demand_data_plan().is_err());
    assert!(editor.reset_population("15000000").is_err());
    assert!(editor.refresh_demand().is_err());
    assert!(editor.rows().is_empty());

    // Restore, select Farmers, then replace the database by a valid document
    // without the Farmers asset: save reports "not found"; delete is the
    // honest no-item path (removes the row, records a note, file unchanged).
    fs::write(&working_path, &good).unwrap();
    editor.refresh_demand().unwrap();
    select_and_load(&mut editor, "15000000").unwrap();
    let other_only = "<?xml version=\"1.0\"?>\n<ModOps>\n<ModOp GUID=\"112642\" Type=\"replace\" Path=\"/\">\n<Asset>\n<Template>PopulationLevel7</Template>\n<Values>\n<Standard><GUID>112642</GUID></Standard>\n<PopulationLevel7>\n<PopulationInputs>\n<Item>\n<Product>1010216</Product>\n<MoneyValue>35</MoneyValue>\n</Item>\n</PopulationInputs>\n</PopulationLevel7>\n</Values>\n</Asset>\n</ModOp>\n</ModOps>\n";
    fs::write(&working_path, other_only).unwrap();
    let err = editor.save_demand_values().unwrap_err();
    assert!(err.contains("not found"), "{err}");
    assert_eq!(fs::read_to_string(&working_path).unwrap(), other_only);
    let deleted = editor.delete_consumer().unwrap();
    assert!(!deleted.removed_from_xml);
    assert_eq!(deleted.population_guid, "15000000");
    assert_eq!(deleted.selected_index, Some(0));
    assert_eq!(deleted.selected_population.as_deref(), Some("15000001"));
    assert!(
        deleted.notes[0].contains("has no item"),
        "{:?}",
        deleted.notes
    );
    assert_eq!(fs::read_to_string(&working_path).unwrap(), other_only);
    editor.set_product_guid("1010216");
    let report = editor.refresh_demand().unwrap();
    assert_eq!(report.rows.len(), 1);
    let explorers = &report.rows[0];
    assert_eq!(explorers.population_guid, "112642");
    assert_eq!((explorers.sum, explorers.max), (0, 10));
    assert_eq!(explorers.balance, SupplyBalance::Under);
    assert_eq!(explorers.text, "0/10");
    assert_eq!(explorers.colour, Some(COL_RED));
    let summary = demands_of(&editor, "112642").unwrap();
    assert_eq!(summary.supply_sum, 0);
    assert_eq!(summary.residents_max, 10);
}

// ---------------------------------------------------------------------------
// 12. The shipped ModTool_5.5 tree is read-only
// ---------------------------------------------------------------------------

#[test]
fn never_writes_into_shipped_tree() {
    let shipped_population = shipped_root().join("EditorFiles/Population");
    if !shipped_population.is_dir() || !shipped_root().join("res").is_dir() {
        return;
    }
    let before = snapshot_tree(&shipped_population);
    assert!(before.contains_key("000000 [Demands].xml"));
    assert!(before.len() >= 14);

    let Some(f) = fixture() else {
        return;
    };
    assert_ne!(f.layout.app_dir(), shipped_root());
    assert_ne!(
        f.layout.population_source_dir(),
        shipped_population.as_path()
    );
    assert!(
        f.layout
            .working_demands_path()
            .starts_with(f.app.join("Temp/Population"))
    );

    // Full editing flow: refresh, select, save, add, delete, reset attempt,
    // resident max write, needs, save plan.
    let mut editor = editor_for(&f, "1010216");
    editor.refresh_demand().unwrap();
    select_and_load(&mut editor, "15000000").unwrap();
    assert!(editor.set_value(POPVAL_AMOUNT, "3600"));
    assert!(editor.set_value(POPVAL_SUPPLYWEIGHT, "4"));
    let saved = editor.save_demand_values().unwrap();
    assert!(saved.modified);
    assert!(saved.path.starts_with(&f.app));
    assert_eq!(
        editor.set_selected_residents_max("15").unwrap().rows[0].max,
        15
    );
    assert!(
        f.layout
            .working_building_path("1010343 [Bauernhaus].xml")
            .starts_with(&f.app)
    );
    editor.set_product_guid("424242");
    editor.refresh_demand().unwrap();
    let added = editor.add_consumer(&guids("601379")).unwrap();
    let save = added.save.as_ref().unwrap();
    assert!(save.path.starts_with(&f.app));
    editor.refresh_demand().unwrap();
    assert!(editor.delete_consumer().unwrap().removed_from_xml);
    let err = editor.reset_population("15000000").unwrap_err();
    assert!(err.contains("no reset file"));
    // DB fallback for Farmers now includes Schnapps (SupplyWeight was set to
    // 4 in this test, and GETBASICNEEDS only requires SupplyWeight > 0).
    assert_eq!(
        demand::needs_for_index(editor.layout(), 0).unwrap().basic,
        ["120020", "1010200", "1010216", "1010237"]
    );
    assert!(editor.demand_data_plan().is_ok());

    // Shipped fixture is byte- and mtime-identical (including the pristine
    // 000000 [Demands].xml used for the copy).
    let after = snapshot_tree(&shipped_population);
    assert_eq!(before.len(), after.len());
    for (name, (bytes, modified)) in &before {
        let (after_bytes, after_modified) = after
            .get(name)
            .unwrap_or_else(|| panic!("shipped file {name} disappeared"));
        assert_eq!(bytes, after_bytes, "shipped file {name} changed");
        assert_eq!(
            modified, after_modified,
            "shipped file {name} was rewritten"
        );
    }
    let shipped_demands =
        fs::read_to_string(shipped_population.join("000000 [Demands].xml")).unwrap();
    // Fish / Schnapps original values are intact in the shipped tree.
    assert!(shipped_demands.contains("<Amount>0.000555556</Amount>"));
    assert!(shipped_demands.contains("<Amount>0.0004166667</Amount>"));
    // The temp copy did change (only inside the temp app root).
    let temp_text = fs::read_to_string(f.layout.working_demands_path()).unwrap();
    assert_ne!(temp_text, shipped_demands);
}

/// A demand of the game keeps what the window has no field for, and other populations stay out
/// of the mod.
#[test]
fn a_changed_demand_keeps_its_other_values() {
    let folder = tempfile::tempdir().unwrap();
    let layout = DemandLayout::new(folder.path());
    let population = |guid: &str, items: &str| {
        format!(
            "<ModOps><ModOp GUID=\"{guid}\"><Asset><Template>PopulationLevel7</Template><Values>\
             <Standard><GUID>{guid}</GUID></Standard><PopulationLevel7><PopulationInputs>{items}\
             </PopulationInputs></PopulationLevel7></Values></Asset></ModOp></ModOps>"
        )
    };
    let bonus = "<Item><Product>1010235</Product><Amount>0.0004</Amount>\
         <SupplyWeight>1</SupplyWeight><AdditionalGlobalUnlockRequirement>\
         <Population>15000001</Population></AdditionalGlobalUnlockRequirement>\
         <IsBonusNeed>1</IsBonusNeed></Item>";
    let hacienda = "<Item><Product>1010235</Product><Amount>0.0003</Amount>\
         <SupplyWeight>4</SupplyWeight><RequiredBuildings><Item>\
         <RequiredBuilding>24792</RequiredBuilding></Item></RequiredBuildings></Item>\
         <Item><Product>7</Product><SupplyWeight>10</SupplyWeight></Item>";
    let files = layout.editor_files();
    fs::create_dir_all(files.join("Population")).unwrap();
    fs::create_dir_all(files.join("PopulationLevel7/org")).unwrap();
    // The table of 2022 does not have the bonus need yet.
    fs::write(
        files.join("Population/000000 [Demands].xml"),
        population("15000000", ""),
    )
    .unwrap();
    for (guid, items) in [("15000000", bonus), ("15000005", hacienda)] {
        let path = files.join(format!("PopulationLevel7/org/{guid} [P].xml"));
        fs::write(path, population(guid, items)).unwrap();
    }
    let mut editor = PopulationDemandEditor::new(layout);
    editor.set_product_guid("1010235");
    editor.refresh_demand().unwrap();
    let rows = editor.rows();
    let guids: Vec<_> = rows.iter().map(|row| &row.population_guid).collect();
    assert_eq!(guids, ["15000000", "15000005"]);
    assert_eq!(
        editor.demand_supply_sum("15000005").unwrap(),
        10,
        "goods for the hacienda quarters do not count"
    );
    assert_eq!(editor.demand_data_plan().unwrap().ops, []);

    // 0.0003 is shown as 3333.
    select_and_load(&mut editor, "15000005").unwrap();
    assert!(editor.set_value(POPVAL_MONEYVALUE, "9"));
    editor.save_demand_values().unwrap();
    let plan = editor.demand_data_plan().unwrap();
    assert_eq!(plan.ops.len(), 4);
    assert!(plan.ops.iter().all(|op| op.guid == "15000005"));
    let xml = plan.to_modops_xml();
    parse_valid_xml(xml.as_bytes());
    for part in [
        "<Amount>0.0003</Amount>",
        "<MoneyValue>9</MoneyValue>",
        "<RequiredBuildings><Item><RequiredBuilding>24792</RequiredBuilding></Item></RequiredBuildings>",
    ] {
        assert!(xml.contains(part), "{part} is missing in {xml}");
    }
}

// ---------------------------------------------------------------------------
// 13. A failed SAVEDEMANDVALUES is shown to the user
// ---------------------------------------------------------------------------

const PRODUCT_DEMAND_ASSETS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<AssetList>
  <Assets>
<Asset>
  <Template>Product</Template>
  <Values>
    <Standard>
      <GUID>1010200</GUID>
      <Name>Fish</Name>
      <IconFilename>data/ui/2kimages/main/3dicons/icon_fish.png</IconFilename>
      <InfoDescription>11787</InfoDescription>
    </Standard>
    <Product>
      <ProductCategory>11702</ProductCategory>
      <BasePrice>5</BasePrice>
      <CivLevel>1</CivLevel>
      <AssociatedRegion>Moderate</AssociatedRegion>
    </Product>
  </Values>
</Asset>
<Asset>
  <Template>Text</Template>
  <Values>
    <Standard><GUID>11787</GUID></Standard>
    <Text><LocaText><English><Text>Fish description</Text></English></LocaText></Text>
  </Values>
</Asset>
  </Assets>
</AssetList>
"#;

#[test]
fn product_editor_shows_failed_save_demand_values() {
    let source = shipped_root().join("EditorFiles/Population");
    let res = shipped_root().join("res");
    if !source.is_dir() || !res.is_dir() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("ModTool");
    let editor_files = app.join("EditorFiles");
    copy_dir_all(&source, &editor_files.join("Population"));
    let texts_dir = temp.path().join("texts");
    write_texts(&texts_dir);
    let assets = app.join("assets.xml");
    fs::write(&assets, PRODUCT_DEMAND_ASSETS).unwrap();
    let previous_root = std::env::var_os("MODTOOL_APP_ROOT");
    unsafe { std::env::set_var("MODTOOL_APP_ROOT", &app) };
    let mut editor = ProductApp::new(LaunchOptions {
        editor: EditorKind::Product,
        assets: Some(assets),
        res: Some(res),
        editor_files: Some(editor_files),
        texts: Some(texts_dir),
        guid: Some("1010200".to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    })
    .expect("ProductApp::new");
    assert_eq!(editor.run_loop(), None);
    {
        let form = editor.test_form();
        assert!(form.listview_count("$PRODPOP_LRESIDENTSLIST") > 0);
        assert!(form.listview_selected("$PRODPOP_LRESIDENTSLIST").is_some());
    }
    let working = app
        .join("Temp")
        .join("Population")
        .join("000000 [Demands].xml");
    assert!(working.is_file(), "{}", working.display());
    fs::remove_file(&working).unwrap();
    let form = editor.test_form();
    let id = form
        .control_id_for_var("$PRODPOP_BTRATEUP1")
        .expect("rate button");
    let window = form.hwnd as isize;
    editor.test_event(UiEvent::Command {
        window,
        id,
        code: 0,
    });
    match previous_root {
        Some(value) => unsafe { std::env::set_var("MODTOOL_APP_ROOT", value) },
        None => unsafe { std::env::remove_var("MODTOOL_APP_ROOT") },
    }
    let history = editor.test_messages().history();
    assert_eq!(history.len(), 1, "{history:?}");
    let notice = &history[0];
    let lines: Vec<&str> = notice.split("\r\n").collect();
    assert_eq!(
        lines.first().copied(),
        Some("err: saveDemandValues()"),
        "{notice}"
    );
    assert_eq!(lines.len(), 2, "{notice}");
    assert!(
        lines[1].contains(&working.display().to_string()),
        "{notice}"
    );
    assert!(lines[1].contains("os error 2"), "{notice}");
}
