//! English tests for the AutoIt icon library / object scan / DDS→PNG backend.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_features::icons::{
    AssetLookups, IconCategory, IconCopyMode, IconLibrary, IconLibraryError, IconLibraryLookups,
    IconScanLayout, IconScanReport, ScanListSource, TEMPLATES_FACTORIES, TEMPLATES_FARMS,
    TEMPLATES_ITEMS, TEMPLATES_PRODUCTS, TEMPLATES_PUBLIC, TEMPLATES_VEHICLES,
    blend_icon_over_base_files, blend_icon_rgba, generate_icon_library,
    generate_icon_library_with_progress, icon_category, icon_copy, mod_get_template, object_saved,
    safe_icon_relative, sanitize_component, scan_object_io, topng,
};
use modtool_features::modmanager::CompatibilityList;
use modtool_features::translation::{GameTextDictionary, GuiTranslations};
use modtool_formats::dds::decode_dds_png;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn modtool_root() -> PathBuf {
    manifest_dir().join("../../ModTool_5.5/ModTool")
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

fn touch(path: &Path) {
    write_file(path, b"icon-bytes");
}

fn wrapper_xml(template: &str, guid: &str) -> String {
    format!(
        "<ModOps><ModOp GUID=\"1\" Type=\"Replace\" Path=\"/\"><Asset><Template>{template}</Template><Values><Standard><GUID>{guid}</GUID></Standard></Values></Asset></ModOp></ModOps>"
    )
}

#[test]
fn add_icon_and_icon_for_id_follow_autoit_semantics() {
    let temp = tempfile::tempdir().unwrap();
    let a = temp.path().join("a.png");
    let b = temp.path().join("b.png");
    let missing = temp.path().join("missing.png");
    touch(&a);
    touch(&b);

    let mut library = IconLibrary::new();
    assert_eq!(library.free_area_types(), ["1", "-"]);
    assert!(library.icons_is_empty());

    assert!(library.add_icon("100", &a));
    assert_eq!(library.icon_path("100"), Some(a.as_path()));
    assert_eq!(library.icon_for_id(" 1 0 0 "), a.to_string_lossy());
    assert_eq!(library.icon_for_id("999"), "999");
    assert_eq!(library.icon_for_id(" 9 9\t"), "99");
    assert!(library.contains_icon("100"));

    // ADDICON removes the old entry before testing FileExists.
    assert!(!library.add_icon("100", &missing));
    assert!(!library.contains_icon("100"));
    assert_eq!(library.icon_for_id("100"), "100");

    // Re-adding moves the key to the end (Remove + Add).
    assert!(library.add_icon("200", &b));
    assert!(library.add_icon("100", &a));
    let keys: Vec<&str> = library.icons().map(|(key, _)| key).collect();
    assert_eq!(keys, ["200", "100"]);
    assert_eq!(library.icons_len(), 2);
    assert_eq!(library.remove_icon("200"), Some(b));
    assert_eq!(library.remove_icon("200"), None);
}

#[test]
fn template_tables_and_sanitizer() {
    assert_eq!(TEMPLATES_PRODUCTS, ["Product"]);
    assert_eq!(TEMPLATES_FARMS.len(), 7);
    assert!(TEMPLATES_FARMS.contains(&"HeavyFreeAreaBuilding_Arctic"));
    assert_eq!(TEMPLATES_FACTORIES.len(), 7);
    assert!(TEMPLATES_FACTORIES.contains(&"FactoryBuilding7_BuildPermit"));
    assert!(TEMPLATES_FACTORIES.contains(&"PostBoxBuildingWithDepot"));
    assert_eq!(TEMPLATES_ITEMS.len(), 13);
    assert!(TEMPLATES_ITEMS.contains(&"HarbourOfficeBuff"));
    assert_eq!(TEMPLATES_VEHICLES.len(), 6);
    assert!(TEMPLATES_VEHICLES.contains(&"DivingBellShip"));
    assert_eq!(TEMPLATES_PUBLIC.len(), 23);
    assert!(TEMPLATES_PUBLIC.contains(&"IrrigationPropagationSource"));

    assert_eq!(icon_category("Product"), Some(IconCategory::Products));
    assert_eq!(icon_category("product"), Some(IconCategory::Products));
    assert_eq!(
        icon_category("FarmBuilding_Arctic"),
        Some(IconCategory::Farms)
    );
    assert_eq!(
        icon_category("SlotFactoryBuilding7_Arctic"),
        Some(IconCategory::Factories)
    );
    assert_eq!(icon_category("VehicleBuff"), Some(IconCategory::Items));
    assert_eq!(icon_category("WarShip"), Some(IconCategory::Vehicles));
    assert_eq!(
        icon_category("PublicServiceBuildingWithBus"),
        Some(IconCategory::Public)
    );
    assert_eq!(icon_category("Farmfield"), None);
    assert_eq!(icon_category("ProductionChain"), None);
    assert_eq!(icon_category(""), None);
    for category in IconCategory::ALL {
        assert_eq!(
            category.translation_key(),
            match category {
                IconCategory::Products => "Products",
                IconCategory::Farms => "Farms",
                IconCategory::Factories => "Factories",
                IconCategory::Items => "Items",
                IconCategory::Vehicles => "Vehicles",
                IconCategory::Public => "Public",
            }
        );
        for template in category.templates() {
            assert_eq!(icon_category(template), Some(category));
        }
    }

    assert_eq!(sanitize_component("Baumwollweberei"), "Baumwollweberei");
    assert_eq!(sanitize_component("Möbel/Tisch"), "Möbel_Tisch");
    assert_eq!(sanitize_component("a:b*c?"), "a_b_c_");
    assert_eq!(sanitize_component("Name."), "Name");
    assert_eq!(sanitize_component("CON"), "_CON");
    assert_eq!(sanitize_component("com1.txt"), "_com1.txt");
    assert_eq!(sanitize_component(".."), "_");
    assert_eq!(sanitize_component(""), "_");

    assert!(safe_icon_relative("data/modgraphics/icons/icon_a.png").is_some());
    assert!(safe_icon_relative("../outside.png").is_none());
    assert!(safe_icon_relative("/absolute.png").is_none());
    assert!(safe_icon_relative("C:/drive.png").is_none());
}

#[test]
fn scan_object_io_parses_xml_list_fallback_and_dictionaries() {
    let temp = tempfile::tempdir().unwrap();
    let layout = IconScanLayout::from_app_dir(temp.path());
    let editor_files = &layout.editor_files;

    // Icons referenced by the XML fixtures must exist under modgraphics.
    let icon_a = layout.modgraphics.join("data/modgraphics/icons/icon_a.png");
    let icon_b = layout.modgraphics.join("data/modgraphics/icons/icon_b.png");
    touch(&icon_a);
    touch(&icon_b);

    let xml_a = r#"<ModOps>
      <ModOp GUID="1" Type="Replace" Path="/">
        <Asset>
          <Template>FactoryBuilding7</Template>
          <Values>
            <Standard>
              <GUID>200</GUID>
              <IconFilename>data/modgraphics/icons/icon_a.png</IconFilename>
            </Standard>
            <Building><AssociatedRegions>Moderate;Arctic</AssociatedRegions></Building>
            <FactoryBase>
              <FactoryInputs>
                <Item><Product>1010017</Product></Item>
                <Item><Product>1010205</Product></Item>
              </FactoryInputs>
              <FactoryOutputs>
                <Item><Product>1010258</Product></Item>
              </FactoryOutputs>
            </FactoryBase>
            <FreeAreaProductivity><FreeAreaType>Lumberjack</FreeAreaType></FreeAreaProductivity>
          </Values>
        </Asset>
        <ModTool><ModToolProductionChain>2000000099</ModToolProductionChain></ModTool>
      </ModOp>
    </ModOps>"#;
    write_file(
        &editor_files.join("_tFactoriesMODs/200 [Factory_MOD].xml"),
        xml_a.as_bytes(),
    );

    // xml.list uses the historical mixed-case folder name (CI resolution).
    let list_path = editor_files.join("_tFactoriesMODs/xml.list");
    write_file(
        &list_path,
        concat!(
            "200 [Factory_MOD].xml\r\n",
            "300 [Fallback_MOD].xml\r\n",
            "310 [Incompat_MOD].xml\r\n",
            "400 [Missing_MOD].xml\r\n",
            "../evil.xml\r\n",
            "\r\n",
        )
        .as_bytes(),
    );

    // Fallback file lives only in _tAll; one input pads ;000000.
    let xml_b = r#"<ModOps><ModOp GUID="2" Type="addNextSibling"><Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>300</GUID><IconFilename>data/modgraphics/icons/icon_b.png</IconFilename></Standard><Product><AssociatedRegion>Colony01</AssociatedRegion></Product><FactoryBase><FactoryInputs><Item><Product>1010017</Product></Item></FactoryInputs><FactoryOutputs><Item><Product>1010259</Product></Item></FactoryOutputs></FactoryBase><FreeAreaProductivity><FreeAreaType>None</FreeAreaType></FreeAreaProductivity></Values></Asset></ModOp></ModOps>"#;
    write_file(
        &editor_files.join("_tAll/300 [Fallback_MOD].xml"),
        xml_b.as_bytes(),
    );

    // Unsupported GUID 310: outputs are blocked, inputs still stored.
    let xml_c = r#"<ModOps><ModOp GUID="3" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>310</GUID><IconFilename>data/modgraphics/icons/icon_b.png</IconFilename></Standard><Product><AssociatedRegion>Colony01</AssociatedRegion></Product><FactoryBase><FactoryInputs><Item><Product>1010234</Product></Item></FactoryInputs><FactoryOutputs><Item><Product>1010261</Product></Item></FactoryOutputs></FactoryBase></Values></Asset></ModOp></ModOps>"#;
    write_file(
        &editor_files.join("_tAll/310 [Incompat_MOD].xml"),
        xml_c.as_bytes(),
    );

    // Hard-coded excluded producer 124739: output must not be recorded.
    let xml_d = r#"<ModOps><ModOp GUID="4" Type="addNextSibling"><Asset><Template>FactoryBuilding7</Template><Values><Standard><GUID>124739</GUID><IconFilename>data/modgraphics/icons/icon_b.png</IconFilename></Standard><FactoryBase><FactoryOutputs><Item><Product>1010260</Product></Item></FactoryOutputs></FactoryBase></Values></Asset></ModOp></ModOps>"#;
    write_file(
        &editor_files.join("_tAll/124739 [Excluded_MOD].xml"),
        xml_d.as_bytes(),
    );
    // Add the excluded entry to the list as well.
    let mut list_text = fs::read_to_string(&list_path).unwrap();
    list_text = list_text.replace(
        "310 [Incompat_MOD].xml\r\n",
        "310 [Incompat_MOD].xml\r\n124739 [Excluded_MOD].xml\r\n",
    );
    write_file(&list_path, list_text.as_bytes());

    let compatibility = CompatibilityList::from_guids(["310"]);
    let mut library = IconLibrary::new();
    let report = scan_object_io(&mut library, &layout, "_tFactoriesMods", &compatibility).unwrap();

    assert_eq!(report.folder, "_tFactoriesMods");
    assert!(matches!(report.source, Some(ScanListSource::XmlList(_))));
    assert_eq!(report.entries, 6);
    assert_eq!(report.rejected_entries, 1, "../evil.xml is rejected");
    assert_eq!(report.xml_open_failures, 1, "400 is missing everywhere");
    assert_eq!(report.scanned, 4);
    assert_eq!(report.skipped_without_template, 0);
    assert_eq!(report.skipped_without_guid, 0);
    assert_eq!(report.production_chain_icons, 1);
    assert_eq!(report.free_area_types_added, 2);
    assert_eq!(report.regions_updated, 3);
    assert_eq!(report.inputs_updated, 3);
    assert_eq!(report.outputs_updated, 2);

    // SCANOBJECTIO only registers the icon for the ModToolProductionChain GUID;
    // the asset's own icon comes from icons.cache / DOREFRESH.
    assert_eq!(library.icon_for_id("200"), "200");
    assert_eq!(
        Path::new(&library.icon_for_id("2000000099")),
        icon_a.as_path(),
        "production-chain GUID receives the asset icon"
    );
    assert_eq!(library.icon_for_id("300"), "300");
    assert_eq!(library.icon_for_id("310"), "310");
    assert_eq!(library.icons_len(), 1);

    assert_eq!(library.region("200"), Some("Moderate;Arctic"));
    assert_eq!(library.region("300"), Some("Colony01"));
    assert_eq!(library.region("310"), Some("Colony01"));

    assert_eq!(library.inputs("200"), Some("1010017;1010205"));
    assert_eq!(library.inputs("300"), Some("1010017;000000"));
    assert_eq!(library.inputs("310"), Some("1010234;000000"));

    assert_eq!(library.outputs("1010258"), Some("200"));
    assert_eq!(library.outputs("1010259"), Some("300"));
    assert_eq!(library.outputs("1010260"), None, "124739 is excluded");
    assert_eq!(library.outputs("1010261"), None, "310 is unsupported");

    let free_area: Vec<&str> = library
        .free_area_types()
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(free_area, ["1", "-", "Lumberjack", "None"]);

    // Re-scanning updates DICTREPLACE entries and does not duplicate free
    // area types (case-insensitive search).
    library.set_free_area_types(vec!["-".to_owned(), "lumberjack".to_owned()]);
    let second = scan_object_io(&mut library, &layout, "_tFactoriesMods", &compatibility).unwrap();
    assert_eq!(second.free_area_types_added, 1, "only None is new");
    assert_eq!(
        library.free_area_types(),
        ["-", "lumberjack", "None"],
        "case-insensitive match keeps the existing spelling"
    );
}

#[test]
fn scan_object_io_directory_listing_and_guards() {
    let temp = tempfile::tempdir().unwrap();
    let layout = IconScanLayout::from_app_dir(temp.path());
    let icon = layout.modgraphics.join("data/modgraphics/icons/icon_b.png");
    touch(&icon);

    // No xml.list: directory files are listed and sorted.
    let folder = layout.editor_files.join("_pProductsMods");
    write_file(
        &folder.join("a.xml"),
        br#"<ModOps><ModOp GUID="1" Type="Replace"><Asset><Template>Product</Template><Values><Standard><GUID>401</GUID><IconFilename>data/modgraphics/icons/icon_b.png</IconFilename></Standard><Product><AssociatedRegion>Moderate</AssociatedRegion></Product></Values></Asset></ModOp></ModOps>"#,
    );
    // Empty file: FileGetSize = 0 -> fallback to missing _tAll -> open failure.
    write_file(&folder.join("b.xml"), b"");
    // Sub-directory must be ignored by *_FILELISTTOARRAY($FLTA_FILES)*.
    fs::create_dir_all(folder.join("subdir")).unwrap();

    let compatibility = CompatibilityList::new();
    let mut library = IconLibrary::new();
    let report = scan_object_io(&mut library, &layout, "_pProductsMods", &compatibility).unwrap();
    assert_eq!(report.source, Some(ScanListSource::Directory));
    assert_eq!(report.entries, 2);
    assert_eq!(report.scanned, 1);
    assert_eq!(report.xml_open_failures, 1);
    assert_eq!(library.region("401"), Some("Moderate"));
    assert_eq!(library.icon_for_id("401"), "401");
    assert!(library.icons_is_empty());

    // Missing folder -> empty report, no error.
    let empty = scan_object_io(&mut library, &layout, "_sShipsMODs", &compatibility).unwrap();
    assert_eq!(
        empty,
        IconScanReport {
            folder: "_sShipsMODs".to_owned(),
            ..IconScanReport::default()
        }
    );

    // Traversal folder names are rejected.
    assert!(scan_object_io(&mut library, &layout, "../EditorFiles", &compatibility).is_err());
    assert!(scan_object_io(&mut library, &layout, "a/b", &compatibility).is_err());
}

#[test]
fn scan_object_io_real_research_feature_assets() {
    let shipped = modtool_root();
    let assets =
        shipped.join("EditorFiles/ResearchFeature/data/config/export/main/asset/assets.xml");
    let icon =
        shipped.join("EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate.png");
    let unsupported = shipped.join("res/unsupported.guid");
    if !assets.is_file() || !icon.is_file() || !unsupported.is_file() {
        return;
    }
    let xml_bytes = fs::read(&assets).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let layout = IconScanLayout::from_app_dir(temp.path());
    let entry = "2000006000 [ResearchFeature_MOD].xml";
    write_file(
        &layout.editor_files.join("_tFactoriesMods/xml.list"),
        format!("{entry}\n").as_bytes(),
    );
    write_file(&layout.editor_files.join("_tAll").join(entry), &xml_bytes);
    let target_icon = layout
        .modgraphics
        .join("data/modgraphics/icons/icon_chocolate.png");
    write_file(&target_icon, &fs::read(&icon).unwrap());

    let compatibility = CompatibilityList::load(&unsupported).unwrap();
    assert!(
        !compatibility.is_compatible("2000006000"),
        "shipped unsupported.guid blocks the ResearchFeature asset"
    );

    let mut library = IconLibrary::new();
    let report = scan_object_io(&mut library, &layout, "_tFactoriesMODs", &compatibility).unwrap();
    assert_eq!(report.scanned, 1);
    assert_eq!(report.production_chain_icons, 0);
    assert!(library.icons_is_empty());
    assert_eq!(library.icon_for_id("2000006000"), "2000006000");
    assert_eq!(library.region("2000006000"), Some("Moderate"));
    assert_eq!(library.inputs("2000006000"), Some("1010234;1010226"));
    assert_eq!(
        library.outputs("1010258"),
        None,
        "unsupported GUIDs are not registered as producers"
    );
    assert_eq!(report.outputs_updated, 0);

    // Without the compatibility entry the output relation is recorded.
    let mut open_library = IconLibrary::new();
    let open_report = scan_object_io(
        &mut open_library,
        &layout,
        "_tFactoriesMods",
        &CompatibilityList::new(),
    )
    .unwrap();
    assert_eq!(open_report.outputs_updated, 1);
    assert_eq!(open_library.outputs("1010258"), Some("2000006000"));
}

#[test]
fn mod_get_template_reads_first_matching_wrapper() {
    let temp = tempfile::tempdir().unwrap();
    let t_all = temp.path().join("_tAll");
    write_file(
        &t_all.join("123 [Foo].xml"),
        wrapper_xml("FactoryBuilding7", "123").as_bytes(),
    );
    write_file(
        &t_all.join("1234 [Bar].xml"),
        wrapper_xml("Product", "1234").as_bytes(),
    );
    write_file(
        &t_all.join("125 [Empty].xml"),
        b"<Asset><Template/></Asset>",
    );
    write_file(&t_all.join("126 [NoTemplate].xml"), b"<Asset></Asset>");

    assert_eq!(
        mod_get_template(&t_all, "123").as_deref(),
        Some("FactoryBuilding7")
    );
    assert_eq!(mod_get_template(&t_all, "1234").as_deref(), Some("Product"));
    assert_eq!(mod_get_template(&t_all, "12"), None);
    assert_eq!(mod_get_template(&t_all, "125").as_deref(), Some(""));
    assert_eq!(mod_get_template(&t_all, "126"), None);
    assert_eq!(mod_get_template(&t_all, "999"), None);
    assert_eq!(mod_get_template(&temp.path().join("missing"), "123"), None);

    // Real shipped wrapper from EditorFiles/ProductionChain.
    let real = modtool_root().join("EditorFiles/ProductionChain/112709 [Bretter].xml");
    if real.is_file() {
        write_file(
            &t_all.join("112709 [Bretter].xml"),
            &fs::read(&real).unwrap(),
        );
        assert_eq!(
            mod_get_template(&t_all, "112709").as_deref(),
            Some("ProductionChain")
        );
    }
}

#[test]
fn generate_icon_library_categories_names_and_translations() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path();
    let t_all = app.join("EditorFiles/_tAll");
    let sources = app.join("sources");
    let rows = [
        ("5001", "Product"),
        ("5002", "FarmBuilding"),
        ("5003", "FactoryBuilding7_BuildPermit"),
        ("5004", "GuildhouseItem"),
        ("5005", "TradeShip"),
        ("5006", "PublicServiceBuilding"),
        ("5007", "UnknownTemplate"),
        ("5008", "Product"),
        ("5009", "Product"),
    ];
    for (guid, template) in rows {
        if guid != "5009" {
            write_file(
                &t_all.join(format!("{guid} [Asset].xml")),
                wrapper_xml(template, guid).as_bytes(),
            );
        }
        write_file(
            &sources.join(format!("{guid}.png")),
            format!("PNGDATA-{guid}").as_bytes(),
        );
    }

    let mut texts = GameTextDictionary::new();
    texts.add_text("5001", "Kartoffel");
    texts.add_text("5002", "Bauer");
    texts.add_text("5003", "Fabrik");
    texts.add_text("5004", "Möbel/Tisch");
    texts.add_text("5005", "Schiff");
    texts.add_text("5006", "Markt");
    texts.add_text("5007", "Unbekannt");
    texts.add_text("5009", "Ohne Template");
    // 5008 intentionally has no text.

    let mut library = IconLibrary::new();
    for (guid, _) in rows {
        assert!(library.add_icon(guid, &sources.join(format!("{guid}.png"))));
    }

    // English (no GUI translation dictionary): GT returns the source key.
    let out_en = app.join("out_en");
    let lookups = AssetLookups {
        texts: &texts,
        translations: None,
        t_all_dir: &t_all,
    };
    let report_en = generate_icon_library(&library, &out_en, &lookups).unwrap();
    assert_eq!(report_en.copied.len(), 6);
    assert_eq!(report_en.skipped_no_text, ["5008"]);
    assert_eq!(report_en.skipped_no_template, ["5009"]);
    assert_eq!(
        report_en.skipped_unclassified,
        [("5007".to_owned(), "UnknownTemplate".to_owned())]
    );
    assert!(report_en.skipped_missing_source.is_empty());
    assert!(report_en.failed.is_empty());

    let expectations = [
        ("Products", "5001", "Kartoffel", b"PNGDATA-5001".as_slice()),
        ("Farms", "5002", "Bauer", b"PNGDATA-5002".as_slice()),
        ("Factories", "5003", "Fabrik", b"PNGDATA-5003".as_slice()),
        ("Items", "5004", "Möbel_Tisch", b"PNGDATA-5004".as_slice()),
        ("Vehicles", "5005", "Schiff", b"PNGDATA-5005".as_slice()),
        ("Public", "5006", "Markt", b"PNGDATA-5006".as_slice()),
    ];
    for (folder, guid, name, bytes) in expectations {
        let path = out_en.join(folder).join(format!("{guid} [{name}].png"));
        assert!(path.is_file(), "missing {}", path.display());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    // German names from the shipped local/trans_ger.xml.
    let trans_path = modtool_root().join("local/trans_ger.xml");
    if !trans_path.is_file() {
        return;
    }
    let gui = GuiTranslations::load(&trans_path).unwrap();
    let out_de = app.join("out_de");
    let lookups_de = AssetLookups {
        texts: &texts,
        translations: Some(&gui),
        t_all_dir: &t_all,
    };
    let report_de = generate_icon_library(&library, &out_de, &lookups_de).unwrap();
    assert_eq!(report_de.copied.len(), 6);
    for (folder, guid, name) in [
        ("Produkte", "5001", "Kartoffel"),
        ("Farmen", "5002", "Bauer"),
        ("Fabriken", "5003", "Fabrik"),
        ("Items", "5004", "Möbel_Tisch"),
        ("Schiffe", "5005", "Schiff"),
        ("Öffentlich", "5006", "Markt"),
    ] {
        assert!(
            out_de
                .join(folder)
                .join(format!("{guid} [{name}].png"))
                .is_file(),
            "missing German category folder {folder}"
        );
    }
    assert!(!out_de.join("Products").exists());
}

struct MapLookups {
    templates: Vec<(&'static str, &'static str)>,
    texts: Vec<(&'static str, &'static str)>,
}

impl IconLibraryLookups for MapLookups {
    fn text_for_id(&self, guid: &str) -> String {
        self.texts
            .iter()
            .find(|(key, _)| *key == guid)
            .map(|(_, value)| (*value).to_owned())
            .unwrap_or_else(|| guid.to_owned())
    }

    fn template_for_id(&self, guid: &str) -> Option<String> {
        self.templates
            .iter()
            .find(|(key, _)| *key == guid)
            .map(|(_, value)| (*value).to_owned())
    }
}

#[test]
fn generate_icon_library_converts_dds_and_handles_missing_sources() {
    let shipped_dds = modtool_root()
        .join("EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate_0.dds");
    if !shipped_dds.is_file() {
        return;
    }
    let dds_bytes = fs::read(&shipped_dds).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let source_dds = temp.path().join("icon_chocolate_0.dds");
    let source_png = temp.path().join("missing.png");
    write_file(&source_dds, &dds_bytes);
    touch(&source_png);

    let mut library = IconLibrary::new();
    assert!(library.add_icon("6001", &source_dds));
    assert!(library.add_icon("6002", &source_png));
    // ADDICON only registers existing files; delete the source afterwards to
    // exercise the missing-source branch of GENICONLIB.
    fs::remove_file(&source_png).unwrap();
    let lookups = MapLookups {
        templates: vec![("6001", "Product"), ("6002", "Product")],
        texts: vec![("6001", "Schokolade"), ("6002", "Fehlt")],
    };
    let out = temp.path().join("icons");
    let report = generate_icon_library(&library, &out, &lookups).unwrap();
    assert_eq!(report.copied.len(), 1);
    assert_eq!(report.skipped_missing_source.len(), 1);
    assert_eq!(report.skipped_missing_source[0].0, "6002");
    let generated = &report.copied[0];
    assert!(generated.converted_dds);
    assert_eq!(
        generated.destination,
        out.join("Products").join("6001 [Schokolade].png")
    );
    let written = fs::read(&generated.destination).unwrap();
    assert_eq!(written, decode_dds_png(&dds_bytes, 0).unwrap());
    assert_eq!(written[..4], [0x89, b'P', b'N', b'G']);
    assert_eq!(generated.bytes, written.len() as u64);
}

#[test]
fn icon_copy_and_topng_follow_rename_rules_with_real_dds() {
    let shipped_dir = modtool_root().join("EditorFiles/ResearchFeature/data/modgraphics/icons");
    let chocolate = shipped_dir.join("icon_chocolate_0.dds");
    let coffee = shipped_dir.join("icon_adv_coffee_0.dds");
    if !chocolate.is_file() || !coffee.is_file() {
        return;
    }
    let chocolate_bytes = fs::read(&chocolate).unwrap();
    let coffee_bytes = fs::read(&coffee).unwrap();
    let expected_chocolate = decode_dds_png(&chocolate_bytes, 0).unwrap();
    let expected_coffee = decode_dds_png(&coffee_bytes, 0).unwrap();

    let temp = tempfile::tempdir().unwrap();
    let icons = temp.path().join("icons");
    let dds_chocolate = icons.join("icon_chocolate_0.dds");
    let dds_coffee = icons.join("icon_adv_coffee_0.dds");
    write_file(&dds_chocolate, &chocolate_bytes);
    write_file(&dds_coffee, &coffee_bytes);

    // A: missing base .png -> wildcard dds, RENAME=1 strips `_0`.
    let source = icons.join("icon_chocolate.png");
    let target = temp.path().join("out_a/icon_chocolate.png");
    let report = icon_copy(&source, &target, IconCopyMode::OVERWRITE_CREATE).unwrap();
    assert!(report.copied);
    assert_eq!(report.conversions.len(), 1);
    assert_eq!(report.conversions[0].source, dds_chocolate);
    assert_eq!(report.conversions[0].destination, source);
    assert_eq!(fs::read(&target).unwrap(), expected_chocolate);
    assert_eq!(fs::read(&source).unwrap(), expected_chocolate);
    assert_eq!(report.bytes, expected_chocolate.len() as u64);

    // B: source name contains `_0.png` -> RENAME=0 keeps `_0`.
    let source = icons.join("icon_adv_coffee_0.png");
    let target = temp.path().join("out_b/icon_adv_coffee_0.png");
    let report = icon_copy(&source, &target, IconCopyMode::OVERWRITE_CREATE).unwrap();
    assert!(report.copied);
    assert_eq!(report.conversions.len(), 1);
    assert_eq!(report.conversions[0].destination, source);
    assert_eq!(fs::read(&target).unwrap(), expected_coffee);
    assert_eq!(fs::read(&source).unwrap(), expected_coffee);

    // C: existing .dds source -> TOPNG(source, 0), target `.dds` becomes `.png`.
    let target = temp.path().join("out_c/icon_chocolate.dds");
    let report = icon_copy(&dds_chocolate, &target, IconCopyMode::OVERWRITE_CREATE).unwrap();
    assert!(report.copied);
    assert_eq!(report.target, temp.path().join("out_c/icon_chocolate.png"));
    assert_eq!(report.conversions.len(), 1);
    assert_eq!(
        report.conversions[0].destination,
        icons.join("icon_chocolate_0.png")
    );
    assert_eq!(fs::read(&report.target).unwrap(), expected_chocolate);

    // D: overwrite flags (target `.dds` resolves to the `.png` file).
    let target_png = temp.path().join("out_c/icon_chocolate.png");
    write_file(&target_png, b"old");
    let skipped = icon_copy(&dds_chocolate, &target, IconCopyMode::NONE).unwrap();
    assert!(!skipped.copied);
    assert_eq!(fs::read(&target_png).unwrap(), b"old");
    let replaced = icon_copy(&dds_chocolate, &target, IconCopyMode::from_autoit_flags(9)).unwrap();
    assert!(replaced.copied);
    assert_eq!(fs::read(&target_png).unwrap(), expected_chocolate);

    // Existing PNG is copied directly without conversion.
    let plain = icons.join("plain.png");
    write_file(&plain, b"PNGDATA");
    let plain_target = temp.path().join("out_d/plain.dds");
    let report = icon_copy(&plain, &plain_target, IconCopyMode::OVERWRITE_CREATE).unwrap();
    assert!(report.copied);
    assert!(report.conversions.is_empty());
    assert_eq!(
        fs::read(temp.path().join("out_d/plain.png")).unwrap(),
        b"PNGDATA"
    );

    // Missing source and no DDS match: copied=false, no error.
    let report = icon_copy(
        &icons.join("missing.png"),
        &temp.path().join("out_e/missing.png"),
        IconCopyMode::OVERWRITE_CREATE,
    )
    .unwrap();
    assert!(!report.copied);
    assert!(report.conversions.is_empty());

    // Direct TOPNG: exact path with rename true/false, plus failure case.
    fs::remove_file(icons.join("icon_chocolate.png")).unwrap();
    let conversions = topng(&dds_chocolate, true).unwrap();
    assert_eq!(conversions.len(), 1);
    assert_eq!(conversions[0].destination, icons.join("icon_chocolate.png"));
    assert_eq!(
        fs::read(icons.join("icon_chocolate.png")).unwrap(),
        expected_chocolate
    );
    let conversions = topng(&dds_chocolate, false).unwrap();
    assert_eq!(
        conversions[0].destination,
        icons.join("icon_chocolate_0.png")
    );
    let bad = icons.join("bad.dds");
    write_file(&bad, b"not a dds file");
    assert!(topng(&bad, false).is_err());
    assert!(!icons.join("bad.png").exists());
    assert!(topng(&icons.join("nothing*.dds"), true).unwrap().is_empty());
}

#[test]
fn load_modtool_caches_applies_compatibility_and_placeholders() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path();
    let temp_dir = app.join("Temp");
    let icon100 = app.join("modgraphics/data/modgraphics/icons/icon100.png");
    let icon300 = app.join("modgraphics/data/modgraphics/icons/icon300.png");
    let chocolate = app.join("modgraphics/data/modgraphics/icons/icon_chocolate.png");
    touch(&icon100);
    touch(&icon300);
    touch(&chocolate);

    write_file(
        &temp_dir.join("icons.cache"),
        format!(
            "100->{}\r\n200->{}\r\n300->{}\r\n0->{}\r\nabc->{}\r\n",
            icon100.display(),
            app.join("missing.png").display(),
            icon300.display(),
            icon100.display(),
            icon100.display()
        )
        .as_bytes(),
    );
    write_file(
        &temp_dir.join("regions.cache"),
        b"100->Moderate\r\n200->Arctic\r\nno arrow line\r\n",
    );
    write_file(
        &temp_dir.join("inputs.cache"),
        concat!(
            "300->1010017;000000\r\n",
            "1010205->1010017\r\n",
            "1010017 needs 1010017\r\n",
            "100->1010017;1010205\r\n",
            "300->ignored duplicate\r\n",
            "\r\n",
        )
        .as_bytes(),
    );
    write_file(
        &temp_dir.join("outputs.cache"),
        concat!(
            "1010258->100;300\r\n",
            "1010259->1010205\r\n",
            "1010260->100;1010205\r\n",
            "1010261->300\r\n",
            "300 is produced by 1010258\r\n",
        )
        .as_bytes(),
    );
    write_file(
        &temp_dir.join("freeAreaTypes.cache"),
        b"-\r\nLumberjack\r\nCoconut\r\n",
    );

    let compatibility = CompatibilityList::from_guids(["1010205"]);
    let library = IconLibrary::load_modtool_caches(app, &compatibility);
    assert_eq!(library.icon_for_id("100"), icon100.to_string_lossy());
    assert!(!library.contains_icon("200"), "missing file is not added");
    assert_eq!(library.icon_for_id("300"), icon300.to_string_lossy());
    assert!(!library.contains_icon("0"));
    assert!(!library.contains_icon("abc"));
    assert!(library.contains_icon("2000006004"));
    assert!(!library.contains_icon("2000006000"));

    assert_eq!(library.region("100"), Some("Moderate"));
    assert_eq!(library.region("200"), Some("Arctic"));

    assert_eq!(library.inputs("300"), Some("1010017;000000"));
    assert_eq!(library.inputs("100"), None, "blocked token filters line");
    assert_eq!(library.inputs("1010205"), None, "blocked key filters line");

    assert_eq!(library.outputs("1010258"), Some("100;300"));
    assert_eq!(library.outputs("1010259"), None);
    assert_eq!(library.outputs("1010260"), None);
    assert_eq!(library.outputs("1010261"), Some("300"));
    assert_eq!(library.free_area_types(), ["-", "Lumberjack", "Coconut"]);

    // Shipped res/cache/freeAreaTypes.cache is readable through the same path.
    let shipped_cache = modtool_root().join("res/cache/freeAreaTypes.cache");
    if shipped_cache.is_file() {
        let temp2 = tempfile::tempdir().unwrap();
        write_file(
            &temp2.path().join("Temp/freeAreaTypes.cache"),
            &fs::read(&shipped_cache).unwrap(),
        );
        let library = IconLibrary::load_modtool_caches(temp2.path(), &CompatibilityList::new());
        let types: Vec<&str> = library
            .free_area_types()
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(types[0], "-");
        assert!(types.contains(&"Lumberjack"));
        assert!(types.contains(&"Citrus"));
    }
}

