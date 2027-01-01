//! Tests of the running editor with a small game.

use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;

const TEST_TEXTS: &str = r#"<TextExport><Texts>
  <Text><GUID>1010262</GUID><Text>Grain Farm</Text></Text>
  <Text><GUID>1010268</GUID><Text>Second Farm</Text></Text>
  <Text><GUID>1010304</GUID><Text>Coal Mine</Text></Text>
  <Text><GUID>11787</GUID><Text>Produces goods.</Text></Text>
  <Text><GUID>11143</GUID><Text>Default description.</Text></Text>
  <Text><GUID>1010192</GUID><Text>Grain</Text></Text>
  <Text><GUID>1010196</GUID><Text>Timber</Text></Text>
  <Text><GUID>1010202</GUID><Text>Reinforced Concrete</Text></Text>
  <Text><GUID>1010231</GUID><Text>Cement</Text></Text>
  <Text><GUID>1010219</GUID><Text>Steel</Text></Text>
  <Text><GUID>1010017</GUID><Text>Coins</Text></Text>
  <Text><GUID>1010571</GUID><Text>Grain Fertility</Text></Text>
  <Text><GUID>1010052</GUID><Text>Farmer Workforce</Text></Text>
  <Text><GUID>1010117</GUID><Text>Engineer Workforce</Text></Text>
  <Text><GUID>100438</GUID><Text>Schooner</Text></Text>
  <Text><GUID>119025</GUID><Text>Silo</Text></Text>
  <Text><GUID>119026</GUID><Text>Tractor Barn</Text></Text>
  <Text><GUID>15000000</GUID><Text>Farmers</Text></Text>
  <Text><GUID>15000001</GUID><Text>Workers</Text></Text>
  <Text><GUID>25000189</GUID><Text>Build Menu</Text></Text>
  <Text><GUID>1000178</GUID><Text>Quick Product</Text></Text>
  <Text><GUID>193400</GUID><Text>Effect Target One</Text></Text>
  <Text><GUID>1010270</GUID><Text>Farm Module</Text></Text>
</Texts></TextExport>"#;

const TEST_FARM_ASSET: &str = r#"<Asset>
  <Template>FarmBuilding</Template>
  <Values>
    <Standard>
      <GUID>1010262</GUID><Name>agriculture_01</Name>
      <IconFilename>data/ui/2kimages/main/3dicons/icon_cereals_2.png</IconFilename>
      <InfoDescription>11787</InfoDescription>
    </Standard>
    <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
    <Blocking><GroundDecalAsset>0</GroundDecalAsset></Blocking>
    <Cost>
      <Costs>
        <Item><Ingredient>1010017</Ingredient><Amount>500</Amount></Item>
        <Item><Ingredient>1010196</Ingredient><Amount>4</Amount></Item>
        <Item><Ingredient>1010205</Ingredient></Item>
      </Costs>
    </Cost>
    <Object><Variations><Item><Filename>data/graphics/buildings/production/agriculture_01/agriculture_01.cfg</Filename></Item></Variations></Object>
    <Selection><ParticipantMessageArcheType>Resident_tier01_atWork</ParticipantMessageArcheType></Selection>
    <FactoryBase>
      <FactoryOutputs><Item><Product>1010192</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item></FactoryOutputs>
      <CycleTime>60</CycleTime><IsMainFactory>1</IsMainFactory>
    </FactoryBase>
    <Factory7><NeededFertility>1010571</NeededFertility></Factory7>
    <LogisticNode />
    <ModuleOwner>
      <ModuleLimits><Main><Limit>144</Limit></Main></ModuleLimits>
      <ConstructionOptions><Item><ModuleGUID>1010270</ModuleGUID></Item></ConstructionOptions>
      <AdditionalModule>269839</AdditionalModule>
      <FertilizerModuleData><Module>25240</Module></FertilizerModuleData>
      <ModuleBuildRadius>0</ModuleBuildRadius>
      <HardFarmsConfig>1</HardFarmsConfig>
      <EnableIrrigationFertilizer>1</EnableIrrigationFertilizer>
      <IrrigationLevelsWorking>LowWater;MediumWater;HighWater;FullWater</IrrigationLevelsWorking>
      <IrrigationLevelsBoosting>LowWater;MediumWater;HighWater;FullWater</IrrigationLevelsBoosting>
    </ModuleOwner>
    <Maintenance><Maintenances>
      <Item><Product>1010017</Product><Amount>20</Amount><InactiveAmount>10</InactiveAmount></Item>
      <Item><Product>1010052</Product><Amount>20</Amount></Item>
    </Maintenances></Maintenance>
    <Industrializable />
    <Motorizable><MotorizableType>Tractor</MotorizableType></Motorizable>
    <IncidentInfectable><IncidentInfectionChanceFactors>
      <Fire><BaseChance>0.1</BaseChance><DensityDistance>20</DensityDistance></Fire>
      <Riot><FactoryOvertimeFactor>0.4</FactoryOvertimeFactor></Riot>
    </IncidentInfectable>
  </Values>
</Asset>"#;

const TEST_FARM_ASSET_2: &str = r#"<Asset>
  <Template>FarmBuilding</Template>
  <Values>
    <Standard>
      <GUID>1010268</GUID><Name>agriculture_02</Name>
      <IconFilename>data/ui/2kimages/main/3dicons/icon_cereals_2.png</IconFilename>
      <InfoDescription>11787</InfoDescription>
    </Standard>
    <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
    <Object><Variations><Item><Filename>data/graphics/buildings/production/agriculture_02/agriculture_02.cfg</Filename></Item></Variations></Object>
    <FactoryBase>
      <FactoryOutputs><Item><Product>1010192</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item></FactoryOutputs>
      <CycleTime>60</CycleTime><IsMainFactory>1</IsMainFactory>
    </FactoryBase>
    <Maintenance><Maintenances>
      <Item><Product>1010017</Product><Amount>20</Amount></Item>
    </Maintenances></Maintenance>
  </Values>
</Asset>"#;

const TEST_FACTORY_ASSET: &str = r#"<Asset>
  <Template>SlotFactoryBuilding7</Template>
  <Values>
    <Standard>
      <GUID>1010304</GUID><Name>mining_01</Name>
      <IconFilename>data/ui/2kimages/main/3dicons/icon_coal.png</IconFilename>
      <InfoDescription>11787</InfoDescription>
    </Standard>
    <Building><AssociatedRegions>Arctic;Africa</AssociatedRegions><TerrainType>Coast</TerrainType></Building>
    <Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>15000</Amount></Item></Costs></Cost>
    <Object><Variations><Item><Filename>data/graphics/buildings/production/mining_01/mining_01.cfg</Filename></Item></Variations></Object>
    <Selection><ParticipantMessageArcheType>Africa_Resident_tier02</ParticipantMessageArcheType></Selection>
    <FactoryBase>
      <FactoryInputs>
        <Item><Product>1010231</Product><Amount>1</Amount><StorageAmount>3</StorageAmount></Item>
        <Item><Product>1010219</Product><Amount>1</Amount><StorageAmount>4</StorageAmount></Item>
      </FactoryInputs>
      <FactoryOutputs><Item><Product>1010202</Product><Amount>1</Amount><StorageAmount>2</StorageAmount></Item></FactoryOutputs>
      <CycleTime>30</CycleTime><IsMainFactory>0</IsMainFactory>
    </FactoryBase>
    <Factory7 />
    <LogisticNode><PathLayers>Street;Railway</PathLayers></LogisticNode>
    <Slot><SlotType>Coal</SlotType><WorkArea>1010542</WorkArea></Slot>
    <Maintenance><Maintenances>
      <Item><Product>1010017</Product><Amount>400</Amount><InactiveAmount>200</InactiveAmount></Item>
      <Item><Product>1010117</Product><Amount>75</Amount></Item>
    </Maintenances></Maintenance>
    <Industrializable><BoostedByIndustrialization>0</BoostedByIndustrialization></Industrializable>
    <Heated><RequiresHeat>0</RequiresHeat></Heated>
    <IncidentInfectable><IncidentInfectionChanceFactors>
      <Fire><DensityDistance>20</DensityDistance></Fire>
    </IncidentInfectionChanceFactors></IncidentInfectable>
  </Values>
</Asset>"#;

pub(super) struct BuildingFixture {
    _dir: tempfile::TempDir,
    assets: PathBuf,
    editor_files: PathBuf,
    texts: PathBuf,
}

