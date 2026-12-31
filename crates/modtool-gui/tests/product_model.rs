//! Product model tests against the new Rust engine (tolerant DOM + catalog +
//! game text cache), covering `LOADPRODUCTXML_INTERNAL` / `SAVEPRODUCT` field
//! mapping and the trigger cache reader.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_gui::data::guid_allocator::free_guid;
use modtool_gui::data::loader::load_assets_file;
use modtool_gui::data::texts::GameTexts;
use modtool_gui::editors::product::{ProductModel, expedition_label};
use modtool_gui::editors::trigger_state::{TriggerMode, load_trigger_state};
use modtool_gui::ui::form::Lang;

const ASSETS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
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
          <StorageLevel>Building</StorageLevel>
          <ProductCategory>11702</ProductCategory>
          <BasePrice>5</BasePrice>
          <CivLevel>2</CivLevel>
          <AssociatedRegion>Colony01;Africa</AssociatedRegion>
          <ProductionRegions>
            <Item><RegionType>Colony01</RegionType></Item>
          </ProductionRegions>
          <PathLayer>Railway;Street</PathLayer>
          <IsAbstract>1</IsAbstract>
          <IsStrategicResource>1</IsStrategicResource>
        </Product>
        <ExpeditionAttribute>
          <BaseMorale>3</BaseMorale>
          <ExpeditionAttributes>
            <Item><Attribute>Medicine</Attribute><Amount>10</Amount></Item>
            <Item><Attribute>PerkDiver</Attribute><Amount>1</Amount></Item>
          </ExpeditionAttributes>
        </ExpeditionAttribute>
      </Values>
    </Asset>
    <Asset>
      <Template>Text</Template>
      <Values>
        <Standard><GUID>11787</GUID></Standard>
        <Text><LocaText><English><Text>inline description</Text></English></LocaText></Text>
      </Values>
    </Asset>
    <Asset>
      <Template>ProductList</Template>
      <Values>
        <Standard><GUID>501954</GUID><Name>AllGoods</Name></Standard>
        <ProductList><List><Item><Product>1010253</Product></Item></List></ProductList>
      </Values>
    </Asset>
    <Asset>
      <Template>ProductList</Template>
      <Values>
        <Standard><GUID>501955</GUID><Name>EmptyList</Name></Standard>
        <ProductList><List><Item><Product>999</Product></Item></List></ProductList>
      </Values>
    </Asset>
    <Asset>
      <Template>Product</Template>
      <Values>
        <Standard><GUID>1400000000</GUID><Name>existing_mod</Name></Standard>
        <Product><AssociatedRegion></AssociatedRegion></Product>
      </Values>
    </Asset>
  </Assets>
</AssetList>
"#;

const TEXTS: &str = r#"<TextExport><Texts>
  <Text><GUID>1010253</GUID><Text>Cotton</Text></Text>
  <Text><GUID>11787</GUID><Text>Notoriously hard work to pick.</Text></Text>
  <Text><GUID>11702</GUID><Text>Resource</Text></Text>
  <Text><GUID>11703</GUID><Text>Luxury</Text></Text>
  <Text><GUID>3924</GUID><Text>Medicine</Text></Text>
  <Text><GUID>12260</GUID><Text>Jack of All Traits</Text></Text>
  <Text><GUID>15000002</GUID><Text>Farmer</Text></Text>
  <Text><GUID>501954</GUID><Text>All Goods</Text></Text>
</Texts></TextExport>
"#;

struct Fixture {
    _dir: tempfile::TempDir,
    assets_path: std::path::PathBuf,
    editor_files: std::path::PathBuf,
}