#[test]
fn a_saved_factory_changes_the_dictionaries_and_their_files() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path();
    let caches = app.join("Temp");
    write_file(
        &caches.join("inputs.cache"),
        b"150->11;12\r\n151->11;000000\r\n",
    );
    write_file(
        &caches.join("outputs.cache"),
        b"20->1500;150;151\r\n21->150\r\n",
    );
    let old_icon = app.join("modgraphics/data/ui/old.png");
    let new_icon = app.join("modgraphics/data/modgraphics/icons/new.png");
    touch(&old_icon);
    touch(&new_icon);
    let icons = format!("150->{}\r\n151->{0}\r\n", old_icon.display());
    write_file(&caches.join("icons.cache"), icons.as_bytes());
    let file = app.join("EditorFiles/_tFactoriesMODs/150 [Mill_MOD].xml");
    write_file(
        &file,
        b"<ModOps><ModOp><Asset><Template>FactoryBuilding7</Template><Values>\
          <Standard><GUID>150</GUID><IconFilename>data/modgraphics/icons/new.png</IconFilename></Standard>\
          <Building><AssociatedRegions>Arctic</AssociatedRegions></Building>\
          <FactoryBase><FactoryInputs><Item><Product>13</Product></Item></FactoryInputs>\
          <FactoryOutputs><Item><Product>22</Product></Item></FactoryOutputs></FactoryBase>\
          </Values></Asset></ModOp></ModOps>",
    );

    let compatibility = CompatibilityList::new();
    IconLibrary::change_modtool_caches(app, &compatibility, |library| {
        object_saved(library, &app.join("modgraphics"), &file, &compatibility);
    })
    .unwrap();

    let check = |library: &IconLibrary| {
        assert_eq!(library.inputs("150"), Some("13;000000"));
        assert_eq!(library.inputs("151"), Some("11;000000"));
        assert_eq!(library.outputs("20"), Some("1500;151"));
        assert_eq!(library.outputs("21"), None);
        assert_eq!(library.outputs("22"), Some("150"));
        assert_eq!(library.region("150"), Some("Arctic"));
        assert_eq!(library.icon_path("150"), Some(new_icon.as_path()));
        assert_eq!(library.icon_path("151"), Some(old_icon.as_path()));
    };
    check(&IconLibrary::load_modtool_caches(app, &compatibility));
    // Another folder first: now the files are read again.
    let other = tempfile::tempdir().unwrap();
    assert!(IconLibrary::load_modtool_caches(other.path(), &compatibility).icons_is_empty());
    check(&IconLibrary::load_modtool_caches(app, &compatibility));
}