pub(super) fn building_fixture() -> BuildingFixture {
    let dir = tempfile::tempdir().expect("tempdir");
    let assets = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><AssetList><Assets>{TEST_FARM_ASSET}{TEST_FARM_ASSET_2}{TEST_FACTORY_ASSET}<Asset><Template>GuildhouseItem</Template><Values><Standard><GUID>110936</GUID><Name>item</Name></Standard><Item><Rarity>Common</Rarity></Item></Values></Asset><Asset><Template>Text</Template><Values><Standard><GUID>11787</GUID></Standard><Text><LocaText><English><Text>Produces goods.</Text></English></LocaText></Text></Values></Asset></Assets></AssetList>"
    );
    let assets_path = dir.path().join("assets.xml");
    fs::write(&assets_path, assets).expect("write assets");
    let texts = dir.path().join("texts_english.xml");
    fs::write(&texts, TEST_TEXTS).expect("write texts");
    let editor_files = dir.path().join("EditorFiles");
    fs::create_dir_all(editor_files.join("_lFertilityAll")).expect("fertility dir");
    fs::write(
        editor_files.join("_lFertilityAll").join("xml.list"),
        "1010571 [Getreide-Fruchtbarkeit].xml\n",
    )
    .expect("fertility list");
    fs::create_dir_all(editor_files.join("_lEffects")).expect("effects dir");
    fs::create_dir_all(editor_files.join("_lMenuAll")).expect("menu dir");
    fs::write(editor_files.join("_lMenuAll").join("xml.list"), "").expect("menu list");
    fs::create_dir_all(editor_files.join("_tAll")).expect("tAll dir");
    BuildingFixture {
        _dir: dir,
        assets: assets_path,
        editor_files,
        texts,
    }
}

pub(super) fn load_building_app(
    fixture: &BuildingFixture,
    kind: BuildingKind,
    guid: &str,
) -> BuildingApp {
    let editor = match kind {
        BuildingKind::Farm => EditorKind::Farm,
        BuildingKind::Factory => EditorKind::Factory,
    };
    let opts = LaunchOptions {
        editor,
        assets: Some(fixture.assets.clone()),
        editor_files: Some(fixture.editor_files.clone()),
        texts: Some(fixture.texts.clone()),
        guid: Some(guid.to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    };
    let mut app = BuildingApp::new(opts, kind).expect("BuildingApp::new");
    assert_eq!(app.run_loop(), None);
    assert!(
        app.test_model().is_some(),
        "fixture asset {guid} should bind"
    );
    app
}

/// Cattle Farm 101269 and Nandu Farm 5457 take their radius from the template.
#[test]
fn a_radius_of_the_template_is_not_written_with_other_module_changes() {
    let asset = TEST_FARM_ASSET
        .replace(
            "<Template>FarmBuilding</Template>",
            "<Template>FarmBuilding_Electrifiable</Template>",
        )
        .replace("<ModuleBuildRadius>0</ModuleBuildRadius>", "");
    let saved = |change: fn(&mut BuildingModel)| {
        let mut document = modtool_core::Document::parse(&asset).expect("asset");
        let root = document.root_element().expect("root");
        let mut model = BuildingModel::from_xml(&document, root, BuildingKind::Farm);
        assert_eq!(model.build_radius, "10");
        change(&mut model);
        model.write_all(&mut document).expect("write");
        String::from_utf8(document.to_bytes()).expect("text")
    };
    let xml = saved(|model| model.num_modules = "99".to_owned());
    assert!(xml.contains("<Limit>99</Limit>"), "{xml}");
    assert!(!xml.contains("ModuleBuildRadius"), "{xml}");
    let xml = saved(|model| model.build_radius = "12".to_owned());
    assert!(
        xml.contains("<ModuleBuildRadius>12</ModuleBuildRadius>"),
        "{xml}"
    );
}

#[test]
fn build_permit_farms_open_save_and_go_to_farm_mods() {
    let dir = tempfile::tempdir().expect("temp folder");
    let permit = |guid: &str, template: &str, name: &str| {
        TEST_FARM_ASSET
            .replace(
                "<Template>FarmBuilding</Template>",
                &format!("<Template>{template}</Template>"),
            )
            .replace("<GUID>1010262</GUID>", &format!("<GUID>{guid}</GUID>"))
            .replace(
                "<Name>agriculture_01</Name>",
                &format!("<Name>{name}</Name>"),
            )
    };
    let assets = dir.path().join("assets.xml");
    fs::write(
        &assets,
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><AssetList><Assets>{}{}{}</Assets></AssetList>",
            TEST_FARM_ASSET,
            permit("24657", "FreeAreaBuilding_BuildPermit", "Forester"),
            permit("24658", "FarmBuilding_BuildPermit", "Aquafarm")
        ),
    )
    .expect("write assets");
    let texts = dir.path().join("texts_english.xml");
    fs::write(&texts, TEST_TEXTS).expect("write texts");
    let editor_files = dir.path().join("EditorFiles");
    fs::create_dir_all(editor_files.join("_lEffects")).unwrap();
    fs::create_dir_all(editor_files.join("_lMenuAll")).unwrap();
    fs::write(editor_files.join("_lMenuAll/xml.list"), "").unwrap();
    for folder in ["_lAssets", "_lAssets_Items"] {
        fs::create_dir_all(editor_files.join(folder)).unwrap();
        fs::write(editor_files.join(folder).join("xml.list"), "").unwrap();
    }
    fs::create_dir_all(editor_files.join("_tAll")).unwrap();
    let opts = LaunchOptions {
        editor: EditorKind::Farm,
        assets: Some(assets),
        editor_files: Some(editor_files),
        texts: Some(texts),
        guid: Some("1010262".to_owned()),
        exit_after_bind: true,
        ..Default::default()
    };
    let mut app = BuildingApp::new(opts, BuildingKind::Farm).expect("FarmApp");
    assert_eq!(app.run_loop(), None);
    assert_eq!(app.test_model().expect("model").guid, "1010262");
    app.test_load_finder_result("24657");
    assert_eq!(app.test_model().expect("model").guid, "24657");
    assert_eq!(
        app.test_model().expect("model").template,
        "FreeAreaBuilding_BuildPermit"
    );
    app.test_load_finder_result("24658");
    assert_eq!(app.test_model().expect("model").guid, "24658");
    assert_eq!(
        app.test_model().expect("model").template,
        "FarmBuilding_BuildPermit"
    );

    let root = dir.path().join("app");
    app.test_set_export_root(&root);
    let request = app.build_create_mod_request().expect("request");
    assert_eq!(request.export.editor, LegacyEditor::Farm);
    let built = modtool_features::export::build_mod(&request.export).expect("built");
    let pickup_root = dir.path().join("pickup");
    let layout = modtool_features::modmanager::PickupLayout::new(&pickup_root)
        .with_new_mods_dir(built.mod_dir.parent().expect("new_mods"));
    let mut names = GameTextDictionary::new();
    names.add_text("24658", "Aquafarm");
    let report =
        modtool_features::modmanager::pickup_mods(&layout, &names, &built.folder_name).unwrap();
    assert_eq!(report.picked.len(), 1);
    assert_eq!(
        report.picked[0].destination_folder.as_deref(),
        Some("_tFarmsMODs")
    );
    assert!(pickup_root.join("EditorFiles/_tFarmsMODs").is_dir());
    assert_eq!(
        crate::windows::quickload::editor_of_template("FactoryBuilding7_BuildPermit"),
        Some(3)
    );
}

