//! The Product window with a small game file.

use std::fs;
use std::path::Path;

use super::demand::PopulationDemandEditor;
use super::save::product_demand_fragment;
use super::*;
use crate::program::app::{lock_pending_load_guid_for_test, take_pending_load_guid};
use crate::windows::demand_ui::DemandLayout;

impl ProductApp {
    /// Test/evidence instrumentation: click handler (`BN_CLICKED`).
    #[doc(hidden)]
    pub fn test_click(&mut self, var: &str) {
        if let Some(id) = self.form.control_id_for_var(var) {
            self.handle_command(id, 0);
        }
    }

    /// Test/evidence instrumentation: trigger CHECKKEYBOARD handling (F9 etc.).
    #[doc(hidden)]
    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }
}

/// The Product export appends the `SAVEDEMANDDATA` ModOps plan
/// (56238–56309, 71753) built from the demand editor's working copy.
#[test]
fn product_demand_fragment_emits_savedemanddata_modops() {
    let template = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../ModTool_5.5/ModTool/EditorFiles/Population/000000 [Demands].xml");
    if !template.is_file() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let population = dir.path().join("EditorFiles").join("Population");
    fs::create_dir_all(&population).expect("population dir");
    fs::copy(&template, population.join("000000 [Demands].xml")).expect("copy demands");
    let mut demand = PopulationDemandEditor::new(DemandLayout::new(dir.path()));
    demand.set_product_guid("114890");
    let report = demand.refresh_demand().expect("refresh demand");
    assert!(!report.rows.is_empty());
    let first = report.rows[0].population_guid.clone();
    demand.select_population(&first);
    demand.set_value(3, "7");
    let _ = demand.save_demand_values();
    let fragment = product_demand_fragment(Some(&demand)).expect("demand fragment");
    assert!(
        fragment.contains("<ModOp Type=\"addnextsibling\" GUID=\"112642\""),
        "{fragment}"
    );
    assert!(fragment.contains("<Product>114890</Product>"), "{fragment}");
    assert!(
        fragment.contains("<MoneyValue>7</MoneyValue>"),
        "{fragment}"
    );
    assert_eq!(product_demand_fragment(None).unwrap(), "");
}

const PRODUCT_PICKER_ASSETS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<AssetList>
  <Assets>
<Asset>
  <Template>Product</Template>
  <Values>
    <Standard>
      <GUID>1010253</GUID>
      <Name>cotton</Name>
      <IconFilename>data/ui/2kimages/main/3dicons/icon_cotton.png</IconFilename>
      <InfoDescription>11787</InfoDescription>
    </Standard>
    <Product>
      <ProductCategory>11702</ProductCategory>
      <BasePrice>5</BasePrice>
      <CivLevel>2</CivLevel>
      <AssociatedRegion>Moderate</AssociatedRegion>
    </Product>
  </Values>
</Asset>
<Asset>
  <Template>Product</Template>
  <Values>
    <Standard>
      <GUID>1010254</GUID>
      <Name>clothes</Name>
      <IconFilename>data/ui/2kimages/main/3dicons/icon_clothes.png</IconFilename>
      <InfoDescription>11787</InfoDescription>
    </Standard>
    <Product>
      <ProductCategory>11703</ProductCategory>
      <BasePrice>10</BasePrice>
      <CivLevel>2</CivLevel>
      <AssociatedRegion>Moderate</AssociatedRegion>
    </Product>
    <FactoryBase>
      <FactoryInputs><Item><Product>1010253</Product><Amount>1</Amount></Item></FactoryInputs>
      <FactoryOutputs><Item><Product>1010253</Product><Amount>1</Amount></Item></FactoryOutputs>
    </FactoryBase>
  </Values>
</Asset>
<Asset>
  <Template>FarmBuilding</Template>
  <Values>
    <Standard>
      <GUID>1010262</GUID>
      <Name>grain_farm</Name>
      <InfoDescription>11787</InfoDescription>
    </Standard>
    <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
    <FactoryBase>
      <FactoryOutputs><Item><Product>1010253</Product><Amount>1</Amount></Item></FactoryOutputs>
      <CycleTime>60</CycleTime>
    </FactoryBase>
  </Values>
</Asset>
<Asset>
  <Template>Text</Template>
  <Values>
    <Standard><GUID>11787</GUID></Standard>
    <Text><LocaText><English><Text>inline description</Text></English></LocaText></Text>
  </Values>
</Asset>
  </Assets>
</AssetList>
"#;

const PRODUCT_PICKER_TEXTS: &str = r#"<TextExport><Texts>
  <Text><GUID>1010253</GUID><Text>Cotton</Text></Text>
  <Text><GUID>1010254</GUID><Text>Clothes</Text></Text>
  <Text><GUID>11787</GUID><Text>inline description</Text></Text>
  <Text><GUID>11702</GUID><Text>Resource</Text></Text>
  <Text><GUID>11703</GUID><Text>Luxury</Text></Text>
  <Text><GUID>502037</GUID><Text>My list</Text></Text>