struct ProgressLookups {
    texts: Vec<(String, String)>,
    templates: Vec<(String, String)>,
}

impl IconLibraryLookups for ProgressLookups {
    fn text_for_id(&self, guid: &str) -> String {
        self.texts
            .iter()
            .find(|(key, _)| key == guid)
            .map(|(_, value)| value.clone())
            .unwrap_or_else(|| guid.to_owned())
    }

    fn template_for_id(&self, guid: &str) -> Option<String> {
        self.templates
            .iter()
            .find(|(key, _)| key == guid)
            .map(|(_, value)| value.clone())
    }
}

#[test]
fn generate_icon_library_progress_callback_cadence_and_errors() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path();
    let source = app.join("sources/icon.png");
    write_file(&source, b"PNGDATA");

    // 205 dictionary keys: _PROGRESSSET at $COUNT 0, 100, 200 and final 100 %
    // (43156-43157, 43175) -> (0,205), (100,205), (200,205), (205,205).
    let mut library = IconLibrary::new();
    let mut texts = Vec::new();
    let mut templates = Vec::new();
    for index in 0..205 {
        let guid = format!("{:07}", 1_000_000 + index);
        assert!(library.add_icon(&guid, &source));
        texts.push((guid.clone(), format!("Name {index}")));
        templates.push((guid, "Product".to_owned()));
    }
    let lookups = ProgressLookups { texts, templates };
    let out = app.join("out205");
    let mut calls = Vec::new();
    let report =
        generate_icon_library_with_progress(&library, &out, &lookups, &mut |processed, total| {
            calls.push((processed, total));
        })
        .unwrap();
    assert_eq!(report.copied.len(), 205);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(calls, vec![(0, 205), (100, 205), (200, 205), (205, 205)]);

    // Small library: initial 0 and final total/total.
    let mut small = IconLibrary::new();
    let small_guids = ["2000000", "2000001", "2000002"];
    for guid in small_guids {
        assert!(small.add_icon(guid, &source));
    }
    let small_lookups = ProgressLookups {
        texts: vec![
            ("2000001".to_owned(), "Name 1".to_owned()),
            ("2000002".to_owned(), "Name 2".to_owned()),
        ],
        templates: small_guids
            .iter()
            .map(|guid| ((*guid).to_owned(), "Product".to_owned()))
            .collect(),
    };
    let mut calls = Vec::new();
    let report = generate_icon_library_with_progress(
        &small,
        &app.join("out3"),
        &small_lookups,
        &mut |processed, total| calls.push((processed, total)),
    )
    .unwrap();
    assert_eq!(report.copied.len(), 2);
    assert_eq!(report.skipped_no_text, ["2000000"]);
    assert_eq!(calls, vec![(0, 3), (3, 3)]);

    // Skipped keys still advance $COUNT ($COUNT += 1 precedes the skip
    // checks): 102 keys with the first 50 skipped -> 0, 100, 102.
    let mut mixed = IconLibrary::new();
    let mut mixed_texts = Vec::new();
    let mut mixed_templates = Vec::new();
    for index in 0..102 {
        let guid = format!("{:07}", 3_000_000 + index);
        assert!(mixed.add_icon(&guid, &source));
        mixed_templates.push((guid.clone(), "Product".to_owned()));
        if index >= 50 {
            mixed_texts.push((guid, format!("Name {index}")));
        }
    }
    let mixed_lookups = ProgressLookups {
        texts: mixed_texts,
        templates: mixed_templates,
    };
    let mut calls = Vec::new();
    let report = generate_icon_library_with_progress(
        &mixed,
        &app.join("out102"),
        &mixed_lookups,
        &mut |processed, total| calls.push((processed, total)),
    )
    .unwrap();
    assert_eq!(report.copied.len(), 52);
    assert_eq!(report.skipped_no_text.len(), 50);
    assert_eq!(calls, vec![(0, 102), (100, 102), (102, 102)]);

    // Empty dictionary: only the final (0,0) callback for _PROGRESSSET(100);
    // the GUI maps total == 0 to 100 %.
    let empty = IconLibrary::new();
    let mut calls = Vec::new();
    let report = generate_icon_library_with_progress(
        &empty,
        &app.join("out0"),
        &lookups,
        &mut |processed, total| calls.push((processed, total)),
    )
    .unwrap();
    assert!(report.copied.is_empty());
    assert_eq!(calls, vec![(0, 0)]);

    // Output directory failure (DirCreate, 43153) is returned as Err before
    // any progress callback.
    let blocked = app.join("blocked");
    write_file(&blocked, b"not a directory");
    let mut calls = Vec::new();
    let error = generate_icon_library_with_progress(
        &small,
        &blocked,
        &small_lookups,
        &mut |processed, total| calls.push((processed, total)),
    );
    assert!(error.is_err());
    assert!(calls.is_empty());

    // The original 3-argument entry point stays callable and equivalent.
    let report = generate_icon_library(&small, &app.join("out_legacy"), &small_lookups).unwrap();
    assert_eq!(report.copied.len(), 2);
    assert_eq!(report.skipped_no_text, ["2000000"]);
}