fn fixture(trigger_cache: bool) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let assets_path = dir.path().join("assets.xml");
    fs::write(&assets_path, ASSETS).unwrap();
    fs::write(dir.path().join("texts_english.xml"), TEXTS).unwrap();
    let editor_files = dir.path().join("EditorFiles");
    fs::create_dir_all(editor_files.join("_tTriggers")).unwrap();
    fs::create_dir_all(editor_files.join("_lProductLists")).unwrap();
    fs::write(
        editor_files.join("_lProductLists/xml.list"),
        "501954 [All].xml\n501955 [EmptyList].xml\n",
    )
    .unwrap();
    if trigger_cache {
        // 12-line FINDTRIGGERS cache: unlock population = 750 at 15000002.
        fs::write(
            editor_files.join("_tTriggers/1010253.xml"),
            "1\n5\n750\n15000002\n1\n4\n750\n15000002\n\n\n\n",
        )
        .unwrap();
    }
    Fixture {
        _dir: dir,
        assets_path,
        editor_files,
    }
}

fn load(fixture: &Fixture) -> (modtool_gui::data::loader::LoadedCatalog, GameTexts) {
    let loaded = load_assets_file(&fixture.assets_path, &mut |_| {}).expect("fixture loads");
    let texts = GameTexts::load(&fixture._dir.path().join("texts_english.xml")).unwrap();
    (loaded, texts)
}

#[test]
fn load_product_maps_autoit_fields_and_game_texts() {
    let fixture = fixture(true);
    let (loaded, texts) = load(&fixture);
    assert_eq!(texts.len(), 8);
    assert_eq!(texts.text_for_id("1010253"), "Cotton");
    assert_eq!(texts.text_for_id("missing"), "missing");
    let index = loaded
        .catalog
        .assets
        .iter()
        .position(|asset| asset.guid == "1010253")
        .unwrap();
    let model = ProductModel::load(
        &loaded,
        index,
        Some(&fixture.editor_files),
        &texts,
        Lang::English,
    )
    .expect("product loads");
    assert_eq!(model.guid, "1010253");
    // GUICtrlSetData($INAME, TEXTFORID($PRDGUID)): the localized object name,
    // not the raw <Name>cotton</Name>.
    assert_eq!(model.name, "Cotton");
    assert_eq!(model.description_guid, "11787");
    assert_eq!(model.description, "Notoriously hard work to pick.");
    assert_eq!(model.template, "Product");
    assert_eq!(
        model.icon_filename,
        "data/ui/2kimages/main/3dicons/icon_cotton.png"
    );
    assert_eq!(model.price, "5");
    assert_eq!(model.category_guid, "11702");
    assert_eq!(model.civ_level, "2");
    assert_eq!(model.storage_level, "Building");
    assert_eq!(model.regions, [false, true, false, true]);
    assert_eq!(model.production_regions, [false, true, false, false]);
    assert!(model.rail && model.street && model.strategic && model.abstract_good);
    assert_eq!(model.morale, "3");
    assert_eq!(model.expedition[0].attribute, "Medicine");
    assert_eq!(model.expedition[0].label, "Medicine");
    assert_eq!(model.expedition[0].amount, "10");
    assert_eq!(model.expedition[1].attribute, "PerkDiver");
    assert_eq!(model.expedition[1].label, "3931"); // without a text here
    assert_eq!(model.expedition[1].amount, "1");
    assert!(model.expedition[2].attribute.is_empty());
    // Warehouse usage list: ProductList 501954 contains 1010253, 501955 does not.
    assert_eq!(model.warehouse_rows.len(), 1);
    assert_eq!(model.warehouse_rows[0].id, "501954");
    assert_eq!(model.warehouse_rows[0].list, "All Goods");
    // Trigger cache (FINDTRIGGERS 63313+): population unlock at 750 farmers.
    assert_eq!(model.trigger.mode, TriggerMode::Population);
    assert_eq!(model.trigger.unlock_population.guid, "15000002");
    assert_eq!(model.trigger.unlock_population.amount, "750");
    assert_eq!(model.trigger.unlock_population.label, "Farmer");
    assert_eq!(model.trigger.unhide_population.guid, "15000002");
    assert!(!model.trigger.bind);

    // Expedition attribute GUID lookup for QuickLoad (SETEXPEDITION 49320+).
    assert_eq!(
        modtool_gui::editors::product::expedition_attribute_for_guid("12263").as_deref(),
        Some("PerkAirship")
    );
    assert_eq!(expedition_label("Medicine", &texts), "Medicine");
    assert_eq!(expedition_label("Unknown", &texts), "<<Unknown>>");
}

