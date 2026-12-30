//! Heavy real-data validation of the asset-database semantics against the
//! live 5.5 `target/retail-live` extraction: main catalog, templates/properties
//! defaults, TextOverride names, scenario overlays, InheritedIndex, layer
//! precedence and scenario-only `.cfg` / `TextOverride` counts. Run with:
//!
//! ```text
//! cargo test -p modtool-gameindex --release --test real_game_data -- --ignored --nocapture
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use modtool_anno::catalog::asset_definition_nodes;
use modtool_core::asset_xml::{Document, NodeId, NodeKind};
use modtool_gameindex::{
    AssetDatabase, LayerId, StartRule, TextCatalog, TextIdSource, resolve_building_category,
};

const SCENARIOS: [(&str, &str); 4] = [
    (
        "eoy21",
        "data/eoy21/config/game/assets/scenario/config/export/main/asset/assets.xml",
    ),
    (
        "scenario02",
        "data/dlc10/scenario02/config/game/assets/scenario/config/export/main/asset/assets.xml",
    ),
    (
        "scenario03",
        "data/dlc11/scenario03/config/game/assets/scenario/config/export/main/asset/assets.xml",
    ),
    (
        "scenario04",
        "data/dlc12/scenario04/config/game/assets/scenario/config/export/main/asset/assets.xml",
    ),
];

fn retail_root() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/retail-live");
    root.join("data/config/export/main/asset/assets.xml")
        .is_file()
        .then_some(root)
}

fn cfg_refs(doc: &Document, asset: NodeId) -> BTreeSet<String> {
    let Some(values) = doc.child(asset, "Values") else {
        return BTreeSet::new();
    };
    let mut out = BTreeSet::new();
    for node in doc.descendants(values) {
        if doc.node_kind(node) != Some(NodeKind::Element)
            || doc.child_elements(node).next().is_some()
        {
            continue;
        }
        if matches!(doc.name(node), Some("Filename") | Some("FileName"))
            && let Some(text) = doc.text_content(node)
        {
            let text = text.trim();
            if text.contains(".cfg") {
                out.insert(text.to_owned());
            }
        }
    }
    out
}

struct MainFacts {
    cfgs: BTreeSet<String>,
    own_bcn: Option<String>,
}

fn scan_main_facts(doc: &Document) -> BTreeMap<String, MainFacts> {
    let mut facts = BTreeMap::new();
    for asset in asset_definition_nodes(doc) {
        let Some(guid) = doc
            .path_text(asset, &["Values", "Standard", "GUID"])
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
        else {
            continue;
        };
        let own_bcn = doc
            .path_text(asset, &["Values", "Building", "BuildingCategoryName"])
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        facts.insert(
            guid,
            MainFacts {
                cfgs: cfg_refs(doc, asset),
                own_bcn,
            },
        );
    }
    facts
}

struct ScenarioRecord {
    scenario: &'static str,
    guid: Option<String>,
    template: Option<String>,
    base: Option<String>,
    scenario_base: Option<String>,
    deleted_base: Option<String>,
    text_override: Option<u32>,
    cfgs: BTreeSet<String>,
}

fn scan_scenario(path: &Path, scenario: &'static str) -> Vec<ScenarioRecord> {
    let doc = Document::parse_bytes(&fs::read(path).unwrap()).unwrap();
    let mut out = Vec::new();
    for asset in asset_definition_nodes(&doc) {
        let direct = |name: &str| {
            doc.child_text(asset, name)
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        };
        let text_override = doc
            .path_text(asset, &["Values", "Text", "TextOverride"])
            .and_then(|text| text.trim().parse::<u32>().ok())
            .filter(|id| *id != 0);
        out.push(ScenarioRecord {
            scenario,
            guid: doc
                .path_text(asset, &["Values", "Standard", "GUID"])
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty()),
            template: direct("Template"),
            base: direct("BaseAssetGUID"),
            scenario_base: direct("ScenarioBaseAssetGUID"),
            deleted_base: direct("DeletedBaseAssetGUID"),
            text_override,
            cfgs: cfg_refs(&doc, asset),
        });
    }
    out
}

fn asset_has_cfg(
    guid: &str,
    facts: &BTreeMap<String, MainFacts>,
    catalog: &modtool_gameindex::MergedCatalog,
) -> bool {
    let mut current = Some(guid.to_owned());
    let mut seen = BTreeSet::new();
    while let Some(guid) = current {
        if !seen.insert(guid.clone()) {
            break;
        }
        if facts.get(&guid).is_some_and(|fact| !fact.cfgs.is_empty()) {
            return true;
        }
        current = catalog
            .asset(&guid)
            .and_then(|asset| asset.base_guid.clone());
    }
    false
}