</Texts></TextExport>
"#;

const AMMUNITION_846: &str = r#"<Asset>
  <Template>Product_Ammunition</Template>
  <Values>
    <Standard>
      <GUID>846</GUID>
      <Name>Bombs</Name>
      <IconFilename>data/ui/2kimages/main/3dicons/drop_goods/icon_dropgood_bomb_b.png</IconFilename>
      <InfoDescription>852</InfoDescription>
    </Standard>
    <Text>
      <LocaText><English><Text>Bombs</Text><Status>Exported</Status></English></LocaText>
      <LineID>56088</LineID>
    </Text>
    <Locked><DLCDependency>24962</DLCDependency></Locked>
    <Product>
      <StorageLevel>Building</StorageLevel>
      <ProductCategory>851</ProductCategory>
      <BasePrice>8900</BasePrice>
      <CivLevel>2</CivLevel>
      <AssociatedRegion>Colony01;Moderate</AssociatedRegion>
      <ProductionRegions>
        <Item><RegionType>Colony01</RegionType></Item>
      </ProductionRegions>
    </Product>
    <ExpeditionAttribute>
      <BaseMorale>0</BaseMorale>
      <ExpeditionAttributes>
        <Item><Attribute>Melee</Attribute><Amount>25</Amount></Item>
      </ExpeditionAttributes>
      <FluffText>8863</FluffText>
    </ExpeditionAttribute>
    <BombardmentAmmo>
      <TargetMode>456</TargetMode>
      <BombardmentProjectile>1047</BombardmentProjectile>
      <MaxProjectilesPerShaft>25</MaxProjectilesPerShaft>
      <AmmoPerProjectile>1</AmmoPerProjectile>
      <BarrageDecalRadius>9</BarrageDecalRadius>
      <BarrageRadius>8</BarrageRadius>
      <BarrageMinimumDistance>5.5</BarrageMinimumDistance>
      <AmmoDescription>852</AmmoDescription>
      <MarkerColors>
        <TargetOnWater>654245888</TargetOnWater>
        <TargetDisabled>466174016</TargetDisabled>
      </MarkerColors>
      <MaxProjectileDelay>3</MaxProjectileDelay>
    </BombardmentAmmo>
  </Values>
</Asset>
"#;

fn value_leaves(
    document: &modtool_core::asset_xml::Document,
    node: modtool_core::asset_xml::NodeId,
    path: &str,
    out: &mut std::collections::BTreeMap<String, String>,
) {
    let mut element = false;
    for child in document.child_elements(node) {
        element = true;
        let name = document.name(child).unwrap_or_default();
        value_leaves(document, child, &format!("{path}/{name}"), out);
    }
    if !element {
        let text = document
            .text_content(node)
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
        out.insert(path.to_owned(), text);
    }
}