// ---------------------------------------------------------------------------
// `_GDIBLENDIMAGESGETBITMAP` (43666–43681) pure-Rust RGBA blend helpers
// ---------------------------------------------------------------------------

#[test]
fn blend_icon_rgba_matches_sourceover_and_validates_buffers() {
    // 2x1 opaque red base.
    let base = [
        255, 0, 0, 255, // pixel 0
        255, 0, 0, 255, // pixel 1
    ];
    // Pixel 0: blue at alpha 128 over red; pixel 1: fully transparent green.
    let icon = [
        0, 0, 255, 128, // pixel 0
        0, 255, 0, 0, // pixel 1
    ];
    let blended = blend_icon_rgba(&base, 2, 1, &icon, 2, 1, 2, 1).expect("blend succeeds");
    assert_eq!(blended.len(), 8);
    // SourceOver: out_a = 255; r = (255*127+127)/255 = 127;
    // b = (255*128+127)/255 = 128.
    assert_eq!(&blended[0..4], &[127, 0, 128, 255]);
    // Alpha 0 leaves the base pixel untouched.
    assert_eq!(&blended[4..8], &[255, 0, 0, 255]);
    assert_eq!(blended[3], 255, "opaque base yields opaque output");

    // Opaque icon replaces the base pixel completely.
    let opaque = [10, 20, 30, 255];
    let base2 = [5, 6, 7, 255];
    let result = blend_icon_rgba(&base2, 1, 1, &opaque, 1, 1, 1, 1).unwrap();
    assert_eq!(result, vec![10, 20, 30, 255]);

    // Semi-transparent icon over a fully transparent base keeps its own
    // straight colour with SourceOver alpha.
    let transparent_base = [0, 0, 0, 0];
    let semi = [100, 50, 25, 128];
    let result = blend_icon_rgba(&transparent_base, 1, 1, &semi, 1, 1, 1, 1).unwrap();
    assert_eq!(result, vec![100, 50, 25, 128]);

    // White over white clamps to 255 (no overflow).
    let white = [255, 255, 255, 255];
    let result = blend_icon_rgba(&white, 1, 1, &white, 1, 1, 1, 1).unwrap();
    assert_eq!(result, vec![255, 255, 255, 255]);

    // Invalid dimensions / buffer lengths return None.
    assert_eq!(blend_icon_rgba(&base, 2, 1, &icon, 2, 1, 0, 1), None);
    assert_eq!(blend_icon_rgba(&base, 0, 1, &icon, 2, 1, 2, 1), None);
    assert_eq!(
        blend_icon_rgba(&base, 2, 1, &icon, 2, 1, 8193, 1),
        None,
        "dimensions above 8192 rejected"
    );
    assert_eq!(
        blend_icon_rgba(&base[..4], 2, 1, &icon, 2, 1, 2, 1),
        None,
        "short base buffer rejected"
    );
    assert_eq!(
        blend_icon_rgba(&base, 2, 1, &icon[..4], 2, 1, 2, 1),
        None,
        "short icon buffer rejected"
    );
}