#[test]
fn farm_picker_arms_update_model_lists_and_trigger_state() {
    let fixture = building_fixture();
    let mut app = load_building_app(&fixture, BuildingKind::Farm, "1010262");
    assert_eq!(app.test_model().expect("model").guid, "1010262");

    // $BTOBJID / $BTFREEAREATYPE (72021–72030) cache pickers.
    app.test_set_picker_result("FarmObj1");
    app.test_click("$BTOBJID");
    assert_eq!(app.test_form().text("$BTOBJID"), "FarmObj1");
    assert_eq!(app.test_model().expect("model").object_id, "FarmObj1");
    app.test_set_picker_result("HarborArea");
    app.test_click("$BTFREEAREATYPE");
    assert_eq!(app.test_form().text("$BTFREEAREATYPE"), "HarborArea");
    assert_eq!(
        app.test_model().expect("model").free_area_type,
        "HarborArea"
    );

    // $BTSOUND (72008–72013) / $BTMODULE (71938–71944) / $BTOBJFERTI
    // (71927–71937).
    app.test_set_picker_result("1010192");
    app.test_click("$BTSOUND");
    assert_eq!(app.test_form().text("$BTSOUND"), "Grain");
    assert_eq!(app.test_form().text("$ISOUNDGUID"), "1010192");
    assert_eq!(app.test_model().expect("model").sound_guid, "1010192");
    // $BTSOUNDDEF (FARM 72005–72007 / FACTORY7 72557–72559).
    app.test_click("$BTSOUNDDEF");
    assert_eq!(app.test_form().text("$BTSOUND"), "Grain Farm");
    assert_eq!(app.test_form().text("$ISOUNDGUID"), "1010262");
    assert_eq!(app.test_model().expect("model").sound_guid, "1010262");
    app.test_set_picker_result("1010270");
    app.test_click("$BTMODULE");
    assert_eq!(app.test_form().text("$IMODULEGUID"), "1010270");
    assert_eq!(app.test_model().expect("model").module_guid, "1010270");
    app.test_set_picker_result("1010571");
    app.test_click("$BTOBJFERTI");
    assert_eq!(app.test_form().text("$BTOBJFERTI"), "Grain Fertility");
    assert_eq!(app.test_form().text("$IOBJFERTIGUID"), "1010571");
    assert_eq!(app.test_model().expect("model").obj_fert_guid, "1010571");

    // $BTBOOSTER (71908–71926): Silo vs Tractor from the TEXTFORID name.
    app.test_set_picker_result("119025");
    app.test_click("$BTBOOSTER");
    assert_eq!(app.test_form().text("$BTBOOSTER"), "Silo");
    assert_eq!(app.test_form().text("$IBOOSTERTYPE"), "Silo");
    assert_eq!(app.test_form().text("$IBOOSTERGUID"), "119025");
    assert_eq!(app.test_model().expect("model").motorizable_type, "Silo");
    assert_eq!(app.test_model().expect("model").booster_guid, "119025");
    app.test_set_picker_result("119026");
    app.test_click("$BTBOOSTER");
    assert_eq!(app.test_form().text("$BTBOOSTER"), "Tractor Barn");
    assert_eq!(app.test_form().text("$IBOOSTERTYPE"), "Tractor");
    assert_eq!(app.test_model().expect("model").motorizable_type, "Tractor");
    assert_eq!(app.test_model().expect("model").booster_guid, "119026");

    // $BTPEEK (CHECKINGREDIENTS 66897–66899): no rows → no dialog.
    app.test_capture_peek();
    app.test_click("$BTPEEK");
    assert_eq!(app.test_peek_rows(), Some(Vec::new()));

    // $BTADDTARGETGROUP (71963–71970): #_lEffects appends TEXTFORID|GUID.
    app.test_set_picker_result("193400");
    app.test_click("$BTADDTARGETGROUP");
    assert_eq!(app.test_form().listview_count("$LTARGETLIST"), 1);
    assert_eq!(
        app.test_form().listview_cell("$LTARGETLIST", 0, 0),
        "Effect Target One"
    );
    assert_eq!(
        app.test_form().listview_cell("$LTARGETLIST", 0, 1),
        "193400"
    );
    assert_eq!(
        app.test_model()
            .expect("model")
            .effect_rows
            .last()
            .map(|row| row[1].as_str()),
        Some("193400")
    );
    // $BTPEEK with no selection traces all rows; with a selection only the
    // selected row (TRACELISTFROMLV($LTARGETLIST, 0)).
    app.test_capture_peek();
    app.test_click("$BTPEEK");
    assert_eq!(app.test_peek_rows(), Some(vec!["193400".to_owned()]));
    app.test_set_picker_result("193401");
    app.test_click("$BTADDTARGETGROUP");
    assert_eq!(app.test_form().listview_count("$LTARGETLIST"), 2);
    // `$LTARGETLIST` is `LVS_SORTASCENDING` (tables::buildings.rs): the
    // label-less 193401 sorts before "Effect Target One", so find its row
    // instead of assuming insertion order.
    let row_193401 = (0..2)
        .find(|&row| app.test_form().listview_cell("$LTARGETLIST", row, 1) == "193401")
        .expect("193401 row in sorted target list");
    app.test_form().listview_select("$LTARGETLIST", row_193401);
    assert_eq!(
        app.test_form().listview_selected_rows("$LTARGETLIST"),
        vec![row_193401]
    );
    app.test_click("$BTPEEK");
    assert_eq!(app.test_peek_rows(), Some(vec!["193401".to_owned()]));

    // IMPORTOBJECT (49386–49394) via F9: same-editor Farm GUID loads.
    app.test_set_import_result(Some("Second Farm->1010268"));
    app.test_key(0x78, false);
    assert_eq!(app.test_form().text("$IGUID"), "1010268");
    assert_eq!(app.test_model().expect("model").guid, "1010268");
    app.test_load_finder_result("1010262");
    assert_eq!(app.test_model().expect("model").guid, "1010262");

    // $BTINGREDIENT1..6 (CHECKINGREDIENTS 66826–66874): slot 1 keeps the
    // loaded amount 500; empty slot 4 defaults to 10.
    app.test_set_picker_result("1010192");
    app.test_click("$BTINGREDIENT1");
    assert_eq!(app.test_form().text("$IINGREDIENTGUID1"), "1010192");
    assert_eq!(app.test_form().text("$IAMOUNT1"), "500");
    app.test_set_picker_result("1010196");
    app.test_click("$BTINGREDIENT4");
    assert_eq!(app.test_form().text("$IINGREDIENTGUID4"), "1010196");
    assert_eq!(app.test_form().text("$IAMOUNT4"), "10");
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.ingredients[0].guid, "1010192");
        assert_eq!(model.ingredients[0].amount, "500");
        assert_eq!(model.ingredients[3].guid, "1010196");
        assert_eq!(model.ingredients[3].amount, "10");
    }

    // $BTMAINTENANCE1/2 (66806–66825): defaults 25 / 250 when amount is 0,
    // loaded amounts preserved otherwise.
    app.test_set_picker_result("1010192");
    app.test_click("$BTMAINTENANCE1");
    assert_eq!(app.test_form().text("$IMAINTENANCEGUID1"), "1010192");
    assert_eq!(app.test_form().text("$IMAINTENANCEAMOUNT1"), "20");
    app.test_form().set_text("$IMAINTENANCEAMOUNT2", "");
    app.test_set_picker_result("1010196");
    app.test_click("$BTMAINTENANCE2");
    assert_eq!(app.test_form().text("$IMAINTENANCEGUID2"), "1010196");
    assert_eq!(app.test_form().text("$IMAINTENANCEAMOUNT2"), "250");
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.maintenance[0].guid, "1010192");
        assert_eq!(model.maintenance[0].amount, "20");
        assert_eq!(model.maintenance[1].guid, "1010196");
        assert_eq!(model.maintenance[1].amount, "250");
    }

    // $BTTIER0 (71977–71992): #_pProducts output product with default
    // amount 1 / storage 5 and the FIXMAINFACTORY check.
    app.test_form().set_text("$IOUTPUTAMOUNT", "0");
    app.test_form().set_text("$IOUTPUTMAX", "0");
    app.test_set_picker_result("1010192");
    app.test_click("$BTTIER0");
    assert_eq!(app.test_form().text("$IOUTPUTGUID"), "1010192");
    assert_eq!(app.test_form().text("$IOUTPUTAMOUNT"), "1");
    assert_eq!(app.test_form().text("$IOUTPUTMAX"), "5");
    assert!(app.test_form().is_checked("$MAINFACTORYCHECK"));
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.output.guid, "1010192");
        assert_eq!(model.output.amount, "1");
        assert_eq!(model.output.storage, "5");
        assert_eq!(model.output_name, "Grain");
        assert!(model.main_factory);
    }

    // $BTMODEL (72014–72020) + $BTMODELDEF (FARM 72002–72004) +
    // $BTMODELVIEW (72000–72001).
    app.test_set_picker_result("100438");
    app.test_click("$BTMODEL");
    assert_eq!(app.test_form().text("$BTMODEL"), "Schooner");
    assert_eq!(app.test_form().text("$IMODELGUID"), "100438");
    assert_eq!(app.test_model().expect("model").model_guid, "100438");
    app.test_click("$BTMODELDEF");
    assert_eq!(app.test_form().text("$BTMODEL"), "Grain Farm");
    assert_eq!(app.test_form().text("$IMODELGUID"), "1010262");
    assert_eq!(app.test_model().expect("model").model_guid, "1010262");
    app.test_click("$BTMODELVIEW");
    assert!(crate::windows::model_viewer::is_open());
    app.test_click("$BTMODELVIEW");
    assert!(!crate::windows::model_viewer::is_open());

    // Trigger target pick (CHECKTRIGGERRADIO): object target gets GUID,
    // amount 1 and label; an empty paired row receives the same target.
    app.test_form().set_checked("$CTRIGGEROBJECT", true);
    app.test_click("$CTRIGGEROBJECT");
    assert_eq!(
        app.test_model().expect("model").trigger.mode,
        TriggerMode::Objects
    );
    app.test_set_picker_result("15000001");
    app.test_click("$BTTRIGGERUNHIDEOBJECT");
    assert_eq!(app.test_form().text("$BTTRIGGERUNHIDEOBJECT"), "Workers");
    assert_eq!(app.test_form().text("$ITRIGGERUNHIDEOBJECT"), "1");
    assert_eq!(
        app.test_form().text("$ITRIGGERUNHIDEOBJECTGUID"),
        "15000001"
    );
    {
        let trigger = app.test_model().expect("model").trigger.clone();
        assert_eq!(trigger.unhide_object.guid, "15000001");
        assert_eq!(trigger.unhide_object.amount, "1");
        assert_eq!(trigger.unhide_object.label, "Workers");
        assert_eq!(trigger.unlock_object.guid, "15000001");
        assert_eq!(trigger.unlock_object.amount, "1");
    }

    // $CPARTICIPANTSQUICK (UPDATEPARTICIPANT 48264–48304): population
    // trigger mode, resident targets, maintenance 2, build-menu row and
    // region group.
    app.test_form().set_checked("$CPARTICIPANTSQUICK", true);
    app.test_select_participant(0);
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.participant, "Resident_tier01_atWork");
        assert_eq!(model.participant_index, Some(0));
        assert_eq!(model.trigger.mode, TriggerMode::Population);
        assert_eq!(model.trigger.unhide_population.guid, "15000000");
        assert_eq!(model.trigger.unhide_population.amount, "1");
        assert_eq!(model.trigger.unhide_population.label, "Farmers");
        assert_eq!(model.trigger.unlock_population.guid, "15000000");
        assert_eq!(model.maintenance[1].guid, "1010052");
        assert_eq!(model.build_menu_rows.len(), 1);
        assert_eq!(model.build_menu_rows[0][1], "before");
        assert_eq!(model.build_menu_rows[0][3], "25000189");
        assert_eq!(model.build_menu_rows[0][4], "1000178");
        assert_eq!(model.build_menu_rows[0][5], "0");
        assert_eq!(model.build_menu_rows[0][6], "1");
        assert!(model.regions[0]);
        assert!(!model.regions[1] && !model.regions[2] && !model.regions[3]);
    }
    assert!(app.test_form().is_checked("$CTRIGGERPOPULATION"));
    assert_eq!(
        app.test_form().text("$ITRIGGERUNHIDEPOPULATIONGUID"),
        "15000000"
    );
    assert_eq!(
        app.test_form().text("$BTTRIGGERUNHIDEPOPULATION"),
        "Farmers"
    );
    assert_eq!(app.test_form().text("$IMAINTENANCEGUID2"), "1010052");
    // GUICTRLSETPNG: the button holds the GUID.
    assert_eq!(app.test_form().text("$BTMAINTENANCE2"), "1010052");
    assert_eq!(app.test_form().listview_count("$LBUILDMENULIST"), 1);
    assert_eq!(
        app.test_form().listview_cell("$LBUILDMENULIST", 0, 1),
        "before"
    );
    assert!(app.test_form().is_checked("$CMODERATE"));

    // The artistas, whom the original does not know.
    app.test_select_participant(12);
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.participant, "SA_Resident_tier03_atWork");
        assert_eq!(model.trigger.unlock_population.guid, "5403");
        assert_eq!(model.maintenance[1].guid, "5406");
        assert_eq!(model.build_menu_rows[0][3], "5466");
        assert_eq!(model.regions, [false, true, false, false]);
    }

    // $BTSHOWMYITEMS (SHOWRELATEDITEMS 43757–43779): catalog query → picker
    // → LOADOBJECT binds the second fixture farm.
    app.test_set_picker_result("1010268");
    app.test_click("$BTSHOWMYITEMS");
    assert_eq!(app.test_form().text("$IGUID"), "1010268");
    assert_eq!(app.test_model().expect("model").guid, "1010268");
    assert_eq!(app.test_model().expect("model").name, "Second Farm");

    // Persistent $G_HISTORY recorded every loaded Farm GUID.
    assert!(
        crate::windows::history::entries().contains(&"1010262".to_owned()),
        "initial bind recorded"
    );
    assert!(
        crate::windows::history::entries().contains(&"1010268".to_owned()),
        "import/load recorded"
    );

    // Cross-editor handoff: an Item GUID from the Farm editor queues the
    // GUID and requests the Item editor.
    let _guard = crate::program::app::lock_pending_load_guid_for_test();
    let _ = crate::program::app::take_pending_load_guid();
    app.test_load_finder_result("110936");
    assert_eq!(app.next_editor, Some(EditorKind::Item));
    assert_eq!(
        crate::program::app::take_pending_load_guid().as_deref(),
        Some("110936")
    );
    assert_eq!(
        app.test_model().expect("model").guid,
        "1010268",
        "local Farm load is skipped on handoff"
    );
}