#[test]
fn empty_associated_region_selects_arctic_like_setregionstring() {
    let fixture = fixture(false);
    let (loaded, texts) = load(&fixture);
    let index = loaded
        .catalog
        .assets
        .iter()
        .position(|asset| asset.guid == "1400000000")
        .unwrap();
    let model = ProductModel::load(&loaded, index, None, &texts, Lang::English).unwrap();
    // LOADPRODUCTXML_INTERNAL 50499-50508: empty AssociatedRegion => Arctic.
    assert_eq!(model.regions, [false, false, true, false]);
    // No trigger cache => Always active (FINDTRIGGERS else branch).
    assert_eq!(model.trigger.mode, TriggerMode::Always);
    // GUICtrlSetDefBkColor/HANDLETRIGGERRADIO defaults: no warehouse rows.
    assert!(model.warehouse_rows.is_empty());
}

#[test]
fn description_falls_back_to_inline_text_asset() {
    let fixture = fixture(false);
    let (loaded, _texts) = load(&fixture);
    let empty_texts = GameTexts::default();
    let index = loaded
        .catalog
        .assets
        .iter()
        .position(|asset| asset.guid == "1010253")
        .unwrap();
    let model = ProductModel::load(&loaded, index, None, &empty_texts, Lang::English).unwrap();
    // No game text for 11787 -> falls back to the Text asset's English text.
    assert_eq!(model.description, "inline description");
    // Without a text the name is the one of the asset; the original shows the GUID.
    assert_eq!(model.name, "cotton");
}

#[test]
fn an_export_holds_the_edited_fields() {
    let fixture = fixture(false);
    let (loaded, texts) = load(&fixture);
    let index = loaded
        .catalog
        .assets
        .iter()
        .position(|asset| asset.guid == "1010253")
        .unwrap();
    let mut model = ProductModel::load(&loaded, index, None, &texts, Lang::English).unwrap();
    let original_asset =
        modtool_anno::splitter::serialize_asset_xml(&loaded.document, model.node).unwrap();
    assert!(original_asset.contains("<AssociatedRegion>Colony01;Africa</AssociatedRegion>"));

    model.name = "Edited Cotton".to_owned();
    model.price = "77".to_owned();
    model.category_guid = "11703".to_owned();
    model.civ_level = "4".to_owned();
    model.storage_level = "Area".to_owned();
    model.regions = [true, false, true, false];
    model.production_regions = [true, false, false, true];
    model.rail = true;
    model.street = false;
    model.strategic = false;
    model.abstract_good = false;
    model.morale = "9".to_owned();
    model.expedition[0] = modtool_gui::editors::product::ExpeditionSlot {
        attribute: "PerkDiver".to_owned(),
        label: "PerkDiver".to_owned(),
        amount: "1".to_owned(),
    };
    model.expedition[1] = modtool_gui::editors::product::ExpeditionSlot::default();
    let export = |model: &ProductModel| {
        let (mut document, node) = model.export_copy(&loaded, None).unwrap();
        model.write_export(&mut document, None).unwrap();
        modtool_anno::splitter::serialize_asset_xml(&document, node).unwrap()
    };
    let updated = export(&model);
    assert!(updated.contains("<Name>Edited Cotton</Name>"));
    assert!(updated.contains("<BasePrice>77</BasePrice>"));
    assert!(updated.contains("<ProductCategory>11703</ProductCategory>"));
    assert!(updated.contains("<CivLevel>4</CivLevel>"));
    assert!(updated.contains("<StorageLevel>Area</StorageLevel>"));
    assert!(updated.contains("<AssociatedRegion>Moderate;Arctic</AssociatedRegion>"));
    assert!(updated.contains("<RegionType>Moderate</RegionType>"));
    assert!(updated.contains("<RegionType>Africa</RegionType>"));
    assert!(updated.contains("<PathLayer>Railway</PathLayer>"));
    assert!(!updated.contains("<IsAbstract>"));
    assert!(!updated.contains("<IsStrategicResource>"));
    assert!(updated.contains("<BaseMorale>9</BaseMorale>"));
    assert!(updated.contains("<Attribute>PerkDiver</Attribute>"));
    assert!(!updated.contains("<Attribute>Medicine</Attribute>"));
    // Untouched siblings stay intact.
    assert!(updated.contains("<Template>Product</Template>"));
    assert!(updated.contains("<GUID>1010253</GUID>"));
    assert!(
        updated
            .contains("<IconFilename>data/ui/2kimages/main/3dicons/icon_cotton.png</IconFilename>")
    );

    // Text in the number field is not written.
    for morale in ["abc", ""] {
        model.morale = morale.to_owned();
        assert!(!export(&model).contains("<BaseMorale"), "{morale:?}");
    }

    // Empty StorageLevel removes the element (SAVEPRODUCT 56105-56110).
    model.storage_level.clear();
    // An empty region selection writes an empty element; reload treats it as Arctic.
    model.regions = [false; 4];
    let updated = export(&model);
    assert!(!updated.contains("<StorageLevel>"));
    assert!(updated.contains("<AssociatedRegion"));
    assert!(!updated.contains("Moderate;Arctic"));
}