#[test]
fn blend_icon_rgba_resizes_base_and_icon_to_output() {
    // 1x1 solid colours scaled to 3x2 stay exact.
    let red = [255, 0, 0, 255];
    let half_blue = [0, 0, 255, 128];
    let result = blend_icon_rgba(&red, 1, 1, &half_blue, 1, 1, 3, 2).unwrap();
    assert_eq!(result.len(), 3 * 2 * 4);
    for pixel in result.as_chunks::<4>().0 {
        assert_eq!(pixel, &[127, 0, 128, 255]);
    }

    // 4x4 quadrants (red, green, blue, white) with a fully transparent 5x5
    // icon resized to 4x4: the base quadrants survive and output is opaque.
    let mut quadrants = Vec::new();
    for y in 0..4 {
        for x in 0..4 {
            let color = match (y < 2, x < 2) {
                (true, true) => [255, 0, 0, 255],
                (true, false) => [0, 255, 0, 255],
                (false, true) => [0, 0, 255, 255],
                (false, false) => [255, 255, 255, 255],
            };
            quadrants.extend_from_slice(&color);
        }
    }
    let transparent = [0u8; 5 * 5 * 4];
    let result = blend_icon_rgba(&quadrants, 4, 4, &transparent, 5, 5, 4, 4).unwrap();
    assert_eq!(result.len(), 4 * 4 * 4);
    assert!(
        result
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255)
    );
    // Sample the four quadrant centres (not on a boundary).
    let pixel = |x: usize, y: usize| -> [u8; 4] {
        let offset = (y * 4 + x) * 4;
        [
            result[offset],
            result[offset + 1],
            result[offset + 2],
            result[offset + 3],
        ]
    };
    assert_eq!(pixel(0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(3, 0), [0, 255, 0, 255]);
    assert_eq!(pixel(0, 3), [0, 0, 255, 255]);
    assert_eq!(pixel(3, 3), [255, 255, 255, 255]);

    // A 1x1 half-transparent blue icon resized to 4x4 over red stays uniform.
    let base_red = vec![255, 0, 0, 255];
    let result = blend_icon_rgba(&base_red, 1, 1, &half_blue, 1, 1, 4, 4).unwrap();
    for pixel in result.as_chunks::<4>().0 {
        assert_eq!(pixel, &[127, 0, 128, 255]);
    }
}