/// Fixture with two game menus: the second shows the factory through its
/// production chain.
fn menu_fixture() -> BuildingFixture {
    let fixture = building_fixture();
    let menu = |guid: &str, items: &str| {
        let items: String = items
            .split(' ')
            .map(|item| format!("<Item><Building>{item}</Building></Item>"))
            .collect();
        format!(
            "<Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>{guid}</GUID><Name>m</Name><IconFilename>data/icon_m.png</IconFilename></Standard><ConstructionCategory><BuildingList>{items}</BuildingList></ConstructionCategory></Values></Asset>"
        )
    };
    let extra = format!(
        "{}{}<Asset><Template>ProductionChain</Template><Values><Standard><GUID>500100</GUID><Name>c</Name><IconFilename>data/icon_c.png</IconFilename></Standard><ProductionChain><Building>1010304</Building></ProductionChain></Values></Asset></Assets>",
        menu("25000189", "1010262 1010268"),
        menu("25000", "1010262 500100 1010268"),
    );
    let assets = fs::read_to_string(&fixture.assets).unwrap();
    fs::write(&fixture.assets, assets.replace("</Assets>", &extra)).unwrap();
    fixture
}

#[test]
fn build_menu_buttons_edit_the_exported_rows() {
    let fixture = menu_fixture();
    let app_root = fixture._dir.path().join("app");
    let mut app = load_building_app(&fixture, BuildingKind::Factory, "1010304");
    app.test_set_export_root(&app_root);

    // Loading finds the menu that shows the factory's chain.
    let rows = |app: &BuildingApp| -> Vec<String> {
        app.test_model()
            .unwrap()
            .build_menu_rows
            .iter()
            .map(|row| row[3..].join(";"))
            .collect()
    };
    assert_eq!(rows(&app), ["25000;500100;2;1"]);
    assert_eq!(app.test_model().unwrap().chain_guid, "500100");
    assert_eq!(app.test_form().text("$IBUILDMENUGUID"), "25000");
    assert_eq!(app.test_form().text("$MENUARR[2]"), "500100");
    // Nothing is chosen in the preview yet.
    assert_eq!(app.test_form().text("$HLASTBUTTON"), "");
    assert!(!app.test_form().is_enabled_var("$BTADDBUILDMENU"));

    // A clone goes before the original instead of replacing it.
    app.test_set_picker_result("Test Mill");
    app.test_click("$BTGETFRESHGUID");
    assert_eq!(rows(&app), ["25000;500100;0;1"]);

    // Pick another menu, select its second object, add "after" it.
    app.test_set_picker_result("25000189");
    app.test_click("$BTBUILDMENU");
    app.test_click("$BTADDBUILDMENU");
    assert_eq!(rows(&app).len(), 1, "nothing selected yet");
    app.test_click("$MENUARR[2]");
    // replace -> before -> after
    app.test_click("$PICMENUMODE");
    app.test_click("$PICMENUMODE");
    app.test_click("$BTADDBUILDMENU");
    assert_eq!(rows(&app), ["25000;500100;0;1", "25000189;1010268;1;2"]);
    // The column of the mode stays hidden (62941).
    assert_eq!(
        app.test_form().listview_column_width("$LBUILDMENULIST", 5),
        0
    );

    // The same menu again replaces its row; the fallback can be edited.
    app.test_click("$MENUARR[1]");
    app.test_click("$BTADDBUILDMENU");
    let form = app.test_form();
    form.listview_select("$LBUILDMENULIST", 1);
    form.listview_set_cell("$LBUILDMENULIST", 1, 6, "7");
    app.read_form();
    assert_eq!(rows(&app), ["25000;500100;0;1", "25000189;1010262;1;7"]);
    assert_eq!(app.test_form().listview_count("$LBUILDMENULIST"), 2);

    // Only the remaining row reaches the exported file.
    app.test_form().listview_select("$LBUILDMENULIST", 0);
    let mode = app.test_form().check_state("$CMENUPOSITION");
    app.test_click("$BTREMOVEBUILDMENU");
    assert_eq!(
        app.test_form().check_state("$CMENUPOSITION"),
        mode,
        "only a click on a row takes its mode over"
    );
    let request = app.build_create_mod_request().expect("request");
    let built = modtool_features::export::build_mod(&request.export).expect("build");
    let xml = fs::read_to_string(
        built
            .mod_dir
            .join("data/config/export/main/asset/assets.xml"),
    )
    .unwrap();
    assert!(xml.contains("25000189"), "{xml}");
    assert!(xml.contains("position()=7"), "{xml}");
    assert!(
        !xml.contains("GUID=\"25000\"") && !xml.contains("GUID='25000'"),
        "{xml}"
    );

    app.test_click("$BTREMOVEALLBUILDMENU");
    assert!(rows(&app).is_empty());
}

/// 48507: a building without a fertility shows the first entry of the list.
#[test]
fn a_building_without_fertility_shows_the_first_entry() {
    let fixture = menu_fixture();
    let app = load_building_app(&fixture, BuildingKind::Factory, "1010304");
    let form = app.test_form();
    assert_eq!(form.combo_selected("$CBFERTILITY"), Some(0));
    assert_eq!(form.text("$IFERTILITYGUID"), "");
}