#[test]
fn clone_guid_allocation_skips_existing_mod_guids() {
    let fixture = fixture(false);
    let (loaded, _texts) = load(&fixture);
    // 1400000000 exists in the fixture, so the next free GUID is 1400000001.
    assert_eq!(free_guid(&loaded), "1400000001");
}

#[test]
fn trigger_cache_parser_handles_population_object_and_missing_files() {
    let dir = tempfile::tempdir().unwrap();
    let editor_files = dir.path().join("EditorFiles");
    fs::create_dir_all(editor_files.join("_tTriggers")).unwrap();
    // Build a small text dictionary for labels.
    fs::write(
        dir.path().join("texts.xml"),
        "<TextExport><Texts><Text><GUID>15000002</GUID><Text>Farmer</Text></Text><Text><GUID>12345</GUID><Text>Sawmill</Text></Text></Texts></TextExport>",
    )
    .unwrap();
    let texts = GameTexts::load(&dir.path().join("texts.xml")).unwrap();

    // Population trigger (as in the fixture): unhide 750 farmers, unlock 750 farmers.
    fs::write(
        editor_files.join("_tTriggers/a.xml"),
        "1\n5\n750\n15000002\n1\n4\n750\n15000002\n\n\n\n",
    )
    .unwrap();
    let population = load_trigger_state(Some(&editor_files), "a", &texts);
    assert_eq!(population.mode, TriggerMode::Population);
    assert_eq!(population.unlock_population.amount, "750");
    assert_eq!(population.unlock_population.label, "Farmer");
    assert_eq!(population.unhide_population.guid, "15000002");

    // Object trigger (type 2 = objects): unhide [amount 2, guid 12345],
    // unlock [amount 3, guid 12345].
    fs::write(
        editor_files.join("_tTriggers/b.xml"),
        "\n\n\n\n2\n4\n3\n12345\n2\n12345\n3\n12345\n",
    )
    .unwrap();
    let objects = load_trigger_state(Some(&editor_files), "b", &texts);
    assert_eq!(objects.mode, TriggerMode::Objects);
    assert_eq!(objects.unlock_object.guid, "12345");
    assert_eq!(objects.unlock_object.amount, "3");
    assert_eq!(objects.unlock_object.label, "Sawmill");
    assert_eq!(objects.unhide_object.amount, "2");

    // Unlock trigger (type 3): object input stays hidden but buttons are shown.
    fs::write(
        editor_files.join("_tTriggers/c.xml"),
        "\n\n\n\n3\n4\n1\n12345\n1\n12345\n1\n12345\n",
    )
    .unwrap();
    let unlock = load_trigger_state(Some(&editor_files), "c", &texts);
    assert_eq!(unlock.mode, TriggerMode::Unlock);
    assert_eq!(unlock.unlock_object.guid, "12345");

    // Missing cache => Always active.
    let always = load_trigger_state(Some(&editor_files), "missing", &texts);
    assert_eq!(always.mode, TriggerMode::Always);
    assert!(always.unlock_population.guid.is_empty());
    assert_eq!(
        load_trigger_state(None, "a", &texts).mode,
        TriggerMode::Always
    );
    let _ = texts;
}