fn test_crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn test_adler32(data: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = Vec::new();
    chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(data);
    let mut crc_input = kind.to_vec();
    crc_input.extend_from_slice(data);
    chunk.extend_from_slice(&test_crc32(&crc_input).to_be_bytes());
    chunk
}

/// Encode an 8-bit non-interlaced PNG with stored (uncompressed) DEFLATE
/// blocks so the test does not depend on the GUI `image` crate.
fn encode_test_png(width: u32, height: u32, color_type: u8, pixels: &[u8]) -> Vec<u8> {
    let channels: usize = match color_type {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        other => panic!("unsupported test color type {other}"),
    };
    let row_bytes = width as usize * channels;
    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0); // filter: None
        raw.extend_from_slice(&pixels[y * row_bytes..(y + 1) * row_bytes]);
    }
    let mut zlib = vec![0x78, 0x01];
    let chunks: Vec<&[u8]> = if raw.is_empty() {
        vec![&[]]
    } else {
        raw.chunks(65_535).collect()
    };
    for (index, chunk) in chunks.iter().enumerate() {
        zlib.push(if index + 1 == chunks.len() { 1 } else { 0 });
        let length = chunk.len() as u16;
        zlib.extend_from_slice(&length.to_le_bytes());
        zlib.extend_from_slice(&(!length).to_le_bytes());
        zlib.extend_from_slice(chunk);
    }
    zlib.extend_from_slice(&test_adler32(&raw).to_be_bytes());
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, color_type, 0, 0, 0]);
    png.extend_from_slice(&png_chunk(b"IHDR", &ihdr));
    png.extend_from_slice(&png_chunk(b"IDAT", &zlib));
    png.extend_from_slice(&png_chunk(b"IEND", &[]));
    png
}