/// 72223 / 52061: the button and the key of the open editor do nothing.
#[test]
fn the_open_editor_is_not_opened_again() {
    let fixture = building_fixture();
    let mut app = load_building_app(&fixture, BuildingKind::Farm, "1010262");
    app.test_click("$DEFFARM");
    app.handle_key(0x71, false);
    assert_eq!(app.next_editor, None);
    app.test_click("$DEFFACTORY");
    assert_eq!(app.next_editor, Some(EditorKind::Factory));
}

#[test]
fn farm_menu_rows_refer_to_the_farm() {
    let fixture = menu_fixture();
    let app = load_building_app(&fixture, BuildingKind::Farm, "1010268");
    let rows = &app.test_model().unwrap().build_menu_rows;
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row[4] == "1010268" && row[5] == "2"));
}

#[test]
fn factory_clone_export_writes_chain_pools_menu_and_model() {
    let fixture = building_fixture();
    let app_root = fixture._dir.path().join("app");
    let model_dir = app_root.join("modgraphics/data/graphics/buildings/production/agriculture_01");
    fs::create_dir_all(&model_dir).unwrap();
    fs::write(model_dir.join("agriculture_01.cfg"), "<Config></Config>").unwrap();
    fs::write(model_dir.join("agriculture_01.ifo"), "<Info>\n</Info>").unwrap();

    let mut app = load_building_app(&fixture, BuildingKind::Factory, "1010304");
    app.test_set_export_root(&app_root);
    app.test_set_picker_result("Test Mill");
    app.test_click("$BTGETFRESHGUID");
    {
        let model = app.model.as_mut().unwrap();
        // Produced by TEST_FARM_ASSET (1010262).
        model.inputs[0].guid = "1010192".to_owned();
        model.inputs[1].guid.clear();
        model.regions = [true, false, false, false];
        model.description = "Grinds test grain.".to_owned();
        model.effect_rows = vec![["Mills".to_owned(), "190001".to_owned()]];
        model.build_menu_rows =
            vec![["Menu", "after", "Farm", "25000", "1010262", "1", "4"].map(str::to_owned)];
        model.model_guid = "1010262".to_owned();
        model.model_filename =
            crate::data::mod_export::model_path_for_guid(app.loaded.as_ref(), None, "1010262")
                .expect("model file of the picked farm");
    }
    app.create_tiers();
    app.sync_form_from_model();
    let request = app.build_create_mod_request().expect("request");
    let model = app.test_model().unwrap().clone();
    assert_eq!(model.guid, "1400000000");
    let mut guids = vec![
        model.guid.clone(),
        model.chain_guid.clone(),
        model.description_guid.clone(),
    ];
    guids.sort();
    guids.dedup();
    assert_eq!(
        guids.len(),
        3,
        "object, chain and text GUIDs differ: {guids:?}"
    );

    let built = modtool_features::export::build_mod(&request.export).expect("build");
    let xml = fs::read_to_string(
        built
            .mod_dir
            .join("data/config/export/main/asset/assets.xml"),
    )
    .unwrap();
    let chain = &model.chain_guid;
    assert!(
        xml.contains("<Template>ProductionChain</Template>"),
        "{xml}"
    );
    assert!(xml.contains("<Building>1010262</Building>"), "{xml}");
    assert!(
        xml.contains("/Values/ItemEffectTargetPool/EffectTargetGUIDs"),
        "{xml}"
    );
    // Original game menus receive the chain, not the building (54573).
    assert!(
        xml.contains("addNextSibling\" GUID=\"25000\"") || xml.contains("GUID='25000'"),
        "{xml}"
    );
    assert!(
        xml.contains(&format!("<Building>{chain}</Building>")),
        "{xml}"
    );
    assert!(
        xml.contains("<ModToolMenu>next;25000;1010262;4</ModToolMenu>"),
        "{xml}"
    );
    assert!(
        xml.contains("<ModToolTiers>1010262;0;0;0;0;0;0;0;0;0;0;0;0;0</ModToolTiers>"),
        "{xml}"
    );
    assert!(
        xml.contains(&format!(
            "<ModToolProductionChain>{chain}</ModToolProductionChain>"
        )),
        "{xml}"
    );
    assert!(
        xml.contains(&format!(
            "<InfoDescription>{}</InfoDescription>",
            model.description_guid
        )),
        "{xml}"
    );
    assert_eq!(xml.matches("<ModTool>").count(), 1);
    for extension in ["cfg", "ifo"] {
        assert!(
            built
                .mod_dir
                .join("data/graphics/buildings/production/agriculture_01")
                .join(format!("agriculture_01.{extension}"))
                .is_file()
        );
    }

    // Exporting again keeps every GUID.
    app.build_create_mod_request().expect("second request");
    let again = app.test_model().unwrap();
    assert_eq!(again.chain_guid, model.chain_guid);
    assert_eq!(again.description_guid, model.description_guid);
}

#[test]
fn export_builds_f14_create_mod_request_with_region_suffix() {
    let scratch =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/wave7b-f14-building");
    let _ = fs::remove_dir_all(&scratch);
    fs::create_dir_all(&scratch).expect("scratch dir");
    let icon = scratch.join("icon.png");
    fs::write(&icon, b"\x89PNG\r\n\x1a\n").expect("write icon");
    let fixture = building_fixture();

    let mut farm = load_building_app(&fixture, BuildingKind::Farm, "1010262");
    farm.test_set_export_root(&scratch);
    farm.current_icon = Some(icon.to_string_lossy().into_owned());
    let request = farm.build_create_mod_request().expect("farm F14 request");
    assert!(farm.test_last_create_request().is_some());
    assert_eq!(
        request.export.editor,
        modtool_mods::compiler::LegacyEditor::Farm
    );
    assert_eq!(
        request.export.object_name,
        farm.test_model().expect("model").display_name()
    );
    assert_eq!(request.export.object_guid, "1010262");
    assert_eq!(request.export.region, "Moderate");
    assert_eq!(request.export.icon_source.as_deref(), Some(icon.as_path()));
    match &request.export.save {
        modtool_features::export::SaveXml::Inline(xml) => {
            assert!(xml.contains("<ModTool>"), "{xml}");
            assert!(xml.contains("<GUID>1010262</GUID>"), "{xml}");
        }
        other => panic!("expected inline save XML, got {other:?}"),
    }
    let plan = modtool_features::export::plan_export(&request.export).expect("preflight");
    assert!(plan.folder_name.ends_with("_aw"), "{}", plan.folder_name);
    assert_eq!(
        plan.mod_dir,
        scratch.join("new_mods").join(&plan.folder_name)
    );

    let mut factory = load_building_app(&fixture, BuildingKind::Factory, "1010304");
    factory.test_set_export_root(&scratch);
    let request = factory
        .build_create_mod_request()
        .expect("factory F14 request");
    assert_eq!(
        request.export.editor,
        modtool_mods::compiler::LegacyEditor::Factory
    );
    assert_eq!(request.export.object_guid, "1010304");
    assert_eq!(request.export.region, "Arctic;Africa");
    let plan = modtool_features::export::plan_export(&request.export).expect("preflight");
    assert!(plan.folder_name.ends_with("_ar_en"), "{}", plan.folder_name);
    let _ = fs::remove_dir_all(&scratch);
}

#[test]
fn building_quick_save_on_close_and_startup_def_load_restore_form() {
    let fixture = building_fixture();
    let quick_root = fixture._dir.path().join("quicksave");
    let mut app = load_building_app(&fixture, BuildingKind::Farm, "1010262");
    app.test_set_quick_root(&quick_root);
    app.test_form().set_text("$INAME", "Quick Saved Farm");
    app.test_click("$DEFCANCEL");
    let quick_file = quick_root.join("Temp").join("farms.quick");
    assert!(
        quick_file.is_file(),
        "DEFSAVE on $DEFCANCEL writes farms.quick"
    );
    let opts = LaunchOptions {
        editor: EditorKind::Farm,
        assets: Some(fixture.assets.clone()),
        editor_files: Some(fixture.editor_files.clone()),
        texts: Some(fixture.texts.clone()),
        guid: Some("1010262".to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(30_000),
        ..Default::default()
    };
    let mut app2 = BuildingApp::new(opts, BuildingKind::Farm).expect("second BuildingApp");
    app2.test_set_quick_root(&quick_root);
    assert_eq!(app2.run_loop(), None);
    assert_eq!(app2.test_form().text("$INAME"), "Quick Saved Farm");
    assert!(!quick_file.exists(), "startup DEFLOAD consumes farms.quick");
}

#[test]
fn factory_tier_input_pickers_apply_defaults_and_model_updates() {
    let fixture = building_fixture();
    let mut app = load_building_app(&fixture, BuildingKind::Factory, "1010304");
    assert_eq!(app.test_model().expect("model").guid, "1010304");

    // $BTTIER1_1 / $BTTIER1_2 (72478–72508): #_pProducts input products
    // with default amount 1 / storage 5 when the fields read 0.
    app.test_form().set_text("$IINPUTAMOUNT1", "0");
    app.test_form().set_text("$IINPUTMAX1", "0");
    app.test_set_picker_result("1010196");
    app.test_click("$BTTIER1_1");
    assert_eq!(app.test_form().text("$IINPUTGUID1"), "1010196");
    assert_eq!(app.test_form().text("$IINPUTAMOUNT1"), "1");
    assert_eq!(app.test_form().text("$IINPUTMAX1"), "5");
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.inputs[0].guid, "1010196");
        assert_eq!(model.inputs[0].amount, "1");
        assert_eq!(model.inputs[0].storage, "5");
    }
    app.test_form().set_text("$IINPUTAMOUNT2", "0");
    app.test_form().set_text("$IINPUTMAX2", "0");
    app.test_set_picker_result("1010192");
    app.test_click("$BTTIER1_2");
    assert_eq!(app.test_form().text("$IINPUTGUID2"), "1010192");
    assert_eq!(app.test_form().text("$IINPUTAMOUNT2"), "1");
    assert_eq!(app.test_form().text("$IINPUTMAX2"), "5");
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.inputs[1].guid, "1010192");
        assert_eq!(model.inputs[1].amount, "1");
        assert_eq!(model.inputs[1].storage, "5");
    }

    // Factory DEFSAVE uses factories.quick in the test workspace.
    let quick_root = fixture._dir.path().join("quicksave");
    app.test_set_quick_root(&quick_root);
    app.test_quick_save();
    assert!(
        quick_root.join("Temp").join("factories.quick").is_file(),
        "Factory DEFSAVE writes factories.quick"
    );
}