#[test]
fn retail_current_cotton_binds_with_localized_name_and_description() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let assets = root.join("target/retail-current/data33/data/config/export/main/asset/assets.xml");
    if !assets.is_file() {
        eprintln!("SKIP: retail-current assets.xml not present");
        return;
    }
    let loaded = load_assets_file(&assets, &mut |_| {}).expect("retail assets load");
    let texts_path = root.join("target/retail-current/data33/data/config/gui/texts_english.xml");
    let texts = GameTexts::load(&texts_path).expect("texts_english loads");
    assert_eq!(loaded.catalog.assets.len(), 96_102);
    assert!(texts.len() > 50_000);
    let index = loaded
        .catalog
        .assets
        .iter()
        .position(|asset| asset.guid == "1010253")
        .unwrap();
    let editor_files = root.join("ModTool_5.5/ModTool/EditorFiles");
    let model = ProductModel::load(&loaded, index, Some(&editor_files), &texts, Lang::English)
        .expect("cotton binds");
    assert_eq!(model.name, "Cotton", "TEXTFORID(1010253)");
    assert_eq!(model.description_guid, "11787");
    assert_eq!(model.description, "Notoriously hard work to pick.");
    assert_eq!(model.price, "5");
    assert_eq!(model.category_guid, "11702");
    assert_eq!(model.category_options[0].label, "Resource");
    assert_eq!(model.storage_level, "Building");
    assert_eq!(model.regions, [false, true, false, true]);
    assert_eq!(model.production_regions, [false, true, false, false]);
    assert_eq!(model.morale, "0");
    assert_eq!(model.expedition[0].attribute, "Medicine");
    assert_eq!(model.expedition[0].label, "Medicine");
    assert_eq!(model.expedition[0].amount, "10");
    assert!(
        model.warehouse_rows.len() >= 5,
        "cotton is in several warehouse lists"
    );
    assert!(
        model.warehouse_rows.iter().any(|row| row.id == "502038"),
        "AgriculturalGoods_SouthAmerica contains cotton"
    );
    assert!(
        model
            .warehouse_rows
            .iter()
            .all(|row| !row.id.is_empty() && !row.list.is_empty())
    );
}

/// Every product of the game loses nothing when it is saved without a change.
#[test]
fn every_product_of_the_game_can_be_saved() {
    let Some(path) = std::env::var_os("MODTOOL_ASSETS_XML").map(PathBuf::from) else {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
        return;
    };
    let loaded = load_assets_file(&path, &mut |_| {}).unwrap();
    let texts = GameTexts::default();
    let mut count = 0;
    for (index, asset) in loaded.catalog.assets.iter().enumerate() {
        if asset.effective_template != "Product" {
            continue;
        }
        let model = ProductModel::load(&loaded, index, None, &texts, Lang::English).unwrap();
        let (mut document, node) = model.export_copy(&loaded, None).unwrap();
        let sections = |document: &Document| {
            ["Product", "ExpeditionAttribute"].map(|name| {
                let section = document.find_path(node, &["Values", name]);
                section.map(|section| document.subtree_to_string(section))
            })
        };
        let before = sections(&document);
        model.write_export(&mut document, None).unwrap();
        assert_eq!(sections(&document), before, "{}", asset.guid);
        count += 1;
    }
    assert!(count > 200, "{count} products");
}