#[test]
#[ignore = "heavy: parses the live 289 MB assets.xml, templates/properties, texts_english.xml and 4 scenario overlays"]
fn retail_main_and_scenario_semantics() {
    let Some(root) = retail_root() else {
        eprintln!("skipping real game-data test: target/retail-live not present");
        return;
    };
    let root = root.canonicalize().unwrap_or(root);
    let total = Instant::now();

    // ------------------------------------------------------------------
    // 1. Load main DB, templates, properties and texts.
    // ------------------------------------------------------------------
    let start = Instant::now();
    let mut db = AssetDatabase::load_files(
        root.join("data/config/export/main/asset/assets.xml"),
        root.join("data/config/export/main/asset/templates.xml"),
        root.join("data/config/export/main/asset/properties.xml"),
    )
    .unwrap();
    let load_seconds = start.elapsed().as_secs_f64();
    let start = Instant::now();
    let texts = TextCatalog::load_file(root.join("data/config/gui/texts_english.xml")).unwrap();
    let texts_seconds = start.elapsed().as_secs_f64();
    eprintln!("load main+templates+properties: {load_seconds:.2}s; texts: {texts_seconds:.2}s");

    let catalog = db.catalog();
    let stats = catalog.stats();
    assert_eq!(catalog.len(), 96_102);
    assert_eq!(stats.main_assets, 96_102);
    assert_eq!(stats.final_assets, 96_102);
    assert!(stats.layers.is_empty());
    assert_eq!(stats.main.records, 96_102);
    assert_eq!(stats.main.template_assets, 95_546);
    assert_eq!(stats.main.base_assets, 556);
    assert_eq!(stats.main.assets_added, 96_102);
    assert_eq!(stats.main.assets_removed, 0);
    assert_eq!(stats.main.assets_after, 96_102);
    assert_eq!(stats.main.scenario_base_in_place, 0);
    assert_eq!(stats.main.dropped_missing_base, 0);
    assert_eq!(stats.main.no_start_rule, 0);
    assert_eq!(stats.main.unresolved_templates, 0);
    assert_eq!(stats.duplicate_main_guids, 0);
    assert_eq!(stats.unresolved_main_templates, 0);

    let templates = db.templates();
    assert_eq!(templates.len(), 988);
    assert_eq!(templates.with_properties, 986);
    assert_eq!(templates.with_building_category_name, 66);
    assert_eq!(
        templates.without_properties,
        vec!["Condition".to_owned(), "Closed".to_owned()]
    );
    assert!(templates.duplicate_names.is_empty());
    // Only direct group children are definitions; nested property references
    // such as <Template>CharacterNotification</Template> must not be counted.
    assert!(templates.get("ScenarioInformationInternal").is_some());
    assert!(templates.get("AirshipPlatformCliff").is_some());
    assert_eq!(templates.get("NotADefinition"), None);
    let defaults = db.defaults();
    assert_eq!(defaults.default_values_blocks, 77);
    assert_eq!(defaults.default_value_names, 918);
    assert_eq!(defaults.container_values_blocks, 67);
    assert_eq!(defaults.container_properties, 366);
    assert_eq!(defaults.container_root_entries, 825);
    assert!(defaults.duplicate_default_values.is_empty());
    assert!(defaults.duplicate_container_names.is_empty());
    assert_eq!(texts.len(), 58_682);
    assert!(texts.duplicate_guids.is_empty());
    assert_eq!(texts.malformed_entries, 0);
    eprintln!(
        "main: 96,102 assets (95,546 template + 556 base); templates 988 (986 with Properties, 66 BuildingCategoryName); defaults 77/918 + 67/366; texts {}",
        texts.len()
    );

    // Effective templates and their counts match the reference catalogue.
    let template_counts = catalog.template_counts();
    assert_eq!(template_counts.len(), 645);
    assert_eq!(template_counts.get("Text"), Some(&26_843));
    assert_eq!(template_counts.get("Audio"), Some(&22_600));
    assert_eq!(template_counts.get("AudioText"), Some(&15_464));
    assert_eq!(catalog.assets_by_template("Text").len(), 26_843);
    assert_eq!(
        catalog
            .assets()
            .filter(|a| a.text_override.is_some())
            .count(),
        604,
        "601 own TextOverride values plus 3 inherited through BaseAssetGUID chains"
    );
    assert_eq!(
        catalog
            .assets()
            .filter(|a| a.building_category_name.is_some())
            .count(),
        2_067,
        "effective BCN: own values, template values and inheritance through BaseAssetGUID"
    );

    // ------------------------------------------------------------------
    // 2. TextOverride, names and BuildingCategoryName on real assets.
    // ------------------------------------------------------------------
    type TextCase<'a> = (
        &'a str,
        u32,
        TextIdSource,
        &'a str,
        &'a str,
        Option<u32>,
        Option<&'a str>,
    );
    let text_cases: [TextCase<'_>; 12] = [
        (
            "5187",
            5_188,
            TextIdSource::Override,
            "Square Tower",
            "CDLC09 TowerSquare Big",
            Some(5_753),
            Some("Old Town"),
        ),
        (
            "105538",
            7_995,
            TextIdSource::Override,
            "Paddle Steamer",
            "Paddle Streamer (Trade)_MilestoneReward",
            None,
            None,
        ),
        (
            "1388",
            1_010_305,
            TextIdSource::Override,
            "Iron Mine",
            "mining_colony01_22 (SAOre01)",
            Some(100_000),
            Some("Production"),
        ),
        (
            "25926",
            26_048,
            TextIdSource::Override,
            "Boardwalk",
            "CDLC12 Elevated Path System",
            Some(25_989),
            Some("National Park"),
        ),
        (
            "1010343",
            1_010_343,
            TextIdSource::OwnGuid,
            "Farmer Residence",
            "residence_tier01",
            Some(100_004),
            Some("Residence"),
        ),
        (
            "1010331",
            1_010_331,
            TextIdSource::OwnGuid,
            "Cotton Plantation",
            "agriculture_colony01_03 (Cotton Farm)",
            Some(100_000),
            Some("Production"),
        ),
        (
            "101269",
            101_269,
            TextIdSource::OwnGuid,
            "Cattle Farm",
            "agriculture_colony01_09 (Cattle Farm)",
            Some(100_000),
            Some("Production"),
        ),
        (
            "101290",
            101_290,
            TextIdSource::OwnGuid,
            "Small Trading Post",
            "kontor_main_colony01_01",
            Some(11_151),
            Some("Infrastructure"),
        ),
        (
            "101260",
            101_260,
            TextIdSource::OwnGuid,
            "Lumberjack's Hut",
            "agriculture_colony01_06 (Timber Yard)",
            Some(100_000),
            Some("Production"),
        ),
        (
            "100442",
            100_442,
            TextIdSource::OwnGuid,
            "Battle Cruiser",
            "Battle Cruiser (Military)",
            None,
            None,
        ),
        (
            "101254",
            101_254,
            TextIdSource::OwnGuid,
            "Jornalero Residence",
            "residence_colony01_tier01",
            Some(100_004),
            Some("Residence"),
        ),
        (
            "1010517",
            1_010_517,
            TextIdSource::OwnGuid,
            "Small Trading Post",
            "kontor_main_01",
            Some(11_151),
            Some("Infrastructure"),
        ),
    ];
    for (guid, text_id, source, localized, maker, bcn, label) in text_cases {
        let asset = catalog.asset(guid).unwrap();
        let resolved = db.text_resolution(guid, &texts).unwrap();
        assert_eq!(resolved.text_id, Some(text_id), "{guid}");
        assert_eq!(resolved.source, source, "{guid}");
        assert_eq!(resolved.localized.as_deref(), Some(localized), "{guid}");
        assert_eq!(resolved.maker_name.as_deref(), Some(maker), "{guid}");
        assert_eq!(resolved.display_name.as_deref(), Some(localized), "{guid}");
        assert!(!resolved.text_missing, "{guid}");
        assert_eq!(asset.building_category_name, bcn, "{guid}");
        let category = resolve_building_category(asset, &texts);
        assert_eq!(
            category.as_ref().and_then(|c| c.label.as_deref()),
            label,
            "{guid}"
        );
    }
    // The own-GUID text exists for three assets whose override wins in game.
    assert_eq!(texts.get(105_538), Some("Clipper"));
    assert_eq!(texts.get(1_388), Some("Mineral Mine"));
    assert_eq!(texts.get(25_926), Some("Tree-Top"));
    assert_eq!(texts.get(5_188), Some("Square Tower"));
    assert_eq!(texts.get(5_187), None);
    // Assets without a Text property / text entry fall back to the maker's name.
    let missing_text = catalog
        .assets()
        .find(|asset| {
            db.text_resolution(&asset.guid, &texts)
                .unwrap()
                .text_missing
        })
        .unwrap();
    let resolved = db.text_resolution(&missing_text.guid, &texts).unwrap();
    assert_eq!(resolved.localized, None);
    assert_eq!(resolved.display_name, resolved.maker_name);

    // Effective values (Defaults + template + own) for a farm, a factory and
    // products/ships. Template BCN and defaults resolve without being stored
    // on the asset itself.
    let eff = db.effective_values("1010343").unwrap().unwrap();
    assert_eq!(eff.effective_template, "ResidenceBuilding");
    assert_eq!(
        eff.value(&["Building", "BuildingCategoryName"]),
        Some("100004")
    );
    assert_eq!(eff.value(&["Building", "BuildingType"]), Some("Residence"));
    assert_eq!(
        eff.value(&["Building", "AssociatedRegions"]),
        Some("Moderate")
    );
    assert_eq!(eff.value(&["Building", "Destructable"]), Some("1"));
    assert_eq!(eff.value(&["Building", "Movable"]), Some("1"));
    assert_eq!(eff.value(&["Text", "TextOverride"]), Some("0"));
    assert_eq!(eff.text_id(), Some(1_010_343));
    assert_eq!(
        eff.localized_name(&texts).as_deref(),
        Some("Farmer Residence")
    );
    assert_eq!(
        eff.building_category_label(&texts).as_deref(),
        Some("Residence")
    );
    assert_eq!(eff.value(&["Standard", "GUID"]), Some("1010343"));
    let eff = db.effective_values("101290").unwrap().unwrap();
    assert_eq!(eff.effective_template, "HarborWarehouse7");
    assert_eq!(
        eff.value(&["Building", "BuildingCategoryName"]),
        Some("11151")
    );
    assert_eq!(
        eff.value(&["Building", "SnapRadius"]),
        Some("10"),
        "inherited from base 1010517"
    );
    assert_eq!(
        eff.building_category_label(&texts).as_deref(),
        Some("Infrastructure")
    );
    assert_eq!(eff.value(&["Standard", "GUID"]), Some("101290"));
    let eff = db.effective_values("101260").unwrap().unwrap();
    assert_eq!(eff.effective_template, "FreeAreaBuilding");
    assert_eq!(
        eff.value(&["Building", "BuildingCategoryName"]),
        Some("100000")
    );
    assert_eq!(
        eff.localized_name(&texts).as_deref(),
        Some("Lumberjack's Hut")
    );
    // A product: 1010196 (Timber). BCN comes from DefaultValues/Building? No:
    // products have no Building; Text is the own GUID.
    let eff = db.effective_values("1010196").unwrap().unwrap();
    assert_eq!(eff.effective_template, "Product");
    assert_eq!(eff.building_category_name(), None);
    assert_eq!(eff.localized_name(&texts).as_deref(), Some("Timber"));
    // A ship: Battle Cruiser, template WarShip, own text id.
    let eff = db.effective_values("100442").unwrap().unwrap();
    assert_eq!(eff.effective_template, "WarShip");
    assert_eq!(
        eff.localized_name(&texts).as_deref(),
        Some("Battle Cruiser")
    );

    // Templates carry the editor category; 535 main assets inherit it without
    // repeating the value in their own Values, and 66 templates define it.
    let cat = resolve_building_category(catalog.asset("1010343").unwrap(), &texts).unwrap();
    assert_eq!((cat.id, cat.label.as_deref()), (100_004, Some("Residence")));
    assert_eq!(
        templates.building_category_name("FactoryBuilding7"),
        Some("100000")
    );
    assert_eq!(
        templates.building_category_name("CultureModule"),
        Some("100005")
    );
    assert_eq!(
        templates.building_category_name("ResidenceBuilding"),
        Some("100004")
    );
    assert_eq!(
        templates
            .group_path("FactoryBuilding7")
            .map(|path| path.join("/")),
        Some("Economy/Factories".to_owned())
    );
    assert_eq!(
        templates
            .group_path("ResidenceBuilding")
            .map(|path| path.join("/")),
        Some("Economy".to_owned())
    );

    // ------------------------------------------------------------------
    // 3. Main-file cfg counts and scenario-only cfg / TextOverride counts.
    // ------------------------------------------------------------------
    let start = Instant::now();
    let facts = scan_main_facts(db.main_document());
    assert_eq!(facts.len(), 96_102);
    let main_cfgs: BTreeSet<String> = facts
        .values()
        .flat_map(|fact| fact.cfgs.iter().cloned())
        .collect();
    eprintln!(
        "main cfg refs: {} in {} assets; scan {:.2}s",
        main_cfgs.len(),
        facts.values().filter(|f| !f.cfgs.is_empty()).count(),
        start.elapsed().as_secs_f64()
    );
    let catalog = db.catalog();
    let cfg_assets: Vec<&str> = catalog
        .assets()
        .filter(|asset| asset_has_cfg(&asset.guid, &facts, catalog))
        .map(|asset| asset.guid.as_str())
        .collect();
    assert_eq!(cfg_assets.len(), 5_130);
    let cfg_missing_text = cfg_assets
        .iter()
        .filter(|guid| {
            let asset = catalog.asset(guid).unwrap();
            let text_id = asset.text_override.or_else(|| guid.parse::<u32>().ok());
            text_id.is_none_or(|id| texts.get(id).is_none())
        })
        .count();
    assert_eq!(
        cfg_missing_text, 1_642,
        "assets naming a .cfg themselves or by base that have no text in game"
    );
    let all_missing_text = catalog
        .assets()
        .filter(|asset| {
            let text_id = asset
                .text_override
                .or_else(|| asset.guid.parse::<u32>().ok());
            text_id.is_none_or(|id| texts.get(id).is_none())
        })
        .count();
    assert_eq!(all_missing_text, 37_798);
    let template_only_bcn = catalog
        .assets()
        .filter(|asset| {
            facts
                .get(&asset.guid)
                .is_some_and(|fact| fact.own_bcn.is_none())
                && templates.building_category_name(&asset.template).is_some()
        })
        .count();
    assert_eq!(
        template_only_bcn, 535,
        "main assets whose effective template supplies BuildingCategoryName over DefaultValues' 0"
    );
    eprintln!(
        "main cfg assets {}/{} (reference 5,142 uses a narrower cfg definition); cfg assets without text in game: {} (reference 1,642); template-only BCN: {}; all assets without text: {}",
        cfg_assets.len(),
        catalog.len(),
        cfg_missing_text,
        template_only_bcn,
        all_missing_text
    );

    // Scenario-only .cfg files, records naming them and their TextOverride count.
    let mut scenario_records: Vec<ScenarioRecord> = Vec::new();
    for (name, relative) in SCENARIOS {
        scenario_records.extend(scan_scenario(&root.join(relative), name));
    }
    let scenario_cfg_files: BTreeSet<String> = scenario_records
        .iter()
        .flat_map(|record| record.cfgs.difference(&main_cfgs).cloned())
        .collect();
    assert_eq!(scenario_cfg_files.len(), 59);
    let naming: Vec<&ScenarioRecord> = scenario_records
        .iter()
        .filter(|record| record.cfgs.iter().any(|cfg| !main_cfgs.contains(cfg)))
        .collect();
    assert_eq!(naming.len(), 27);
    let mut per_scenario: BTreeMap<&str, usize> = BTreeMap::new();
    for record in &naming {
        *per_scenario.entry(record.scenario).or_default() += 1;
    }
    assert_eq!(
        per_scenario.len(),
        2,
        "only eoy21 and scenario02 name scenario-only cfgs"
    );
    assert_eq!(per_scenario.get("eoy21"), Some(&4));
    assert_eq!(per_scenario.get("scenario02"), Some(&23));
    assert!(!per_scenario.contains_key("scenario03"));
    assert!(!per_scenario.contains_key("scenario04"));
    let with_override: Vec<&&ScenarioRecord> = naming
        .iter()
        .filter(|record| record.text_override.is_some())
        .collect();
    assert_eq!(with_override.len(), 6);
    assert_eq!(
        with_override
            .iter()
            .filter(|record| record.scenario == "eoy21")
            .count(),
        2
    );
    assert_eq!(
        with_override
            .iter()
            .filter(|record| record.scenario == "scenario02")
            .count(),
        4
    );
    // The 27 naming records: 24 ScenarioBaseAssetGUID overlays (23 scenario02
    // + eoy21's 1010308), 1 new Template asset (780) and 2 new BaseAssetGUID
    // assets (24570, 948) in eoy21; 3 of them install new GUIDs.
    let naming_templates = naming
        .iter()
        .filter(|record| record.template.is_some())
        .count();
    let naming_base = naming.iter().filter(|record| record.base.is_some()).count();
    let naming_overlays = naming
        .iter()
        .filter(|record| record.scenario_base.is_some())
        .count();
    assert_eq!(naming_templates, 1);
    assert_eq!(naming_base, 2);
    assert_eq!(naming_overlays, 24);
    assert!(naming.iter().all(|record| record.deleted_base.is_none()));
    let main_guids: BTreeSet<&str> = catalog.assets().map(|asset| asset.guid.as_str()).collect();
    let naming_new_guids = naming
        .iter()
        .filter(|record| {
            record
                .guid
                .as_deref()
                .is_some_and(|guid| !main_guids.contains(guid))
        })
        .count();
    assert_eq!(naming_new_guids, 3);
    let goat = naming
        .iter()
        .find(|record| record.text_override == Some(114_456))
        .unwrap();
    assert_eq!(goat.scenario, "scenario02");
    assert_eq!(goat.scenario_base.as_deref(), Some("101269"));
    assert!(goat.guid.is_none());
    assert_eq!(texts.get(114_456), Some("Goat Farm"));
    assert_eq!(texts.get(114_448), Some("Linseed Farm"));
    eprintln!(
        "scenario-only cfgs: 59 files; 27 records name them (eoy21 4, scenario02 23), 6 carry a TextOverride (eoy21 2, scenario02 4)"
    );

    // ------------------------------------------------------------------
    // 4. Per-scenario catalogs (the four packs are alternatives).
    // ------------------------------------------------------------------
    let eoy21 = root.join(SCENARIOS[0].1);
    let scenario02 = root.join(SCENARIOS[1].1);
    let scenario03 = root.join(SCENARIOS[2].1);
    let scenario04 = root.join(SCENARIOS[3].1);

    // --- eoy21 alone ---------------------------------------------------
    let start = Instant::now();
    db.add_scenario_file("eoy21", &eoy21).unwrap();
    let eoy21_add = start.elapsed().as_secs_f64();
    let catalog = db.catalog();
    let layer = catalog.stats().layers.last().unwrap();
    assert_eq!(catalog.len(), 96_043);
    assert_eq!(layer.records, 449);
    assert_eq!(layer.template_assets, 40);
    assert_eq!(layer.base_assets, 16);
    assert_eq!(layer.scenario_base_in_place, 276);
    assert_eq!(layer.scenario_base_renamed, 2);
    assert_eq!(layer.deleted_bases, 115);
    assert_eq!(layer.dropped_missing_base, 0);
    assert_eq!(layer.assets_added, 58);
    assert_eq!(layer.assets_removed, 117);
    assert_eq!(layer.assets_after, 96_043);
    assert!(!catalog.contains("24657"));
    assert!(catalog.contains("24189"));
    assert!(!catalog.contains("24652"));
    assert!(catalog.contains("24304"));
    assert!(catalog.contains("24305"));
    assert!(!catalog.contains("400059"), "DeletedBaseAssetGUID 400059");
    assert!(!catalog.contains("400060"));
    assert_eq!(layer.added_guids.len(), 58);
    assert_eq!(layer.removed_guids.len(), 117);

    // 24657 (Forester) is replaced by 24189 (Forestation) in the pack: the
    // base GUID disappears and the copy is overlaid, including InheritedIndex.
    let asset = catalog.asset("24189").unwrap();
    assert_eq!(asset.template, "FreeAreaBuilding_BuildPermit");
    assert_eq!(asset.own_template, None);
    assert_eq!(asset.base_guid.as_deref(), Some("24657"));
    assert_eq!(asset.root_guid.as_deref(), Some("24657"));
    assert_eq!(asset.start_rule, StartRule::ScenarioBase);
    assert_eq!(asset.layer, LayerId::Scenario("eoy21".into()));
    assert_eq!(
        asset.name.as_deref(),
        Some("agriculture_colony01_13 (Forestation)")
    );
    assert_eq!(asset.text_override, Some(995));
    assert_eq!(asset.building_category_name, Some(100_000));
    let resolved = db.text_resolution("24189", &texts).unwrap();
    assert_eq!(resolved.source, TextIdSource::Override);
    assert_eq!(resolved.localized.as_deref(), Some("Forester's Hut"));
    assert_eq!(resolved.display_name.as_deref(), Some("Forester's Hut"));
    let eff = db.effective_values("24189").unwrap().unwrap();
    assert_eq!(eff.value(&["Standard", "GUID"]), Some("24189"));
    assert_eq!(
        eff.value(&["Standard", "Name"]),
        Some("agriculture_colony01_13 (Forestation)")
    );
    assert_eq!(
        eff.localized_name(&texts).as_deref(),
        Some("Forester's Hut")
    );
    assert_eq!(
        eff.building_category_label(&texts).as_deref(),
        Some("Production")
    );
    // Fields of base 24657 that the overlay does not mention survive.
    assert_eq!(eff.value(&["Building", "SkipUnlockMessage"]), Some("1"));
    assert_eq!(
        eff.value(&["Building", "BuildModeRandomRotation"]),
        Some("90")
    );
    assert_eq!(
        eff.value(&["Building", "AssociatedRegions"]),
        Some("Colony01")
    );
    // Overlay values.
    assert_eq!(
        eff.value(&["Object", "Variations", "Item", "Filename"]),
        Some("data/eoy21/graphics/buildings/production/forestation/forestation_colony01_01.cfg")
    );
    let costs = eff.items(&["Cost", "Costs"]);
    assert_eq!(
        costs.len(),
        6,
        "InheritedIndex 0..5 keeps the base's six costs"
    );
    assert_eq!(costs[0].child_text("Ingredient"), Some("1010017"));
    assert_eq!(costs[0].child_text("Amount"), Some("1000"));
    assert_eq!(costs[1].child_text("Ingredient"), Some("1010196"));
    assert_eq!(costs[5].child_text("Ingredient"), Some("1010202"));
    assert_eq!(eff.value(&["Text", "TextOverride"]), Some("995"));
    assert_eq!(
        eff.items(&["Selection", "OnSelection", "Values", "ActionList"])
            .len(),
        0
    );

    let asset = catalog.asset("24304").unwrap();
    assert_eq!(asset.base_guid.as_deref(), Some("24652"));
    assert_eq!(asset.template, "FactoryBuilding7_BuildPermit");
    assert_eq!(asset.name.as_deref(), Some("coastal_02 (Water Purifier)"));
    assert_eq!(asset.text_override, Some(994));
    let resolved = db.text_resolution("24304", &texts).unwrap();
    assert_eq!(resolved.localized.as_deref(), Some("Water Purifier"));
    let eff = db.effective_values("24304").unwrap().unwrap();
    assert_eq!(
        eff.value(&["Building", "TerrainType"]),
        Some("Water_Including_Coast"),
        "inherited from 24652"
    );
    assert_eq!(
        eff.value(&["Building", "AssociatedRegions"]),
        Some("Colony01")
    );

    // 24305 is a new BaseAssetGUID asset in the pack; its text comes from the
    // override even though it carries an inline LocaText source string.
    let asset = catalog.asset("24305").unwrap();
    assert_eq!(asset.start_rule, StartRule::BaseAsset);
    assert_eq!(asset.template, "Product");
    assert_eq!(asset.base_guid.as_deref(), Some("24187"));
    assert_eq!(asset.root_guid.as_deref(), Some("24187"));
    assert_eq!(asset.layer, LayerId::Scenario("eoy21".into()));
    assert_eq!(asset.name.as_deref(), Some("FakeProductPureWater"));
    assert_eq!(asset.text_override, Some(138_788));
    let resolved = db.text_resolution("24305", &texts).unwrap();
    assert_eq!(resolved.localized.as_deref(), Some("Water"));
    let eff = db.effective_values("24305").unwrap().unwrap();
    assert_eq!(eff.value(&["Standard", "GUID"]), Some("24305"));
    assert_eq!(
        eff.value(&["Standard", "Name"]),
        Some("FakeProductPureWater")
    );
    assert_eq!(eff.value(&["Text", "TextOverride"]), Some("138788"));
    assert_eq!(
        eff.value(&["Text", "LocaText", "English", "Text"]),
        Some("Purified Water")
    );

    // New Template asset in the scenario pack.
    let asset = catalog.asset("772").unwrap();
    assert_eq!(asset.start_rule, StartRule::Template);
    assert_eq!(asset.template, "HeavyFreeAreaBuilding");
    assert_eq!(asset.own_template.as_deref(), Some("HeavyFreeAreaBuilding"));
    assert_eq!(asset.base_guid, None);
    assert_eq!(asset.root_guid, None);
    assert_eq!(asset.layer, LayerId::Scenario("eoy21".into()));
    assert_eq!(asset.text_override, Some(1_010_298));
    assert_eq!(asset.building_category_name, Some(100_000));
    let resolved = db.text_resolution("772", &texts).unwrap();
    assert_eq!(resolved.localized.as_deref(), Some("Charcoal Kiln"));
    let eff = db.effective_values("772").unwrap().unwrap();
    assert_eq!(eff.effective_template, "HeavyFreeAreaBuilding");
    assert_eq!(
        eff.value(&["Building", "BuildingCategoryName"]),
        Some("100000")
    );
    assert_eq!(
        eff.value(&["Building", "BuildModeRandomRotation"]),
        Some("90")
    );
    // 790: scenario-only template asset with no text entry; maker name fallback.
    let asset = catalog.asset("790").unwrap();
    assert_eq!(asset.start_rule, StartRule::Template);
    assert_eq!(asset.template, "ScenarioInformationInternal");
    assert_eq!(asset.root_guid, None);
    assert_eq!(asset.name.as_deref(), Some("GGJ - Internal"));
    let resolved = db.text_resolution("790", &texts).unwrap();
    assert_eq!(resolved.text_id, Some(790));
    assert!(resolved.text_missing);
    assert_eq!(resolved.display_name.as_deref(), Some("GGJ - Internal"));
    eprintln!("eoy21: 96,102 -> 96,043 assets; add {eoy21_add:.2}s");

    // --- scenario02 alone ----------------------------------------------
    db.clear_scenarios();
    let start = Instant::now();
    db.add_scenario_file("scenario02", &scenario02).unwrap();
    let scenario02_add = start.elapsed().as_secs_f64();
    let catalog = db.catalog();
    let layer = catalog.stats().layers.last().unwrap();
    assert_eq!(catalog.len(), 96_104);
    assert_eq!(layer.records, 359);
    assert_eq!(layer.template_assets, 17);
    assert_eq!(layer.base_assets, 0);
    assert_eq!(layer.scenario_base_in_place, 327);
    assert_eq!(layer.scenario_base_renamed, 0);
    assert_eq!(layer.deleted_bases, 15);
    assert_eq!(layer.dropped_missing_base, 0);
    assert_eq!(layer.assets_added, 17);
    assert_eq!(layer.assets_removed, 15);
    assert_eq!(layer.assets_after, 96_104);

    // 101269 Cattle Farm -> Goat Farm in this pack only.
    let asset = catalog.asset("101269").unwrap();
    assert_eq!(asset.layer, LayerId::Scenario("scenario02".into()));
    assert_eq!(asset.start_rule, StartRule::ScenarioBase);
    assert_eq!(asset.base_guid.as_deref(), Some("101269"));
    assert_eq!(asset.root_guid.as_deref(), Some("101269"));
    assert_eq!(asset.template, "FarmBuilding_Electrifiable");
    assert_eq!(
        asset.name.as_deref(),
        Some("agriculture_colony01_09 (Cattle Farm)")
    );
    assert_eq!(asset.text_override, Some(114_456));
    assert_eq!(asset.building_category_name, Some(100_000));
    let resolved = db.text_resolution("101269", &texts).unwrap();
    assert_eq!(resolved.localized.as_deref(), Some("Goat Farm"));
    assert_eq!(
        resolved.maker_name.as_deref(),
        Some("agriculture_colony01_09 (Cattle Farm)")
    );
    let eff = db.effective_values("101269").unwrap().unwrap();
    assert_eq!(eff.value(&["Standard", "GUID"]), Some("101269"));
    assert_eq!(
        eff.value(&["Standard", "Name"]),
        Some("agriculture_colony01_09 (Cattle Farm)")
    );
    assert_eq!(
        eff.value(&["Standard", "IconFilename"]),
        Some("data/ui/2kimages/main/3dicons/animals/icon_goat.png")
    );
    assert_eq!(
        eff.value(&["Building", "AssociatedRegions"]),
        Some("Africa")
    );
    assert_eq!(
        eff.value(&["Building", "BuildModeRandomRotation"]),
        Some("180"),
        "inherited from base"
    );
    assert_eq!(
        eff.value(&["Object", "Variations", "Item", "Filename"]),
        Some(
            "data/dlc10/scenario02/graphics/buildings/production/dlc10_scenario02_goat_farm/goat_farm.cfg"
        )
    );
    assert_eq!(eff.items(&["Object", "Variations"]).len(), 1);
    assert_eq!(eff.value(&["Text", "TextOverride"]), Some("114456"));
    assert_eq!(
        eff.value(&["Text", "LocaText", "English", "Text"]),
        Some("Cattle Farm")
    );
    let costs = eff.items(&["Cost", "Costs"]);
    assert_eq!(costs.len(), 6);
    assert_eq!(
        costs[0].child_text("Ingredient"),
        Some("1010017"),
        "InheritedIndex 0 keeps Ingredient"
    );
    assert_eq!(costs[0].child_text("Amount"), Some("200"));
    assert_eq!(costs[1].child_text("Ingredient"), Some("1010196"));
    assert_eq!(
        costs[1].child_text("Amount"),
        Some("6"),
        "no Amount in overlay keeps inherited 6"
    );
    assert_eq!(costs[2].child_text("Ingredient"), Some("1010205"));
    assert_eq!(costs[5].child_text("Ingredient"), Some("1010202"));
    assert_eq!(eff.localized_name(&texts).as_deref(), Some("Goat Farm"));
    assert_eq!(
        eff.building_category_label(&texts).as_deref(),
        Some("Production")
    );

    // 1010331 Cotton Farm -> Linseed Farm; its cfg points at the coconut tree planter.
    let asset = catalog.asset("1010331").unwrap();
    assert_eq!(asset.text_override, Some(114_448));
    let resolved = db.text_resolution("1010331", &texts).unwrap();
    assert_eq!(resolved.localized.as_deref(), Some("Linseed Farm"));
    let eff = db.effective_values("1010331").unwrap().unwrap();
    assert_eq!(
        eff.value(&["Object", "Variations", "Item", "Filename"]),
        Some("data/dlc08/graphics/buildings/production/tree_planter/tree_planter_coconut.cfg")
    );
    let costs = eff.items(&["Cost", "Costs"]);
    assert_eq!(costs.len(), 6);
    assert_eq!(costs[0].child_text("Ingredient"), Some("1010017"));
    assert_eq!(costs[0].child_text("Amount"), Some("500"));
    assert_eq!(costs[1].child_text("Amount"), Some("6"));
    let eff = db.effective_values("1010331").unwrap().unwrap();
    assert_eq!(eff.localized_name(&texts).as_deref(), Some("Linseed Farm"));

    // InheritedIndex through two nested lists: the StartShips overlay.
    let eff = db.effective_values("2002450").unwrap().unwrap();
    let one_ship = eff
        .at(&["DifficultySettings", "StartShips", "OneShip"])
        .unwrap();
    assert_eq!(one_ship.child_text("ValueName"), Some("11074"));
    let ships = one_ship
        .element("Ships")
        .unwrap()
        .items()
        .collect::<Vec<_>>();
    assert_eq!(ships.len(), 1, "list tag present -> inherited list cleared");
    assert_eq!(ships[0].child_text("Ship"), Some("24817"));
    let load = ships[0]
        .element("ShipLoad")
        .unwrap()
        .items()
        .collect::<Vec<_>>();
    assert_eq!(load.len(), 2, "ShipLoad list replaced by two items");
    // Item 0: IX0 copies base (Product 1010196, Amount 50), own Amount 100.
    assert_eq!(load[0].child_text("Product"), Some("1010196"));
    assert_eq!(load[0].child_text("Amount"), Some("100"));
    // Item 1: IX1 copies base (Product 1010218, Amount 10), own Product/Amount.
    assert_eq!(load[1].child_text("Product"), Some("1010205"));
    assert_eq!(load[1].child_text("Amount"), Some("50"));
    assert!(
        eff.at(&["DifficultySettings", "StartShips", "TradeFleet"])
            .is_some()
    );
    assert_eq!(
        eff.items(&[
            "DifficultySettings",
            "StartShips",
            "OneShip",
            "Ships",
            "Item",
            "ShipLoad"
        ])
        .len(),
        2
    );
    eprintln!("scenario02: 96,102 -> 96,104 assets; add {scenario02_add:.2}s");

    // --- scenario03 alone ----------------------------------------------
    db.clear_scenarios();
    let start = Instant::now();
    db.add_scenario_file("scenario03", &scenario03).unwrap();
    let scenario03_add = start.elapsed().as_secs_f64();
    let catalog = db.catalog();
    let layer = catalog.stats().layers.last().unwrap();
    assert_eq!(catalog.len(), 96_115);
    assert_eq!(layer.records, 359);
    assert_eq!(layer.template_assets, 11);
    assert_eq!(layer.base_assets, 3);
    assert_eq!(layer.scenario_base_in_place, 343);
    assert_eq!(layer.scenario_base_renamed, 0);
    assert_eq!(layer.deleted_bases, 1);
    assert_eq!(layer.dropped_missing_base, 1);
    assert_eq!(layer.dropped_missing_base_guids, vec!["2281"]);
    assert_eq!(layer.assets_added, 14);
    assert_eq!(layer.assets_removed, 1);
    assert_eq!(layer.assets_after, 96_115);
    assert!(
        !catalog.contains("2281"),
        "dangling ScenarioBaseAssetGUID 2281 is dropped"
    );
    assert!(!catalog.contains("24945"), "DeletedBaseAssetGUID 24945");
    let asset = catalog.asset("2654").unwrap();
    assert_eq!(asset.start_rule, StartRule::Template);
    assert_eq!(asset.template, "AirshipPlatformCliff");
    assert_eq!(asset.root_guid, None);
    assert_eq!(asset.text_override, Some(103_738));
    assert_eq!(asset.building_category_name, Some(11_151));
    let resolved = db.text_resolution("2654", &texts).unwrap();
    assert_eq!(resolved.localized.as_deref(), Some("Airship Platform"));
    assert_eq!(
        resolve_building_category(asset, &texts)
            .unwrap()
            .label
            .as_deref(),
        Some("Infrastructure")
    );
    let asset = catalog.asset("2615").unwrap();
    assert_eq!(asset.start_rule, StartRule::BaseAsset);
    assert_eq!(asset.base_guid.as_deref(), Some("2006"));
    assert_eq!(asset.root_guid.as_deref(), Some("2006"));
    assert_eq!(
        asset.name.as_deref(),
        Some("intermediate colony01 Scenario03 Tier 1")
    );
    assert_eq!(asset.template, catalog.asset("2006").unwrap().template);
    assert_eq!(
        catalog.asset("2965").unwrap().base_guid.as_deref(),
        Some("2006")
    );
    let asset = catalog.asset("140786").unwrap();
    assert_eq!(asset.layer, LayerId::Scenario("scenario03".into()));
    assert_eq!(asset.start_rule, StartRule::ScenarioBase);
    let eff = db.effective_values("140786").unwrap().unwrap();
    assert_eq!(
        eff.value(&["RandomIsland", "FilePath"]),
        Some("data/dlc11/scenario03/sessions/islands/pool/scenario03_d_01/scenario03_d_01.a7m")
    );
    eprintln!("scenario03: 96,102 -> 96,115 assets; add {scenario03_add:.2}s");

    // --- scenario04 alone ----------------------------------------------
    db.clear_scenarios();
    let start = Instant::now();
    db.add_scenario_file("scenario04", &scenario04).unwrap();
    let scenario04_add = start.elapsed().as_secs_f64();
    let catalog = db.catalog();
    let layer = catalog.stats().layers.last().unwrap();
    assert_eq!(catalog.len(), 96_104);
    assert_eq!(layer.records, 379);
    assert_eq!(layer.template_assets, 2);
    assert_eq!(layer.base_assets, 0);
    assert_eq!(layer.scenario_base_in_place, 377);
    assert_eq!(layer.scenario_base_renamed, 0);
    assert_eq!(layer.deleted_bases, 0);
    assert_eq!(layer.dropped_missing_base, 0);
    assert_eq!(layer.assets_added, 2);
    assert_eq!(layer.assets_removed, 0);
    assert_eq!(layer.assets_after, 96_104);
    assert_eq!(
        catalog.asset("5885").unwrap().template,
        "ScenarioInformationInternal"
    );
    assert_eq!(catalog.asset("7142").unwrap().template, "AssetPool");
    assert_eq!(
        catalog.asset("7142").unwrap().layer,
        LayerId::Scenario("scenario04".into())
    );
    assert_eq!(
        catalog.asset("7142").unwrap().start_rule,
        StartRule::Template
    );
    eprintln!("scenario04: 96,102 -> 96,104 assets; add {scenario04_add:.2}s");

    // --- stacked layers (inferred precedence; the packs are alternatives) ---
    db.clear_scenarios();
    for (name, relative) in SCENARIOS {
        db.add_scenario_file(name, root.join(relative)).unwrap();
    }
    let stats = db.catalog().stats();
    assert_eq!(stats.layers.len(), 4);
    assert_eq!(
        db.layer_names().collect::<Vec<_>>(),
        vec!["eoy21", "scenario02", "scenario03", "scenario04"]
    );
    let after: Vec<usize> = stats
        .layers
        .iter()
        .map(|layer| layer.assets_after)
        .collect();
    assert_eq!(after, vec![96_043, 96_049, 96_062, 96_064]);
    assert_eq!(db.catalog().len(), 96_064);
    assert_eq!(
        stats.layers[1].dropped_missing_base_guids,
        vec!["692", "693", "695", "635"]
    );
    assert_eq!(stats.layers[1].deleted_bases, 11);
    assert_eq!(
        stats.layers[2].dropped_missing_base_guids,
        vec!["692", "693", "695", "635", "2281", "25056"]
    );
    assert_eq!(stats.layers[2].assets_after, 96_062);
    assert_eq!(
        stats.layers[3].dropped_missing_base_guids,
        vec!["635", "25060"]
    );
    assert_eq!(stats.layers[3].assets_after, 96_064);
    eprintln!(
        "stacked eoy21->scenario02->scenario03->scenario04 (inferred precedence): {:?} assets, dropped bases per layer: {:?}",
        after,
        stats
            .layers
            .iter()
            .map(|l| l.dropped_missing_base_guids.clone())
            .collect::<Vec<_>>()
    );

    // Main stays unchanged without overlays (fresh database check).
    db.clear_scenarios();
    assert_eq!(db.catalog().len(), 96_102);
    assert_eq!(db.catalog().stats().main.assets_after, 96_102);
    assert_eq!(
        db.effective_values("101269")
            .unwrap()
            .unwrap()
            .text_override(),
        None
    );
    assert_eq!(
        db.effective_values("101269")
            .unwrap()
            .unwrap()
            .localized_name(&texts)
            .as_deref(),
        Some("Cattle Farm")
    );

    eprintln!(
        "total real game-data validation: {:.2}s",
        total.elapsed().as_secs_f64()
    );
}