/// Two factories that make timber.
fn chain_fixture() -> BuildingFixture {
    let fixture = building_fixture();
    let factory = |guid: &str| {
        format!(
            "<Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>{guid}</GUID><Name>f</Name></Standard><Building><AssociatedRegions>Moderate;Africa</AssociatedRegions></Building><FactoryBase><FactoryOutputs><Item><Product>1010196</Product><Amount>1</Amount></Item></FactoryOutputs></FactoryBase></Values></Asset>"
        )
    };
    let extra = format!("{}{}</Assets>", factory("1010266"), factory("1010267"));
    let assets = fs::read_to_string(&fixture.assets).unwrap();
    fs::write(&fixture.assets, assets.replace("</Assets>", &extra)).unwrap();
    fixture
}

/// 668 is "TreePlanter_GGJ_TEST" of the game, listed in `res\unsupported.guid`.
#[test]
fn an_unsupported_test_building_is_no_maker() {
    let fixture = chain_fixture();
    let assets = fs::read_to_string(&fixture.assets).unwrap();
    let planter = assets
        .split("<Asset>")
        .find(|asset| asset.contains("<GUID>1010266</GUID>"))
        .map(|asset| format!("<Asset>{}", asset.replace("1010266", "668")))
        .expect("the fixture's factory");
    let planter = planter.split("</Assets>").next().unwrap().to_owned();
    fs::write(
        &fixture.assets,
        assets.replace("</Assets>", &format!("{planter}</Assets>")),
    )
    .unwrap();
    let mut app = load_building_app(&fixture, BuildingKind::Factory, "1010304");
    assert!(
        !app.resources.compatibility().is_compatible("668"),
        "the list of unsupported objects is read"
    );
    let index = app.chain_index().expect("the lists of makers");
    let makers: Vec<&String> = index.outputs.values().flatten().collect();
    assert!(makers.iter().any(|maker| *maker == "1010266"), "{makers:?}");
    assert!(makers.iter().all(|maker| *maker != "668"), "{makers:?}");
    assert!(!index.inputs.contains_key("668"));
}

#[test]
fn the_production_chain_follows_input_choice_and_region() {
    let fixture = chain_fixture();
    let mut app = load_building_app(&fixture, BuildingKind::Factory, "1010304");
    for (region, ticked) in REGION_VARS.iter().zip([true, false, false, false]) {
        app.test_form().set_checked(region, ticked);
    }
    app.test_set_picker_result("1010196");
    app.test_click("$BTTIER1_1");
    let first = app.test_form().text("$BTTIER1_1");
    assert!(["1010266", "1010267"].contains(&first.as_str()), "{first}");

    // Another building with the same good.
    let other = if first == "1010266" {
        "1010267"
    } else {
        "1010266"
    };
    app.test_set_picker_result(other);
    app.choose_producer("$BTTIER1_1");
    app.read_form();
    assert_eq!(app.test_model().unwrap().tiers[0], other);

    // Timber becomes wanza timber, the workforce African.
    let form = app.test_form();
    form.set_text("$IINGREDIENTGUID1", "1010196");
    form.set_text("$IMAINTENANCEGUID2", "1010117");
    for (region, ticked) in REGION_VARS.iter().zip([false, false, false, true]) {
        form.set_checked(region, ticked);
    }
    app.test_click("$BTCONVERTREGION");
    let model = app.test_model().unwrap();
    assert_eq!(model.ingredients[0].guid, "114356");
    assert_eq!(model.maintenance[1].guid, "114340");
    assert_eq!(model.participant_index, Some(9));
    assert_eq!(model.regions, [false, false, false, true]);

    // Nothing makes this good: the button shows it, but it is no building.
    app.test_set_picker_result("1010017");
    app.test_click("$BTTIER1_1");
    assert_eq!(app.test_form().text("$BTTIER1_1"), "");
    assert_eq!(app.test_model().unwrap().inputs[0].guid, "1010017");
    assert_eq!(app.test_model().unwrap().tiers[0], "");
}

#[test]
fn incidents_are_shown_and_saved_from_the_extras_window() {
    let fixture = building_fixture();
    let mut app = load_building_app(&fixture, BuildingKind::Farm, "1010262");
    let field = INCIDENT_FIELDS[0].var;
    assert_eq!(
        app.extras.text(field),
        app.test_model().unwrap().incident[0]
    );
    app.test_click("$BTEXTRAS");
    assert!(app.extras.is_visible());
    // The editor can be used beside them (74560).
    assert_ne!(unsafe { IsWindowEnabled(app.form.hwnd) }, 0);
    app.extras.set_text(field, "0.5");
    // The cursor stands behind a new text, but before the name (74800).
    for (form, var, cursor) in [(&app.extras, field, 3), (&app.form, "$INAME", 0)] {
        let hwnd = form.hwnd_by_var(var).unwrap();
        assert_eq!(
            crate::ui::native::edit_selection(hwnd),
            Some((cursor, cursor))
        );
    }
    app.read_form();
    assert_eq!(app.test_model().unwrap().incident[0], "0.5");
    app.extras.set_text(field, "0.75");
    let id = app.extras.control_id_for_var(field).unwrap();
    app.handle_extras_event(UiEvent::Command {
        window: app.extras.hwnd as isize,
        id,
        code: EN_CHANGE,
    });
    app.hide_extras();
    app.read_form();
    assert_eq!(app.test_model().unwrap().incident[0], "0.75");
}

#[test]
fn a_saved_mod_restores_its_modtool_block() {
    let fixture = building_fixture();
    let own = TEST_FACTORY_ASSET.replace("<GUID>1010304</GUID>", "<GUID>1400000500</GUID>");
    let own = own.replacen(
        "</Values>",
        "</Values><ModTool><ModToolVersion>5.5</ModToolVersion><ModToolRegions>Moderate</ModToolRegions><ModToolTiers>1010262;0;0;0;0;0;0;0;0;0;0;0;0;0</ModToolTiers><ModToolMenu>prev;25000;1010262;3</ModToolMenu></ModTool>",
        1,
    );
    let file = fixture
        .editor_files
        .join("_tAll")
        .join("1400000500 [Own]_MOD].xml");
    fs::write(file, format!("<ModOps><ModOp>{own}</ModOp></ModOps>")).unwrap();
    let assets = fs::read_to_string(&fixture.assets).unwrap();
    fs::write(
        &fixture.assets,
        assets.replace("</Assets>", &format!("{own}</Assets>")),
    )
    .unwrap();
    let app = load_building_app(&fixture, BuildingKind::Factory, "1400000500");
    let model = app.test_model().unwrap();
    assert_eq!(model.guid, "1400000500");
    assert_eq!(model.regions, [true, false, false, false]);
    assert_eq!(model.tiers[0], "1010262");
    assert_eq!(model.build_menu_rows.len(), 1);
    assert_eq!(
        model.build_menu_rows[0][3..],
        ["25000", "1010262", "0", "3"]
    );
}