/// Write an uncompressed 24-bit bottom-up BMP with one solid colour.
fn encode_test_bmp(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let stride = (width as usize * 3).div_ceil(4) * 4;
    let data_size = stride * height as usize;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"BM");
    bytes.extend_from_slice(&((54 + data_size) as u32).to_le_bytes());
    bytes.extend_from_slice(&[0u8; 4]);
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&(width as i32).to_le_bytes());
    bytes.extend_from_slice(&(height as i32).to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&24u16.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&(data_size as u32).to_le_bytes());
    bytes.extend_from_slice(&[0u8; 16]);
    for _ in 0..height {
        for _ in 0..width {
            bytes.extend_from_slice(&[rgb[2], rgb[1], rgb[0]]);
        }
        bytes.extend(std::iter::repeat_n(0u8, stride - width as usize * 3));
    }
    bytes
}

#[test]
fn blend_icon_over_base_files_decodes_bmp_png_and_dds() {
    let temp = tempfile::tempdir().unwrap();
    let base_bmp = temp.path().join("icon_empty.bmp");
    write_file(&base_bmp, &encode_test_bmp(2, 2, [255, 0, 0]));

    // RGBA PNG icon: blue at alpha 128 -> [127, 0, 128, 255] over red.
    let icon_png = temp.path().join("icon.png");
    let mut rgba = Vec::new();
    for _ in 0..4 {
        rgba.extend_from_slice(&[0, 0, 255, 128]);
    }
    write_file(&icon_png, &encode_test_png(2, 2, 6, &rgba));
    let blended = blend_icon_over_base_files(&base_bmp, &icon_png, 2, 2).expect("BMP + PNG blend");
    assert_eq!(blended.len(), 2 * 2 * 4);
    for pixel in blended.as_chunks::<4>().0 {
        assert_eq!(pixel, &[127, 0, 128, 255]);
    }

    // RGB PNG base (colour type 2) + RGBA PNG icon, resized to 3x1.
    let base_png = temp.path().join("base.png");
    write_file(&base_png, &encode_test_png(1, 1, 2, &[255, 0, 0]));
    let blended = blend_icon_over_base_files(&base_png, &icon_png, 3, 1).expect("PNG + PNG blend");
    assert_eq!(blended.len(), 3 * 4);
    for pixel in blended.as_chunks::<4>().0 {
        assert_eq!(pixel, &[127, 0, 128, 255]);
    }

    // Palette PNG base (colour type 3, PLTE + tRNS) decoded by the local
    // decoder; palette entry 0 = opaque yellow.
    let mut palette_png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 3, 0, 0, 0]);
    palette_png.extend_from_slice(&png_chunk(b"IHDR", &ihdr));
    palette_png.extend_from_slice(&png_chunk(b"PLTE", &[255, 255, 0]));
    palette_png.extend_from_slice(&png_chunk(b"tRNS", &[255]));
    let mut zlib = vec![0x78, 0x01];
    let raw = [0u8, 0u8]; // filter 0, index 0
    zlib.push(1);
    let length = raw.len() as u16;
    zlib.extend_from_slice(&length.to_le_bytes());
    zlib.extend_from_slice(&(!length).to_le_bytes());
    zlib.extend_from_slice(&raw);
    zlib.extend_from_slice(&test_adler32(&raw).to_be_bytes());
    palette_png.extend_from_slice(&png_chunk(b"IDAT", &zlib));
    palette_png.extend_from_slice(&png_chunk(b"IEND", &[]));
    let palette_path = temp.path().join("palette.png");
    write_file(&palette_path, &palette_png);
    let opaque_icon = temp.path().join("opaque.png");
    write_file(&opaque_icon, &encode_test_png(1, 1, 6, &[0, 0, 255, 255]));
    let blended =
        blend_icon_over_base_files(&palette_path, &opaque_icon, 1, 1).expect("palette PNG blend");
    assert_eq!(blended, vec![0, 0, 255, 255]);

    // Shipped fixtures: res/icon_empty.bmp + a real PNG icon and a DDS icon.
    let root = modtool_root();
    let shipped_base = root.join("res/icon_empty.bmp");
    let shipped_png =
        root.join("EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate.png");
    let shipped_dds =
        root.join("EditorFiles/ResearchFeature/data/modgraphics/icons/icon_chocolate_0.dds");
    if shipped_base.is_file() && shipped_png.is_file() {
        let png_blend =
            blend_icon_over_base_files(&shipped_base, &shipped_png, 32, 32).expect("shipped PNG");
        assert_eq!(png_blend.len(), 32 * 32 * 4);
        assert!(
            png_blend
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
    }
    if shipped_base.is_file() && shipped_dds.is_file() {
        let dds_blend =
            blend_icon_over_base_files(&shipped_base, &shipped_dds, 32, 32).expect("shipped DDS");
        assert_eq!(dds_blend.len(), 32 * 32 * 4);
        assert!(
            dds_blend
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
        assert!(
            dds_blend
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[..3] != [255, 255, 255]),
            "DDS icon changed the white icon_empty base"
        );
    }

    // Missing / undecodable / unsupported inputs return honest errors.
    let missing = temp.path().join("missing.bmp");
    let err = blend_icon_over_base_files(&missing, &icon_png, 32, 32).unwrap_err();
    assert!(
        matches!(err, IconLibraryError::Io { ref path, .. } if path == &missing),
        "{err}"
    );
    let missing_icon = temp.path().join("missing_icon.png");
    let err = blend_icon_over_base_files(&base_bmp, &missing_icon, 32, 32).unwrap_err();
    assert!(
        matches!(err, IconLibraryError::Io { ref path, .. } if path == &missing_icon),
        "{err}"
    );
    let bad_png = temp.path().join("bad.png");
    write_file(&bad_png, b"not an image");
    let err = blend_icon_over_base_files(&base_bmp, &bad_png, 32, 32).unwrap_err();
    assert!(
        matches!(err, IconLibraryError::Image { ref path, .. } if path == &bad_png),
        "{err}"
    );
    let corrupt_png = temp.path().join("corrupt.png");
    let mut corrupt = b"\x89PNG\r\n\x1a\n".to_vec();
    corrupt.extend_from_slice(&png_chunk(b"IHDR", &[0u8; 13]));
    write_file(&corrupt_png, &corrupt);
    let err = blend_icon_over_base_files(&base_bmp, &corrupt_png, 32, 32).unwrap_err();
    assert!(matches!(err, IconLibraryError::Image { .. }), "{err}");
    let err = blend_icon_over_base_files(&base_bmp, &icon_png, 0, 32).unwrap_err();
    assert!(matches!(err, IconLibraryError::Image { .. }), "{err}");
    // Compressed BMP is rejected by the minimal decoder.
    let compressed_bmp = temp.path().join("compressed.bmp");
    let mut bmp = encode_test_bmp(2, 2, [255, 0, 0]);
    bmp[30..34].copy_from_slice(&1u32.to_le_bytes());
    write_file(&compressed_bmp, &bmp);
    let err = blend_icon_over_base_files(&compressed_bmp, &icon_png, 2, 2).unwrap_err();
    assert!(matches!(err, IconLibraryError::Image { .. }), "{err}");
}