#[test]
fn product_id_picker_lists_ids_of_the_loaded_game() {
    use crate::test_drive::{ESCAPE, then, then_choose};

    let dir = tempfile::tempdir().expect("tempdir");
    let extra = r#"
<Asset><Template>Product</Template><Values><Standard><GUID>840</GUID><Name>SA Gas</Name><ID>ProductSAGas</ID></Standard></Values></Asset>
<Asset><Template>Product</Template><Values><Standard><GUID>536</GUID><Name>Region Mail</Name><ID>ProductDeliveredMail</ID></Standard></Values></Asset>
<Asset><Template>Product</Template><Values><Standard><GUID>1010196</GUID><Name>timber</Name><ID>ProductTimber</ID></Standard></Values></Asset>
<Asset><Template>Product</Template><Values><Standard><GUID>1010192</GUID><Name>empty id</Name><ID></ID></Standard></Values></Asset>
<Asset><Template>UplayProduct</Template><Values><Standard><GUID>130000</GUID><Name>DLC</Name><ID>DLC_Christmas</ID></Standard></Values></Asset>
<Asset><Template>Product_Ammunition</Template><Values><Standard><GUID>846</GUID><Name>Bombs</Name><ID>ProductAmmoBombs</ID></Standard></Values></Asset>
"#;
    let assets = dir.path().join("assets.xml");
    fs::write(
        &assets,
        PRODUCT_PICKER_ASSETS.replace("</Assets>", &format!("{extra}</Assets>")),
    )
    .expect("write assets");
    let texts = dir.path().join("texts_english.xml");
    fs::write(&texts, PRODUCT_PICKER_TEXTS).expect("write texts");
    let mut app = ProductApp::new(LaunchOptions {
        editor: EditorKind::Product,
        assets: Some(assets),
        texts: Some(texts),
        guid: Some("1010253".to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    })
    .expect("ProductApp::new");
    assert_eq!(app.run_loop(), None);

    let shown = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let captured = shown.clone();
    then(move |form| {
        *captured.borrow_mut() = (0..form.listview_count("$QPICKLIST2"))
            .map(|row| form.listview_cell("$QPICKLIST2", row, 1))
            .collect();
        Some(crate::ui::native::UiEvent::Key {
            window: form.hwnd as isize,
            vk: ESCAPE,
            ctrl: false,
        })
    });
    app.test_click("$BTOBJID");
    let shown = shown.borrow();
    assert!(shown.iter().any(|id| id == "ProductSAGas"), "{shown:?}");
    assert!(
        shown.iter().any(|id| id == "ProductDeliveredMail"),
        "{shown:?}"
    );
    assert!(shown.iter().any(|id| id == "-"), "{shown:?}");
    assert!(shown.iter().any(|id| id == "ProductTimber"), "{shown:?}");
    assert!(shown.iter().any(|id| id == "ProductAmmoBombs"), "{shown:?}");
    assert!(!shown.iter().any(|id| id.is_empty()), "{shown:?}");
    assert!(!shown.iter().any(|id| id == "DLC_Christmas"), "{shown:?}");
    let row = shown
        .iter()
        .position(|id| id == "ProductSAGas")
        .expect("SA Gas row");
    drop(shown);

    then_choose("$QPICKLIST2", row);
    app.test_click("$BTOBJID");
    assert_eq!(app.form.text("$BTOBJID"), "ProductSAGas");
    assert_eq!(app.model.as_ref().expect("model").object_id, "ProductSAGas");
}

#[test]
fn ammunition_goods_open_save_unchanged_and_keep_their_sections() {
    let dir = tempfile::tempdir().expect("tempdir");
    let assets = dir.path().join("assets.xml");
    let fixture = PRODUCT_PICKER_ASSETS.replace("</Assets>", &format!("{AMMUNITION_846}</Assets>"));
    fs::write(&assets, fixture).expect("write assets");
    let texts = dir.path().join("texts_english.xml");
    let text_fixture = PRODUCT_PICKER_TEXTS.replace(
        "</Texts>",
        "  <Text><GUID>846</GUID><Text>Bombs</Text></Text>\n  <Text><GUID>851</GUID><Text>Drop Goods</Text></Text>\n  <Text><GUID>852</GUID><Text>Bomb description</Text></Text>\n</Texts>",
    );
    fs::write(&texts, text_fixture).expect("write texts");
    assert_eq!(
        crate::windows::quickload::editor_of_template("Product_Ammunition"),
        Some(1)
    );
    let mut app = ProductApp::new(LaunchOptions {
        editor: EditorKind::Product,
        assets: Some(assets),
        texts: Some(texts),
        guid: Some("1010253".to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    })
    .expect("ProductApp::new");
    app.run_loop();
    assert_eq!(app.form.text("$IGUID"), "1010253");
    assert!(app.test_load("846"), "846 opens in the Product editor");
    assert_eq!(app.form.text("$IGUID"), "846");
    assert_eq!(app.form.text("$BTTEMPLATE"), "Product_Ammunition");
    let model = app.model.as_ref().expect("model");
    assert_eq!(model.template, "Product_Ammunition");
    assert_eq!(model.name, "Bombs");
    assert_eq!(model.price, "8900");
    assert_eq!(model.category_guid, "851");
    assert!(
        model
            .category_options
            .iter()
            .any(|option| option.guid == "851"),
        "{:?}",
        model.category_options
    );
    assert_eq!(model.civ_level, "2");
    assert_eq!(model.storage_level, "Building");
    assert_eq!(model.regions, [true, true, false, false]);
    assert_eq!(model.production_regions, [false, true, false, false]);
    assert_eq!(model.morale, "0");
    assert_eq!(model.expedition[0].attribute, "Melee");
    assert_eq!(model.expedition[0].amount, "25");
    app.export_root_override = Some(dir.path().join("app"));
    let export_path = dir.path().join("ammunition_846.xml");
    let xml = app.test_export_to(&export_path).expect("unchanged export");
    assert!(
        xml.contains("<ModOp GUID='846' Type=\"Replace\" Path=\"/\">"),
        "{xml}"
    );
    assert!(
        xml.contains("<Template>Product_Ammunition</Template>"),
        "{xml}"
    );
    assert!(!xml.contains("<Template>Product</Template>"), "{xml}");
    let expected_doc = modtool_core::asset_xml::Document::parse(AMMUNITION_846).expect("asset");
    let exported_doc = modtool_core::asset_xml::Document::parse(&xml).expect("export xml");
    let expected_root = expected_doc.root_element().expect("asset root");
    let modops = exported_doc.root_element().expect("ModOps");
    let modop = exported_doc.child(modops, "ModOp").expect("ModOp");
    let exported_root = exported_doc.child(modop, "Asset").expect("Asset");
    assert_eq!(
        expected_doc
            .child_text(expected_root, "Template")
            .as_deref(),
        exported_doc
            .child_text(exported_root, "Template")
            .as_deref()
    );
    let expected_values = expected_doc
        .find_path(expected_root, &["Values"])
        .expect("expected Values");
    let exported_values = exported_doc
        .find_path(exported_root, &["Values"])
        .expect("exported Values");
    let mut expected_leaves = std::collections::BTreeMap::new();
    value_leaves(&expected_doc, expected_values, "", &mut expected_leaves);
    let mut exported_leaves = std::collections::BTreeMap::new();
    value_leaves(&exported_doc, exported_values, "", &mut exported_leaves);
    assert_eq!(expected_leaves, exported_leaves);
}

/// Wave 7a Product picker arms: `$BTOBJID` over `product_ids.cache`
/// (71689–71693) and `$BTFINDPRODUCER` / `$BTFINDCONSUMER`
/// (71667–71670 → `SHOWPRODUCER` / `SHOWCOSUMENTS`, 43794–43807).
#[test]
fn product_picker_arms_update_object_id_and_load_related_assets() {
    let dir = tempfile::tempdir().expect("tempdir");
    let assets = dir.path().join("assets.xml");
    fs::write(&assets, PRODUCT_PICKER_ASSETS).expect("write assets");
    let texts = dir.path().join("texts_english.xml");
    fs::write(&texts, PRODUCT_PICKER_TEXTS).expect("write texts");
    let opts = LaunchOptions {
        editor: EditorKind::Product,
        assets: Some(assets),
        texts: Some(texts),
        guid: Some("1010253".to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    };
    let mut app = ProductApp::new(opts).expect("ProductApp::new");
    assert_eq!(app.run_loop(), None);
    assert_eq!(app.form.text("$IGUID"), "1010253");
    assert_eq!(app.model.as_ref().expect("model").guid, "1010253");

    app.picker_seam.picked = Some("KontorSlot".to_owned());
    app.test_click("$BTOBJID");
    assert_eq!(app.form.text("$BTOBJID"), "KontorSlot");
    assert_eq!(app.model.as_ref().expect("model").object_id, "KontorSlot");

    // The lists are saved in the order the window shows them, by name.
    let row = |list: &str, id: &str| WarehouseRow {
        list: list.to_owned(),
        id: id.to_owned(),
        pos: String::new(),
    };
    app.show_warehouse_rows(&[row("Raw materials", "1"), row("Arctic", "2")]);
    let rows = &app.model.as_ref().expect("model").warehouse_rows;
    assert_eq!([rows[0].id.as_str(), rows[1].id.as_str()], ["2", "1"]);

    // Producer query: 1010254 outputs 1010253 → picker → LOADOBJECT.
    app.picker_seam.picked = Some("1010254".to_owned());
    app.test_click("$BTFINDPRODUCER");
    assert_eq!(app.form.text("$IGUID"), "1010254");
    assert_eq!(app.form.text("$INAME"), "Clothes");
    assert_eq!(app.model.as_ref().expect("model").guid, "1010254");

    // Consumer query from 1010253: 1010254 consumes 1010253.
    app.load_search_result_guid("1010253");
    assert_eq!(app.model.as_ref().expect("model").guid, "1010253");
    app.picker_seam.picked = Some("1010254".to_owned());
    app.test_click("$BTFINDCONSUMER");
    assert_eq!(app.form.text("$IGUID"), "1010254");
    assert_eq!(app.model.as_ref().expect("model").guid, "1010254");

    // Wave 7b: `IMPORTOBJECT()` (49386–49394) via F9 / Ctrl+O / `$DEFIMPORT`.
    app.picker_seam.picked = Some("Cotton->1010253".to_owned());
    app.test_key(0x78, false); // F9
    assert_eq!(app.form.text("$IGUID"), "1010253");
    assert_eq!(app.model.as_ref().expect("model").guid, "1010253");
    app.picker_seam.picked = Some(String::new());
    app.test_key(0x4F, true); // Ctrl+O cancel keeps the binding
    assert_eq!(app.model.as_ref().expect("model").guid, "1010253");
    app.picker_seam.picked = Some("Clothes->1010254".to_owned());
    app.test_click("$DEFIMPORT");
    assert_eq!(app.model.as_ref().expect("model").guid, "1010254");
    // Persistent $G_HISTORY receives every locally loaded GUID.
    assert!(
        crate::windows::history::entries().contains(&"1010253".to_owned()),
        "initial bind recorded"
    );
    assert!(
        crate::windows::history::entries().contains(&"1010254".to_owned()),
        "import/load recorded"
    );
    // `$BTFINDERCUR` shows and hides the shared window; it stays open
    // while objects are loaded and lists them (58590, 52068).
    app.test_click("$BTFINDERCUR");
    assert_eq!(crate::windows::history::visible_rows(), Some(2));
    app.picker_seam.picked = Some("Cotton->1010253".to_owned());
    app.test_key(0x78, false);
    app.picker_seam.picked = Some(String::new());
    assert_eq!(
        crate::windows::history::visible_rows(),
        Some(2),
        "listed once"
    );
    app.clear_history();
    assert_eq!(crate::windows::history::entries(), ["1010253"]);
    assert_eq!(crate::windows::history::visible_rows(), Some(1));
    app.test_click("$BTFINDERCUR");
    assert_eq!(crate::windows::history::visible_rows(), None);
    app.picker_seam.picked = Some("Clothes->1010254".to_owned());
    app.test_click("$DEFIMPORT");
    app.picker_seam.picked = Some(String::new());
    crate::windows::history::close();

    // Cross-editor handoff: a FarmBuilding GUID queues the GUID and asks
    // the outer loop for the Farm editor instead of loading locally.
    let _guard = lock_pending_load_guid_for_test();
    let _ = take_pending_load_guid();
    app.load_search_result_guid("1010262");
    assert_eq!(app.next_editor, Some(EditorKind::Farm));
    assert_eq!(take_pending_load_guid().as_deref(), Some("1010262"));
    assert_eq!(
        app.model.as_ref().expect("model").guid,
        "1010254",
        "local Product load is skipped on cross-editor handoff"
    );
}

/// The pick buttons of the Product editor and a right click on them.
#[test]
fn product_buttons_change_what_is_exported() {
    let dir = tempfile::tempdir().expect("tempdir");
    let assets = dir.path().join("assets.xml");
    fs::write(&assets, PRODUCT_PICKER_ASSETS).unwrap();
    let texts = dir.path().join("texts_english.xml");
    fs::write(&texts, PRODUCT_PICKER_TEXTS).unwrap();
    let mut app = ProductApp::new(LaunchOptions {
        editor: EditorKind::Product,
        assets: Some(assets),
        texts: Some(texts),
        guid: Some("1010253".to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    })
    .expect("ProductApp::new");
    app.run_loop();
    let model = |app: &ProductApp| app.model.clone().expect("model");
    assert_eq!(app.form.text("$PRODPOPLABELS[0]"), "Select a population");

    // SETEXPEDITION (49320): traits start with 1, everything else with 15.
    app.picker_seam.picked = Some("12262".to_owned());
    app.test_click("$BTEXP1");
    app.picker_seam.picked = Some("3924".to_owned());
    app.test_click("$BTEXP2");
    let slots = model(&app).expedition;
    assert_eq!(slots[0].attribute, "PerkArcheologist");
    assert_eq!(slots[0].amount, "1");
    assert_eq!(slots[1].attribute, "Medicine");
    assert_eq!(slots[1].amount, "15");
    assert_eq!(app.form.text("$IEXP2"), "15");

    // Warehouse lists: add one, then remove it.
    let before = model(&app).warehouse_rows.len();
    app.picker_seam.picked = Some("502037".to_owned());
    app.test_click("$BTADDPRODUCTLIST");
    let rows = model(&app).warehouse_rows;
    assert_eq!(rows.len(), before + 1);
    let added = rows.iter().position(|row| row.id == "502037").unwrap();
    assert_eq!(rows[added].list, app.texts.text_for_id("502037"));
    app.form.listview_select("$LPRODUCTLISTS", added);
    app.test_click("$BTREMOVEPRODUCTLIST");
    assert_eq!(model(&app).warehouse_rows.len(), before);

    // Triggers: linked rows get the same object and amount.
    app.form.set_checked("$CTRIGGERTRUE", false);
    app.form.set_checked("$CTRIGGERPOPULATION", true);
    app.test_click("$CTRIGGERPOPULATION");
    assert_eq!(
        model(&app).trigger.mode,
        crate::editors::product::TriggerMode::Population
    );
    if !model(&app).trigger.bind {
        app.test_click("$BTTRIGGERBIND");
    }
    app.picker_seam.picked = Some("15000001".to_owned());
    app.test_click("$BTTRIGGERUNHIDEPOPULATION");
    app.form.set_text("$ITRIGGERUNHIDEPOPULATION", "250");
    let id = app
        .form
        .control_id_for_var("$ITRIGGERUNHIDEPOPULATION")
        .unwrap();
    app.handle_command(id, 0x0300);
    let trigger = model(&app).trigger;
    assert_eq!(trigger.unhide_population.guid, "15000001");
    assert_eq!(trigger.unlock_population.guid, "15000001");
    assert_eq!(trigger.unlock_population.amount, "250");
    assert_eq!(app.form.text("$ITRIGGERUNLOCKPOPULATION"), "250");
    app.test_click("$BTTRIGGERBIND");
    assert!(!model(&app).trigger.bind);

    // A right click empties a button and its amount (52593); a bonus
    // without an amount is not saved.
    let button = app.form.hwnd_by_var("$BTEXP2").unwrap();
    app.right_click(button as isize);
    assert_eq!(app.form.text("$BTEXP2"), "");
    assert_eq!(model(&app).expedition[1].amount, "");

    // `$BTGETFRESHGUID` (71746): new name, new GUID.
    app.picker_seam.picked = Some("My cotton".to_owned());
    app.test_click("$BTGETFRESHGUID");
    assert_eq!(model(&app).name, "My cotton");
    assert!(model(&app).guid.parse::<u32>().unwrap() >= 1_400_000_000);
    assert_eq!(app.form.text("$IGUID"), model(&app).guid);
}

/// `(type, list GUID, path, product)` of every ModOp on a product list.
fn product_list_operations(xml: &str) -> Vec<[String; 4]> {
    let document = modtool_core::asset_xml::Document::parse(xml).expect("valid XML");
    let root = document.root_element().expect("ModOps");
    document
        .children_named(root, "ModOp")
        .filter_map(|node| {
            let attribute = |name: &str| {
                document
                    .attrs(node)
                    .iter()
                    .find(|attr| attr.name() == name)
                    .map(|attr| attr.value().to_string())
                    .unwrap_or_default()
            };
            let path = attribute("Path");
            (path.starts_with("/Values/ProductList/")
                || path.starts_with("/Values/ProductStorageList/"))
            .then(|| {
                [
                    attribute("Type").to_lowercase(),
                    attribute("GUID"),
                    path,
                    document
                        .path_text(node, &["Item", "Product"])
                        .map(|text| text.trim().to_owned())
                        .unwrap_or_default(),
                ]
            })
        })
        .collect()
}

/// The clone exported by the original ModTool 5.5 (`Beweis Getreide`)
/// compared with the same clone exported by the port.
#[test]
fn product_clone_export_matches_the_original_tool() {
    let original = include_str!("../../../tests/fixtures/original_product_clone.xml");
    let dir = tempfile::tempdir().expect("tempdir");
    let assets = dir.path().join("assets.xml");
    fs::write(&assets, PRODUCT_PICKER_ASSETS).unwrap();
    let texts = dir.path().join("texts_english.xml");
    fs::write(&texts, PRODUCT_PICKER_TEXTS).unwrap();
    let mut app = ProductApp::new(LaunchOptions {
        editor: EditorKind::Product,
        assets: Some(assets),
        texts: Some(texts),
        guid: Some("1010253".to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    })
    .expect("ProductApp::new");
    app.run_loop();
    app.export_root_override = Some((&dir.path().join("app")).into());
    let icon = dir.path().join("my_custom.png");
    fs::write(&icon, b"PNGDATA").unwrap();
    app.current_icon = Some(icon.to_string_lossy().into_owned());
    {
        let model = app.model.as_mut().unwrap();
        model.guid = "1400000000".to_owned();
        model.name = "Beweis Getreide".to_owned();
        model.description = "My new description".to_owned();
        model.warehouse_rows = ["502037", "501959", "502004", "502023", "502233", "502018"]
            .map(|id| crate::editors::product::WarehouseRow {
                list: id.to_owned(),
                id: id.to_owned(),
                pos: String::new(),
            })
            .to_vec();
    }
    let request = app.build_create_mod_request().expect("request");
    let built = modtool_features::export::build_mod(&request.export).expect("build");
    let read = |path: &str| fs::read_to_string(built.mod_dir.join(path)).expect(path);
    let exported = read("data/config/export/main/asset/assets.xml");

    let expected = product_list_operations(original);
    assert_eq!(expected.len(), 21);
    // The port writes one operation for neighbours that differ only in the GUID
    // (`export/joined.rs`); taken apart again they are the operations of the original.
    let apart: Vec<[String; 4]> = product_list_operations(&exported)
        .into_iter()
        .flat_map(|operation| {
            let guids: Vec<String> = operation[1].split(',').map(str::to_owned).collect();
            guids.into_iter().map(move |guid| {
                let mut one = operation.clone();
                one[1] = guid;
                one
            })
        })
        .collect();
    assert_eq!(apart, expected);
    assert!(exported.contains("GUID=\"502037,501959\""), "{exported}");
    let icon_line = "<IconFilename>data/modgraphics/icons/icon_beweis_getreide.png</IconFilename>";
    assert!(original.contains(icon_line));
    assert!(exported.contains(icon_line), "{exported}");
    assert!(
        built
            .mod_dir
            .join("data/modgraphics/icons/icon_beweis_getreide.png")
            .is_file()
    );
    assert_eq!(exported.matches("<ModTool>").count(), 1);

    // The changed description has its own GUID and text.
    let description = app.model.as_ref().unwrap().description_guid.clone();
    assert!(description.parse::<u32>().unwrap() > 1_400_000_000);
    assert!(exported.contains(&format!("<InfoDescription>{description}</InfoDescription>")));
    let texts = read("data/config/gui/texts_english.xml");
    assert!(
        texts.contains(&format!("<GUID>{description}</GUID>")),
        "{texts}"
    );
    assert!(texts.contains("My new description"), "{texts}");

    // Exporting again keeps the GUID.
    app.build_create_mod_request().expect("second request");
    assert_eq!(app.model.as_ref().unwrap().description_guid, description);
}

#[test]
fn product_export_checks_final_aw_folder_overwrite_and_removes_old_guid_wrappers() {
    // Sandbox under target/tmp (never the shipped tree, never %TEMP%).
    let scratch =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/wave7b-product-export");
    let _ = fs::remove_dir_all(&scratch);
    let fixture = scratch.join("fixture");
    fs::create_dir_all(&fixture).expect("create fixture dir");
    let assets = fixture.join("assets.xml");
    fs::write(&assets, PRODUCT_PICKER_ASSETS).expect("write assets");
    let texts = fixture.join("texts_english.xml");
    fs::write(&texts, PRODUCT_PICKER_TEXTS).expect("write texts");
    let export_root = scratch.join("app");
    let opts = LaunchOptions {
        editor: EditorKind::Product,
        assets: Some(assets),
        texts: Some(texts),
        guid: Some("1010253".to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    };
    let mut app = ProductApp::new(opts).expect("ProductApp::new");
    assert_eq!(app.run_loop(), None);
    assert_eq!(app.form.text("$IGUID"), "1010253");
    app.export_root_override = Some((&export_root).into());

    // 1. The F14 request built from the current Product model derives the
    // final folder name with the Moderate region suffix (`_aw`, CREATEMOD
    // 53169–53174), not the unsuffixed object name checked at 56187.
    let icon = scratch.join("icon_cotton.png");
    fs::write(&icon, b"\x89PNG\r\n\x1a\n").expect("write icon");
    app.current_icon = Some(icon.to_string_lossy().into_owned());
    let mut request = app.build_create_mod_request().expect("build F14 request");
    assert_eq!(request.export.icon_source.as_deref(), Some(icon.as_path()));
    assert!(app.last_create_request.as_ref().is_some());
    assert_eq!(
        request.export.editor,
        modtool_mods::compiler::LegacyEditor::Product
    );
    assert_eq!(request.export.object_name, "Cotton");
    assert_eq!(request.export.object_guid, "1010253");
    assert_eq!(request.export.region, "Moderate");
    assert_eq!(request.export.modtool.regions.as_deref(), Some("Moderate"));
    match &request.export.save {
        modtool_features::export::SaveXml::Inline(xml) => {
            assert!(xml.contains("<ModTool>"), "{xml}");
            assert!(xml.contains("<GUID>1010253</GUID>"), "{xml}");
        }
        other => panic!("expected inline save XML, got {other:?}"),
    }
    let plan = modtool_features::export::plan_export(&request.export).expect("preflight");
    assert!(plan.folder_name.ends_with("_aw"), "{}", plan.folder_name);
    assert_eq!(plan.folder_name, "_cotton_aw");
    assert_eq!(
        plan.mod_dir,
        export_root.join("new_mods").join(&plan.folder_name)
    );
    // Keep the dialog offline: no game install target in this test.
    request.install.auto_install = false;
    request.install.mods_dir = None;
    let resources = app.resources.clone();
    let save = |request: &crate::windows::createmod_ui::CreateModRequest, answer| {
        crate::test_drive::then_click("$BTSAVE_SAVE");
        if let Some(answer) = answer {
            crate::test_drive::then_click(answer);
        }
        crate::windows::createmod_ui::open_create_mod(
            std::ptr::null_mut(),
            Lang::English,
            &resources,
            request,
        )
    };
    let first = save(&request, None).expect("first F14 save result");
    let first_folder = first.mod_dir.clone();
    assert_eq!(first.folder_name, plan.folder_name);
    assert_eq!(first_folder, plan.mod_dir);
    let assets_path = first_folder.join("data/config/export/main/asset/assets.xml");
    assert!(assets_path.is_file(), "{}", assets_path.display());
    let exported_xml = fs::read_to_string(&assets_path).expect("read exported assets");
    assert!(exported_xml.contains("<ModTool>"), "{exported_xml}");
    assert!(
        exported_xml.contains("<GUID>1010253</GUID>"),
        "{exported_xml}"
    );
    // Only the changed values are new, laid out like BEAUTIFYXML does; no demand was changed.
    let author = &request.export.layout.author;
    let expected = format!(
        r#"<ModOps>
  <ModOp GUID="1010253" Type="Replace" Path="/">
    <Asset>
      <Values>
        <Standard>
          <GUID>1010253</GUID>
          <Name>Cotton</Name>
          <IconFilename>data/modgraphics/icons/icon_cotton.png</IconFilename>
          <InfoDescription>11787</InfoDescription>
        </Standard>
        <Product>
          <ProductCategory>11702</ProductCategory>
          <BasePrice>5</BasePrice>
          <CivLevel>2</CivLevel>
          <AssociatedRegion>Moderate</AssociatedRegion>
        </Product>
      </Values>
      <Template>Product</Template>
      <ModTool>
        <ModToolVersion>24.10.2022</ModToolVersion>
        <ModToolTrigger>3;;;;;;;;</ModToolTrigger>
        <ModToolRegions>Moderate</ModToolRegions>
        <ModToolAuthor>{author}</ModToolAuthor>
      </ModTool>
    </Asset>
  </ModOp>
</ModOps>"#
    )
    .replace('\n', "\r\n");
    assert_eq!(exported_xml, expected);
    let tag = fs::read_to_string(first_folder.join("modtool.tag")).expect("read modtool.tag");
    assert_eq!(tag, "[ModTool]\r\nProduct\r\n");
    assert!(
        first_folder
            .join("data/config/gui/texts_english.xml")
            .is_file()
    );
    assert!(
        first
            .files
            .iter()
            .any(|file| file == "data/modgraphics/icons/icon_cotton.png"),
        "{:?}",
        first.files
    );
    let texts = |file: &&String| file.starts_with("data/config/gui/texts_");
    assert_eq!(first.files.iter().filter(texts).count(), 13);

    // Mark the old folder + add MODDELETE-style wrappers for its GUID and
    // an unrelated decoy wrapper.
    let marker = first_folder.join("old_marker.txt");
    fs::write(&marker, b"old").expect("write marker");
    let wrappers = export_root.join("EditorFiles");
    fs::create_dir_all(wrappers.join("_tAll")).expect("create wrappers _tAll");
    fs::create_dir_all(wrappers.join("Population")).expect("create wrappers Population");
    let old_wrapper = wrappers.join("_tAll/1010253 [Cotton_MOD].xml");
    let nested_wrapper = wrappers.join("Population/1010253 [Pop_MOD].xml");
    let other_wrapper = wrappers.join("_tAll/1010254 [Clothes_MOD].xml");
    fs::write(&old_wrapper, b"<ModOps/>").expect("write old wrapper");
    fs::write(&nested_wrapper, b"<ModOps/>").expect("write nested wrapper");
    fs::write(&other_wrapper, b"<ModOps/>").expect("write other wrapper");

    // 2. Second export: declining leaves `<base>_aw` and its wrappers as-is.
    assert!(save(&request, Some("$_NO")).is_none());
    assert!(marker.is_file());
    assert!(old_wrapper.is_file());
    assert!(nested_wrapper.is_file());
    assert!(other_wrapper.is_file());

    // 3. Confirming asks about the suffixed folder, removes the old
    // Standard/GUID wrappers via MODDELETE and replaces the folder.
    app.model.as_mut().expect("model").price = "99".to_owned();
    let mut request = app.build_create_mod_request().expect("second F14 request");
    request.install.auto_install = false;
    request.install.mods_dir = None;
    let replaced = save(&request, Some("$_YES")).expect("replace result");
    assert_eq!(replaced.mod_dir, first_folder);
    assert_eq!(replaced.folder_name, "_cotton_aw");
    assert!(!marker.exists(), "old folder contents were replaced");
    assert!(
        !old_wrapper.exists(),
        "MODDELETE removed the old GUID wrapper"
    );
    assert!(!nested_wrapper.exists(), "MODDELETE is recursive");
    assert!(other_wrapper.is_file(), "unrelated wrapper kept");
    let replaced_xml = fs::read_to_string(&assets_path).expect("read replaced assets");
    assert!(
        replaced_xml.contains("<BasePrice>99</BasePrice>"),
        "{replaced_xml}"
    );

    let _ = fs::remove_dir_all(&scratch);
}

#[test]
fn product_quick_save_on_close_and_startup_def_load_restore_form() {
    let dir = tempfile::tempdir().expect("tempdir");
    let assets = dir.path().join("assets.xml");
    fs::write(&assets, PRODUCT_PICKER_ASSETS).expect("write assets");
    let texts = dir.path().join("texts_english.xml");
    fs::write(&texts, PRODUCT_PICKER_TEXTS).expect("write texts");
    let quick_root = dir.path().join("quicksave");
    let make_opts = |guid: &str| LaunchOptions {
        editor: EditorKind::Product,
        assets: Some(assets.clone()),
        texts: Some(texts.clone()),
        guid: Some(guid.to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    };
    let mut app = ProductApp::new(make_opts("1010253")).expect("ProductApp::new");
    assert_eq!(app.run_loop(), None);
    app.quick_root_override = Some((&quick_root).into());
    app.form.set_text("$INAME", "Quick Saved Product");
    app.test_click("$DEFCANCEL");
    let quick_file = quick_root.join("Temp").join("products.quick");
    assert!(
        quick_file.is_file(),
        "DEFSAVE on $DEFCANCEL writes products.quick"
    );

    let mut app2 = ProductApp::new(make_opts("1010253")).expect("second ProductApp::new");
    app2.quick_root_override = Some((&quick_root).into());
    assert_eq!(app2.run_loop(), None);
    assert_eq!(app2.form.text("$INAME"), "Quick Saved Product");
    assert_eq!(
        app2.model.as_ref().expect("model").name,
        "Quick Saved Product",
        "the restored values are exported"
    );
    assert!(
        !quick_file.exists(),
        "startup DEFLOAD consumes the quick file"
    );

    // LOADOBJECT (72113) deletes the quick file before it opens an object.
    app.save_quick_state();
    assert!(quick_file.is_file());
    app2.form.set_text("$PRODPOPVALUES[1]", "2000");
    app2.load_search_result_guid("1010254");
    assert_eq!(app2.form.text("$INAME"), "Clothes");
    assert_eq!(app2.form.text("$PRODPOPVALUES[1]"), "");
    assert_eq!(app2.model.as_ref().expect("model").guid, "1010254");
    assert!(!quick_file.exists());
}