#[test]
fn a_cloned_field_becomes_a_mod_and_the_field_of_the_farm() {
    let fixture = building_fixture();
    let mut app = load_building_app(&fixture, BuildingKind::Farm, "1010262");
    let root = tempfile::tempdir().unwrap();
    app.test_set_export_root(root.path());
    let files = root.path().join("EditorFiles");
    fs::create_dir_all(files.join("_tAll")).unwrap();
    fs::write(
        files.join("_tAll/1010270 [Field].xml"),
        "<ModOps><ModOp GUID=\"1010270\" Type=\"replace\" Path=\"/\"><Asset>\
         <Template>Farmfield</Template><Values><Standard><GUID>1010270</GUID><ID>F</ID></Standard>\
         <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>\
         <ModuleIrrigation /></Values></Asset></ModOp></ModOps>",
    )
    .unwrap();
    app.clone_farm_field(&files, "1010270", "My Field").unwrap();

    let guid = app.form.text("$IMODULEGUID");
    assert!(is_own(&guid), "{guid}");
    assert_eq!(app.form.text("$BTMODULE"), "My Field");
    assert_eq!(app.text_for(&guid), "My Field");
    let folder = root.path().join("new_mods/_field_my_field");
    let xml = fs::read_to_string(folder.join("data/config/export/main/asset/assets.xml")).unwrap();
    assert!(xml.contains(&format!("<GUID>{guid}</GUID>")), "{xml}");
    assert!(xml.contains("Moderate;Colony01;Africa;Arctic"));
    assert!(xml.contains("<RequiresIrrigation>0</RequiresIrrigation>"));
    // CREATEMODTAG (69447): the type and the numbers of the mod's objects.
    let tag = fs::read_to_string(folder.join("modtool.tag")).unwrap();
    assert_eq!(
        tag,
        format!("[ModTool]\r\nFarm Field\r\n\r\nGUIDs used:\r\n{guid}\r\n")
    );
    assert!(app.clone_farm_field(&files, "5", "X").is_err());
}

/// The menu of the installed game counts, not the copy of 2022; an own mod
/// decides before both.
#[test]
fn boost_comes_from_the_own_mod_or_the_installed_game() {
    let dir = tempfile::tempdir().unwrap();
    let write = |file: &str, text: &str| {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let boosted = |guid| is_productivity_boosted(Some(dir.path()), guid);
    let old = "WorkforceMenu/25000087 [WorkforceMenu].xml";
    write(old, "<Factory>1</Factory>");
    assert!(boosted("1"));
    write(
        "_tAll/25000087 [WorkforceMenu].xml",
        "<Factory>2</Factory><Factory>3</Factory>",
    );
    assert_eq!(["1", "2", "3"].map(boosted), [false, true, true]);
    write(
        "_tAll/1400000001 [Mill_MOD].xml",
        "<Factory>1400000001</Factory>",
    );
    write(
        "_tAll/3 [Mine_MOD].xml",
        &format!("Path=\"{}\"", boost_item("3")),
    );
    assert_eq!(["1400000001", "3"].map(boosted), [true, false]);
}

/// A factory of the game's real data, when `MODTOOL_ASSETS_XML` is set.
pub(super) fn real_factory_app(guid: &str) -> Option<BuildingApp> {
    let path = std::env::var_os("MODTOOL_ASSETS_XML").map(PathBuf::from)?;
    let opts = LaunchOptions {
        editor: EditorKind::Factory,
        assets: Some(path),
        guid: Some(guid.to_owned()),
        exit_after_bind: true,
        auto_close_ms: Some(180_000),
        ..Default::default()
    };
    let mut app = BuildingApp::new(opts, BuildingKind::Factory).expect("FactoryApp");
    assert_eq!(app.run_loop(), None);
    assert_eq!(app.test_model().expect("model").guid, guid);
    Some(app)
}

fn exported_xml(app: &mut BuildingApp) -> String {
    app.build_export_bundle().expect("export bundle").output
}

#[test]
fn unchanged_factory_keeps_its_chain() {
    let Some(mut app) = real_factory_app("1010284") else {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
        return;
    };
    let xml = exported_xml(&mut app);
    assert!(
        !xml.contains("<Template>ProductionChain</Template>"),
        "{xml}"
    );
    assert!(
        xml.contains("<ModToolProductionChain>501254</ModToolProductionChain>"),
        "{xml}"
    );
    // A changed input writes the chain again.
    app.test_set_picker_result("1010196");
    app.test_click("$BTTIER1_1");
    let xml = exported_xml(&mut app);
    assert!(
        xml.contains("<Template>ProductionChain</Template>"),
        "{xml}"
    );
    assert!(
        xml.contains("GUID=\"501254\"") || xml.contains("GUID='501254'"),
        "{xml}"
    );
}

#[test]
fn unchanged_multi_chain_factory_keeps_its_menus() {
    for guid in ["1010284", "101252"] {
        let Some(mut app) = real_factory_app(guid) else {
            eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
            return;
        };
        let xml = exported_xml(&mut app);
        assert!(
            !xml.contains("ConstructionCategory/BuildingList"),
            "{guid}: {xml}"
        );
        assert!(!xml.contains("<ModToolMenu>"), "{guid}: {xml}");
    }
    let Some(mut app) = real_factory_app("101252") else {
        return;
    };
    let form = app.test_form();
    assert!(form.listview_count("$LBUILDMENULIST") > 0);
    form.listview_select("$LBUILDMENULIST", 0);
    form.listview_set_cell("$LBUILDMENULIST", 0, 6, "7");
    app.read_form();
    let xml = exported_xml(&mut app);
    assert!(xml.contains("ConstructionCategory/BuildingList"), "{xml}");
    assert!(xml.contains("<ModToolMenu>"), "{xml}");
}

#[test]
fn unchanged_factory_without_chain_writes_no_chain_or_trigger() {
    for guid in ["1010289", "117744"] {
        let Some(mut app) = real_factory_app(guid) else {
            eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
            return;
        };
        let xml = exported_xml(&mut app);
        assert!(
            !xml.contains("<Template>ProductionChain</Template>"),
            "{guid}: {xml}"
        );
        assert!(
            !xml.contains("<Template>Trigger</Template>"),
            "{guid}: {xml}"
        );
        assert!(
            !xml.contains("GUID=\"130248\"") && !xml.contains("GUID='130248'"),
            "{guid}: {xml}"
        );
        assert!(
            xml.contains(&format!(
                "<ModToolProductionChain>{guid}</ModToolProductionChain>"
            )),
            "{guid}: {xml}"
        );
    }
    let Some(mut app) = real_factory_app("1010289") else {
        return;
    };
    app.test_set_picker_result("1010196");
    app.test_click("$BTTIER1_1");
    let xml = exported_xml(&mut app);
    assert!(
        xml.contains("<Template>ProductionChain</Template>"),
        "{xml}"
    );
    assert!(xml.contains("<Building>1010289</Building>"), "{xml}");
    assert!(xml.contains("<Template>Trigger</Template>"), "{xml}");
    let Some(mut app) = real_factory_app("1010289") else {
        return;
    };
    app.test_form().set_checked("$CTRIGGEROBJECT", true);
    app.test_click("$CTRIGGEROBJECT");
    let xml = exported_xml(&mut app);
    assert!(xml.contains("<Template>Trigger</Template>"), "{xml}");
}

/// Original `OUTPUTBUILDMENU` (54533-54612) loops only over the rows that are
/// in the list now; a row the user deleted is simply absent and gets no remove
/// ModOp, so the game keeps it. The port writes a remove ModOp for a row of
/// the game's own baseline that is gone from the list.
#[test]
fn a_deleted_game_menu_row_is_removed_by_saving() {
    let Some(mut app) = real_factory_app("101252") else {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
        return;
    };
    let baseline = app
        .test_model()
        .expect("model")
        .menu_baseline
        .clone()
        .expect("game menu baseline");
    assert_eq!(baseline.rows.len(), 6);
    let before = app.test_form().listview_count("$LBUILDMENULIST");
    assert_eq!(before, baseline.rows.len());
    let deleted = baseline.rows[0].clone();
    assert_eq!(
        (deleted[3].as_str(), deleted[4].as_str()),
        ("112791", "117075")
    );
    app.test_form().listview_select("$LBUILDMENULIST", 0);
    app.test_click("$BTREMOVEBUILDMENU");
    assert_eq!(
        app.test_form().listview_count("$LBUILDMENULIST"),
        before - 1
    );
    let xml = exported_xml(&mut app);
    assert!(
        xml.contains(
            "<ModOp Type=\"remove\" GUID='112791' Path=\"/Values/ConstructionCategory/BuildingList/Item[Building='117075']\" />"
        ),
        "{xml}"
    );
    assert_eq!(xml.matches("Type=\"remove\"").count(), 1, "{xml}");
    assert_eq!(
        xml.matches("ConstructionCategory/BuildingList").count(),
        1,
        "{xml}"
    );
    assert!(!xml.contains("<ModToolMenu>"), "{xml}");
}

/// A menu removal is written only for a row of the game's own baseline that is
/// gone: a row in another place of the list, a clone, an object with an own
/// GUID and a row that was never of the baseline get no remove ModOp.
#[test]
fn a_menu_removal_spares_clones_own_objects_and_moved_rows() {
    let Some(mut app) = real_factory_app("101252") else {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
        return;
    };
    let rows = app
        .test_model()
        .expect("model")
        .menu_baseline
        .clone()
        .expect("game menu baseline")
        .rows;
    assert_eq!(rows.len(), 6);
    // The rows in another order: every baseline row is still there.
    app.model.as_mut().unwrap().build_menu_rows = rows.iter().rev().cloned().collect();
    app.sync_form_from_model();
    let xml = exported_xml(&mut app);
    assert!(!xml.contains("ConstructionCategory/BuildingList"), "{xml}");
    assert!(!xml.contains("<ModToolMenu>"), "{xml}");
    // A clone writes all its rows before the game's chains and removes none.
    {
        let model = app.model.as_mut().unwrap();
        model.cloned = true;
        model.build_menu_rows = rows[1..].to_vec();
        for row in &mut model.build_menu_rows {
            row[1] = "before".to_owned();
            row[5] = "0".to_owned();
        }
    }
    app.sync_form_from_model();
    let xml = exported_xml(&mut app);
    assert!(!xml.contains("Type=\"remove\""), "{xml}");
    assert!(!xml.contains("GUID='112791'"), "{xml}");
    // An own object never removes rows of the game's menus, also not cloned off.
    {
        let model = app.model.as_mut().unwrap();
        model.cloned = false;
        model.guid = "1400000001".to_owned();
        model.build_menu_rows = rows[1..].to_vec();
        for row in &mut model.build_menu_rows {
            row[1] = "before".to_owned();
            row[5] = "0".to_owned();
        }
    }
    app.sync_form_from_model();
    let xml = exported_xml(&mut app);
    assert!(!xml.contains("Type=\"remove\""), "{xml}");
    assert!(!xml.contains("GUID='112791'"), "{xml}");
}

/// Two game menus list the factory's production-chain entry 500100: deleting
/// one row removes only that menu's entry, the other baseline row stays. Menu
/// 25000189 has no row because it lists only the two farms, not 500100.
#[test]
fn deleting_one_of_two_game_menu_rows_removes_only_that_row() {
    let fixture = menu_fixture();
    let assets = fs::read_to_string(&fixture.assets).unwrap();
    let second = "<Asset><Template>ConstructionCategory</Template><Values><Standard><GUID>25000200</GUID><Name>m</Name><IconFilename>data/icon_m.png</IconFilename></Standard><ConstructionCategory><BuildingList><Item><Building>1010262</Building></Item><Item><Building>500100</Building></Item><Item><Building>1010268</Building></Item></BuildingList></ConstructionCategory></Values></Asset>";
    fs::write(
        &fixture.assets,
        assets.replace("</Assets>", &format!("{second}</Assets>")),
    )
    .unwrap();
    let mut app = load_building_app(&fixture, BuildingKind::Factory, "1010304");
    let rows = app
        .test_model()
        .expect("model")
        .menu_baseline
        .clone()
        .expect("game menu baseline")
        .rows;
    assert_eq!(rows.len(), 2);
    let pairs: Vec<(&str, &str)> = rows
        .iter()
        .map(|row| (row[3].as_str(), row[4].as_str()))
        .collect();
    assert_eq!(pairs, [("25000", "500100"), ("25000200", "500100")]);
    app.test_form().listview_select("$LBUILDMENULIST", 0);
    app.test_click("$BTREMOVEBUILDMENU");
    let xml = exported_xml(&mut app);
    assert!(
        xml.contains(
            "<ModOp Type=\"remove\" GUID='25000' Path=\"/Values/ConstructionCategory/BuildingList/Item[Building='500100']\" />"
        ),
        "{xml}"
    );
    assert_eq!(xml.matches("Type=\"remove\"").count(), 1, "{xml}");
    assert!(!xml.contains("25000200"), "{xml}");
    assert!(!xml.contains("<ModToolMenu>"), "{xml}");
}

/// The remove ModOp written for a deleted game menu row is applied with the
/// mod loader of today's game (`Which::Anno1800`) to the real Arctic
/// Technicians menu 112791 of factory 101252: the factory's entry 117075 is
/// gone, its neighbours 112714 and 116029 stay byte for byte in order.
#[test]
fn a_written_menu_removal_takes_the_row_out_of_a_game_file() {
    let Some(mut app) = real_factory_app("101252") else {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
        return;
    };
    let baseline = app
        .test_model()
        .expect("model")
        .menu_baseline
        .clone()
        .expect("game menu baseline");
    assert_eq!(baseline.rows.len(), 6);
    assert_eq!(
        (baseline.rows[0][3].as_str(), baseline.rows[0][4].as_str()),
        ("112791", "117075")
    );
    app.test_form().listview_select("$LBUILDMENULIST", 0);
    app.test_click("$BTREMOVEBUILDMENU");
    let exported = exported_xml(&mut app);
    assert!(
        exported.contains(
            "<ModOp Type=\"remove\" GUID='112791' Path=\"/Values/ConstructionCategory/BuildingList/Item[Building='117075']\" />"
        ),
        "{exported}"
    );
    let removals: Vec<&str> = exported
        .lines()
        .filter(|line| line.contains("ConstructionCategory/BuildingList"))
        .collect();
    assert_eq!(removals.len(), 1, "{exported}");
    let modops = format!("<ModOps>\n{}\n</ModOps>\n", removals.join("\n"));
    let item =
        |guid: &str| format!("<Item>\n          <Building>{guid}</Building>\n        </Item>\n");
    let items = [
        "8528", "112792", "112684", "112678", "117268", "112711", "116034", "112714", "117075",
        "116029", "112690", "117556",
    ];
    let list: String = items.iter().map(|guid| item(guid)).collect();
    let game = format!(
        "<AssetList><Assets><Asset><Template>ConstructionCategory</Template><Values>\
         <Standard><GUID>112791</GUID><Name>arctic construction menu 2 (tier)</Name></Standard>\
         <ConstructionCategory><BuildingList>\n{list}</BuildingList></ConstructionCategory>\
         </Values></Asset></Assets></AssetList>"
    );
    let before = item("112714");
    let after = item("116029");
    let entry = item("117075");
    assert!(game.contains(&format!("{before}{entry}{after}")));
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("menu_removal");
    let at = folder.join("data/config/export/main/asset");
    fs::create_dir_all(&at).unwrap();
    fs::write(
        folder.join("modinfo.json"),
        r#"{"ModID":"menu_removal","Version":"1.0.0"}"#,
    )
    .unwrap();
    fs::write(at.join("assets.xml"), &modops).unwrap();
    let installed = modtool_modloader::applied::installed_in(dir.path()).unwrap();
    let applied = installed
        .applied("data/config/export/main/asset/assets.xml", game.as_bytes())
        .unwrap();
    assert_eq!(applied.told.len(), 1);
    for (title, told) in &applied.told {
        assert!(told.problems.is_empty(), "{title}: {:?}", told.problems);
        assert_eq!(told.unmet, 0, "{title}");
        assert_eq!(told.made, 1, "{title}");
    }
    let text = String::from_utf8(applied.bytes).unwrap();
    assert!(text.contains(&before), "{text}");
    assert!(text.contains(&after), "{text}");
    assert!(!text.contains(&entry), "{text}");
    let document = modtool_core::asset_xml::Document::parse(&text).unwrap();
    let menu = document
        .descendants_named(document.root(), "Asset")
        .find(|asset| {
            document
                .path_text(*asset, &["Values", "Standard", "GUID"])
                .is_some_and(|value| value.trim() == "112791")
        })
        .expect("menu 112791");
    let list = document
        .find_path(menu, &["Values", "ConstructionCategory", "BuildingList"])
        .expect("BuildingList");
    let buildings: Vec<String> = document
        .children_named(list, "Item")
        .filter_map(|item| document.child_text(item, "Building"))
        .map(|text| text.trim().to_owned())
        .collect();
    assert_eq!(
        buildings,
        [
            "8528", "112792", "112684", "112678", "117268", "112711", "116034", "112714", "116029",
            "112690", "117556"
        ]
    );
}

/// A missing editor-files folder does not remove the game baseline; a model
/// built without `BuildingModel::load` (no baseline) still writes its chain.
#[test]
fn a_factory_without_game_baseline_writes_its_chain() {
    let fixture = building_fixture();
    let loaded =
        crate::data::loader::load_assets_file(&fixture.assets, &mut |_| {}).expect("fixture loads");
    let record = loaded.record_of("1010304", false).expect("fixture factory");
    let model = BuildingModel::load(
        &loaded,
        record,
        BuildingKind::Factory,
        None,
        &crate::data::texts::GameTexts::default(),
        Lang::English,
    )
    .expect("factory loads");
    assert!(model.chain_baseline.is_some());
    let document = modtool_core::asset_xml::Document::parse(TEST_FACTORY_ASSET).expect("asset");
    let root = document.root_element().expect("root");
    let manual = BuildingModel::from_xml(&document, root, BuildingKind::Factory);
    assert!(manual.chain_baseline.is_none());
    assert!(manual.writes_production_chain(BuildingKind::Factory));
    let Some(mut app) = real_factory_app("1010289") else {
        return;
    };
    assert!(app.test_model().expect("model").chain_baseline.is_some());
    app.model.as_mut().expect("model").chain_baseline = None;
    let xml = exported_xml(&mut app);
    assert!(
        xml.contains("<Template>ProductionChain</Template>"),
        "{xml}"
    );
    assert!(xml.contains("<Template>Trigger</Template>"), "{xml}");
}
