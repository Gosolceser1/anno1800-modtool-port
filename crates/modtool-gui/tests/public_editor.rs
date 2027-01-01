//! The Public editor in a real window (`PUBLIC_EDITOR`, 73862): loading,
//! changing and saving buildings of the game.

use std::path::Path;

use modtool_core::asset_xml::Document;
use modtool_features::editors::TerrainType;
use modtool_features::public::Resolver;
use modtool_gui::editors::public::PublicApp;
use modtool_gui::program::app::{EditorKind, LaunchOptions};
use modtool_gui::ui::form::Lang;

fn options() -> LaunchOptions {
    LaunchOptions {
        editor: EditorKind::Public,
        lang: Lang::English,
        auto_close_ms: Some(120_000),
        ..Default::default()
    }
}

fn check_texts(app: &PublicApp, texts: &[(&str, &str)]) {
    for (var, text) in texts {
        assert_eq!(app.test_form().text(var), *text, "{var}");
    }
}

fn check_visible(app: &PublicApp, visible: &[&str], hidden: &[&str]) {
    for var in visible {
        assert!(app.test_form().is_visible_var(var), "{var} is shown");
    }
    for var in hidden {
        assert!(!app.test_form().is_visible_var(var), "{var} is hidden");
    }
}

fn export(app: &mut PublicApp, path: &Path) -> String {
    let status = app.test_export_to(path).expect("export status");
    assert!(status.contains("export_ok: true"), "{status}");
    let xml = std::fs::read_to_string(path).expect("exported file");
    Document::parse(&xml).expect("well-formed export");
    xml
}

#[test]
fn starts_without_game_data() {
    let mut opts = options();
    opts.no_load = true;
    opts.auto_close_ms = Some(80);
    let mut app = PublicApp::new(opts).expect("window");
    assert_eq!(app.run_loop(), None);
    check_texts(
        &app,
        &[
            ("$LBTOP", "Public Editor"),
            ("$CMENUPOSITION", "after"),
            ("$CBTERRAINTYPE", "Solid ground"),
            ("$IBUILDMENUGUID", "25000189"),
            ("$BTBUILDMENU", "Farmers"),
            ("$LBLSERVICE1", "Illness"),
        ],
    );
    check_visible(
        &app,
        &["$LTARGETLIST", "$BTTARGETDEF"],
        &[
            "$LBLWAREHOUSE1",
            "$LBLDISTANCE",
            "$LBLRESOLVER",
            "$SHIPYARD[0]",
        ],
    );
    assert_eq!(app.test_model(), None);
}

#[test]
fn loads_changes_and_saves_buildings() {
    let mut opts = options();
    opts.guid = Some("1010516".to_owned());
    opts.exit_after_bind = true;
    let mut app = PublicApp::new(opts).expect("window");
    app.run_loop();
    let Some(guildhouse) = app.test_model() else {
        eprintln!("no assets.xml, skipped");
        return;
    };
    let folder = tempfile::tempdir().expect("temp folder");
    let file = folder.path().join("export.xml");

    // Trade Union
    check_texts(
        &app,
        &[
            ("$INAME", "Trade Union"),
            ("$IGUID", "1010516"),
            ("$IGUID_D", "118031"),
            ("$BTTEMPLATE", "Guildhouse"),
            ("$IFULLSATISFACTIONDISTANCE", "15"),
            ("$INOSATISFACTIONDISTANCE", "3"),
            ("$LBLFULLSATISFACTIONDISTANCE", "Item effect range"),
            ("$LBLWAREHOUSE3", "Allow overlapping"),
            ("$LBLDISTANCE", "Properties"),
            ("$IAMOUNT1", "2500"),
            ("$IMAINTENANCEGUID1", "1010017"),
            ("$IMAINTENANCEAMOUNT1", "50"),
        ],
    );
    check_visible(
        &app,
        &["$CWAREHOUSE3", "$PCULTURE"],
        &["$IWAREHOUSE3", "$BTOUTPUT"],
    );
    assert_eq!(app.test_form().listview_count("$LBUILDMENULIST"), 1);
    // 73890: no row is chosen, the button says "after".
    assert_eq!(app.test_form().listview_selected("$LBUILDMENULIST"), None);
    check_texts(
        &app,
        &[("$CMENUPOSITION", "after"), ("$IBUILDMENUGUID", "25000189")],
    );

    // A saved building without changes keeps its values and its text GUID.
    let xml = export(&mut app, &file);
    assert!(xml.contains("<ModOp GUID='1010516' Type=\"replace\" Path=\"/\">"));
    assert!(xml.contains("<InfoDescription>118031</InfoDescription>"));
    // No trigger was chosen, so the building keeps the one of the game; the
    // original writes "always" here (60734).
    assert!(!xml.contains("GUID='130248'"), "{xml}");
    assert!(xml.contains("<ModToolTrigger>0;;;;;;;;</ModToolTrigger>"));
    assert!(
        xml.contains("<ModToolRegions>Moderate</ModToolRegions>"),
        "{xml}"
    );
    // Replacing itself in the menu is no change (54588).
    assert!(!xml.contains("<ModToolMenu>"), "{xml}");

    // Changes in the controls reach the file.
    let form = app.test_form();
    form.set_text("$IFULLSATISFACTIONDISTANCE", "25");
    form.set_text("$IAMOUNT2", "30");
    form.set_text("$INOSATISFACTIONDISTANCE", "2");
    form.set_checked("$CWAREHOUSE3", true);
    form.set_text("$IDESC", "Our own text.");
    form.set_text("$INAME", "Our Union");
    app.test_set_picker_result("193400");
    app.test_click("$BTADDTARGETGROUP");
    let xml = export(&mut app, &file);
    for part in [
        "<SocketScopeRadius>25</SocketScopeRadius>",
        "<SocketCount>2</SocketCount>",
        "<SocketScopeRadiusOverlapCategory>none</SocketScopeRadiusOverlapCategory>",
        "<ForwardEffectRange>25</ForwardEffectRange>",
        "<Name>Our Union</Name>",
    ] {
        assert!(xml.replace('\'', "\"").contains(part), "{part}\n{xml}");
    }
    // The building is put into the chosen pool. Pools that get the same content share one
    // operation with a list of GUIDs, so the pool may stand among others the building has
    // from the files of the program.
    let doc = Document::parse(&xml).expect("well-formed export");
    let names =
        |text: &str, separator: char| text.split(separator).any(|one| one.trim() == "193400");
    let put_in = doc.descendants_named(doc.root(), "ModOp").any(|op| {
        let to_pool = doc
            .attr(op, "Path")
            .is_some_and(|path| path.ends_with("EffectTargetGUIDs"));
        to_pool && doc.attr(op, "GUID").is_some_and(|guids| names(&guids, ','))
    });
    assert!(put_in, "{xml}");
    let listed = doc
        .descendants_named(doc.root(), "ModToolEffectList")
        .any(|list| names(&doc.text_content(list).unwrap_or_default(), ';'));
    assert!(listed, "{xml}");
    let text_guid = app.test_form().text("$IGUID_D");
    assert_ne!(text_guid, "118031");
    export(&mut app, &file);
    assert_eq!(app.test_form().text("$IGUID_D"), text_guid, "one text GUID");

    // The other regions use other materials and workers.
    assert!(app.test_bind_guid("1010516"));
    assert_eq!(app.test_model().as_ref(), Some(&guildhouse), "loaded again");
    let costs = |app: &PublicApp| app.test_model().unwrap().costs.map(|cost| cost.guid);
    let before = costs(&app);
    assert!(before.iter().any(|guid| guid == "1010196"));
    app.test_form().set_checked("$CAFRICA", true);
    app.test_click("$CAFRICA");
    assert!(costs(&app).iter().any(|guid| guid == "114356"));
    app.test_form().set_checked("$CAFRICA", false);
    app.test_click("$CAFRICA");
    assert_eq!(costs(&app), before);

    // Products, model and sound
    app.test_set_picker_result("1010196");
    app.test_click("$BTMAINTENANCE2");
    check_texts(
        &app,
        &[
            ("$IMAINTENANCEGUID2", "1010196"),
            ("$IMAINTENANCEAMOUNT2", "250"),
        ],
    );
    app.test_set_picker_result("Townhall");
    app.test_click("$BTCHOOSEINFLUENCECOSTTYPE");
    check_texts(&app, &[("$BTCHOOSEINFLUENCECOSTTYPE", "Townhall")]);
    app.test_set_picker_result("100438");
    app.test_click("$BTMODEL");
    check_texts(&app, &[("$BTMODEL", "Schooner"), ("$IMODELGUID", "100438")]);
    app.test_click("$BTMODELDEF");
    check_texts(&app, &[("$IMODELGUID", "1010516")]);
    app.test_set_picker_result("1010192");
    app.test_click("$BTSOUND");
    app.test_click("$BTSOUNDDEF");
    check_texts(&app, &[("$ISOUNDGUID", "1010516")]);

    // A new object: own GUIDs, placed before the original
    app.test_clone("Second Union");
    let model = app.test_model().unwrap();
    assert_eq!(model.name, "Second Union");
    assert!(model.guid.starts_with("14000000"), "{}", model.guid);
    assert_ne!(model.guid, model.description_guid);
    assert_eq!(
        app.test_form().listview_cell("$LBUILDMENULIST", 0, 1),
        "before"
    );
    let xml = export(&mut app, &file);
    assert!(xml.contains("GUID='114341' Type=\"addNextSibling\""));
    assert!(xml.contains("<ModToolMenu>prev;"), "{xml}");
    assert!(xml.contains("addPrevSibling"), "{xml}");
    assert_eq!(
        app.test_model().unwrap().description_guid,
        model.description_guid
    );

    // Warehouse
    assert!(app.test_bind_guid("1010371"));
    check_texts(
        &app,
        &[
            ("$LBLWAREHOUSE1", "Storage bonus"),
            ("$LBLWAREHOUSE3", "Current tier"),
            ("$IWAREHOUSE3", "1"),
            ("$IWAREHOUSEUPGRADEGUID", "100516"),
            ("$IWAREHOUSEUPGRADE", "Medium Warehouse"),
            ("$IPICKINGASSET", "---"),
        ],
    );
    check_visible(
        &app,
        &["$IWAREHOUSENEXT", "$PCULTURE"],
        &["$CWAREHOUSE3", "$LBLDISTANCE"],
    );
    app.test_click("$IWAREHOUSENEXT");
    check_texts(&app, &[("$IGUID", "100516")]);
    assert!(app.test_bind_guid("601463"));
    assert!(!app.test_form().is_enabled_var("$IWAREHOUSE2"));

    // Police: one kind of unit, one to five of them
    assert!(app.test_bind_guid("1010462"));
    check_texts(
        &app,
        &[
            ("$BTSERVICEVALUE3", "-7"),
            ("$BTSERVICEDISTANCE3", "15"),
            ("$IRESOLVERCOUNT", "1"),
        ],
    );
    check_visible(&app, &["$CPOLICE", "$LBLSERVICE5"], &["$BTOUTPUT"]);
    assert!(app.test_form().is_checked("$CPOLICE"));
    app.test_right_click("$IRESOLVERCOUNT");
    check_texts(&app, &[("$IRESOLVERCOUNT", "1")]);
    app.test_click("$CFIRE");
    assert_eq!(app.test_model().unwrap().resolver, Some(Resolver::Fire));
    let mode = app.test_form().is_checked("$CTRIGGERTRUE");
    app.test_form().set_checked("$CTRIGGERTRUE", true);
    app.test_click("$CTRIGGERTRUE");
    assert!(
        app.test_form().is_checked("$CFIRE"),
        "groups do not disturb each other {mode}"
    );
    assert!(export(&mut app, &file).contains("<ResolverUnit>100579</ResolverUnit>"));

    // Shipyard: insert, move, remove, restore
    assert!(app.test_bind_guid("1010520"));
    check_visible(&app, &["$SHIPYARD[8]", "$CNEEDSPOWER"], &["$PCULTURE"]);
    let ships = app.test_model().unwrap().ships;
    assert_eq!(ships.len(), 6);
    app.test_click("$SHIPYARD[1]");
    app.test_yard_menu("$YARDMENULEFT");
    let moved = app.test_model().unwrap().ships;
    assert_eq!((&moved[0], &moved[1]), (&ships[1], &ships[0]));
    app.test_yard_menu("$YARDMENURIGHT");
    assert_eq!(app.test_model().unwrap().ships, ships);
    app.test_set_picker_result("100440");
    app.test_yard_menu("$YARDMENUADD");
    assert_eq!(app.test_model().unwrap().ships[1], "100440");
    app.test_yard_menu("$YARDMENUREMOVE");
    assert_eq!(app.test_model().unwrap().ships, ships);
    app.test_set_picker_result("100440");
    app.test_click("$SHIPYARD[8]");
    let added = app.test_model().unwrap().ships;
    assert_eq!((added.len(), added[6].as_str()), (7, "100440"));
    assert_eq!(app.test_form().text("$SHIPYARD[6]"), "100440");
    app.test_click("$BTRESTOREYARD");
    assert_eq!(app.test_model().unwrap().ships, ships);

    // Power plant, heater, culture, pub, research
    assert!(app.test_bind_guid("100780"));
    check_visible(&app, &["$BTINPUT1", "$BTSTORAGE1", "$BTOUTPUTPOWER"], &[]);
    check_texts(&app, &[("$IOUTPUTGUID", "1010566"), ("$BTSTORAGE1", "100")]);
    assert!(app.test_bind_guid("114751"));
    check_texts(&app, &[("$LBLFULLSATISFACTIONDISTANCE", "Heat range")]);
    check_visible(
        &app,
        &["$BTOUTPUT"],
        &["$INOSATISFACTIONDISTANCE", "$BTOUTPUTPOWER"],
    );
    assert!(app.test_model().unwrap().regions.arctic);
    assert!(app.test_bind_guid("1010470"));
    check_texts(
        &app,
        &[
            ("$EFFLABEL", "Modules"),
            ("$INOSATISFACTIONDISTANCE", "500"),
        ],
    );
    assert!(app.test_form().has_tip("$INOSATISFACTIONDISTANCE"));
    assert!(app.test_bind_guid("1010358"));
    check_texts(
        &app,
        &[
            ("$IOUTPUTGUID", "1010349"),
            ("$IFULLSATISFACTIONDISTANCE", "30"),
            ("$INOSATISFACTIONDISTANCE", "60"),
            ("$IDESC", ""),
        ],
    );
    assert!(app.test_form().text("$IGUID_D").starts_with("14000000"));
    assert!(app.test_bind_guid("118938"));
    check_visible(&app, &[], &["$LTARGETLIST", "$EFFLABEL"]);

    // Terrain: only buildings at the water have a choice for the ground
    assert!(app.test_bind_guid("1010516"));
    assert!(!app.test_form().is_enabled_var("$CADDDECAL"));
    assert_eq!(app.test_model().unwrap().terrain, TerrainType::Terrain);

    // Quick file, then another editor's object
    app.test_set_quick_root(&folder.path().join("quicksave"));
    app.test_form().set_text("$INAME", "Quick Union");
    app.test_quick_save();
    app.test_form().set_text("$INAME", "Changed");
    app.test_quick_load();
    assert_eq!(app.test_model().unwrap().name, "Quick Union");
    app.test_load_finder_result("110936");
    assert_eq!(app.run_loop(), Some(EditorKind::Item));
    assert_eq!(
        modtool_gui::program::app::take_pending_load_guid().as_deref(),
        Some("110936")
    );
}

#[test]
fn city_institution_building_advanced_opens_finds_and_saves() {
    let dir = tempfile::tempdir().expect("temp folder");
    let assets = dir.path().join("assets.xml");
    std::fs::write(
        &assets,
        r#"<?xml version="1.0" encoding="utf-8"?><AssetList><Assets>
<Asset><Template>Guildhouse</Template><Values><Standard><GUID>1010516</GUID><Name>Union</Name><InfoDescription>1400000001</InfoDescription></Standard><Building><AssociatedRegions>Moderate</AssociatedRegions></Building><ItemContainer><SocketScopeRadius>15</SocketScopeRadius><SocketCount>3</SocketCount></ItemContainer></Values></Asset>
<Asset><Template>CityInstitutionBuildingAdvanced</Template><Values><Standard><GUID>6353</GUID><Name>Police HQ</Name><InfoDescription>1400000002</InfoDescription></Standard><Building><AssociatedRegions>Colony01</AssociatedRegions></Building><IncidentResolver><ResolverUnitCount>2</ResolverUnitCount><ResolverUnit>100583</ResolverUnit></IncidentResolver></Values></Asset>
</Assets></AssetList>"#,
    )
    .expect("write assets");
    let texts = dir.path().join("texts_english.xml");
    std::fs::write(
        &texts,
        "<TextExport><Texts><Text><GUID>1010516</GUID><Text>Union</Text></Text><Text><GUID>6353</GUID><Text>Police HQ</Text></Text><Text><GUID>1400000001</GUID><Text>Union text</Text></Text><Text><GUID>1400000002</GUID><Text>Police text</Text></Text></Texts></TextExport>",
    )
    .expect("write texts");
    let editor_files = dir.path().join("EditorFiles");
    std::fs::create_dir_all(&editor_files).expect("folder");
    let opts = LaunchOptions {
        assets: Some(assets),
        texts: Some(texts),
        editor_files: Some(editor_files),
        guid: Some("1010516".to_owned()),
        exit_after_bind: true,
        ..options()
    };
    let mut app = PublicApp::new(opts).expect("window");
    app.run_loop();
    assert_eq!(app.test_model().expect("model").guid, "1010516");
    app.test_load_finder_result("6353");
    assert_eq!(app.test_model().expect("model").guid, "6353");
    assert_eq!(
        app.test_model().expect("model").template,
        "CityInstitutionBuildingAdvanced"
    );
    assert_eq!(
        app.test_form().text("$BTTEMPLATE"),
        "CityInstitutionBuildingAdvanced"
    );
    let file = dir.path().join("export.xml");
    let status = app.test_export_to(&file).expect("status");
    assert!(status.contains("export_ok: true"), "{status}");
    let xml = std::fs::read_to_string(&file).expect("exported");
    assert!(
        xml.contains("<Template>CityInstitutionBuildingAdvanced</Template>"),
        "{xml}"
    );
    assert!(xml.contains("<GUID>6353</GUID>"), "{xml}");
    assert!(
        xml.contains("<ResolverUnitCount>2</ResolverUnitCount>"),
        "{xml}"
    );
    assert!(xml.contains("<ResolverUnit>100583</ResolverUnit>"), "{xml}");
}

#[test]
fn guildhouse_keeps_the_game_spelling_of_influence_cost_type() {
    let dir = tempfile::tempdir().expect("temp folder");
    let assets = dir.path().join("assets.xml");
    std::fs::write(
        &assets,
        r#"<?xml version="1.0" encoding="utf-8"?><AssetList><Assets>
<Asset><Template>Guildhouse</Template><Values><Standard><GUID>1010516</GUID><Name>guild_house</Name><InfoDescription>1400000001</InfoDescription></Standard><Building><AssociatedRegions>Moderate</AssociatedRegions></Building><Cost><InfluenceCostType>GuildHouse</InfluenceCostType></Cost><ItemContainer><SocketScopeRadius>20</SocketScopeRadius><SocketCount>3</SocketCount></ItemContainer></Values></Asset>
</Assets></AssetList>"#,
    )
    .expect("write assets");
    let texts = dir.path().join("texts_english.xml");
    std::fs::write(
        &texts,
        "<TextExport><Texts><Text><GUID>1010516</GUID><Text>Trade Union</Text></Text><Text><GUID>1400000001</GUID><Text>Union text</Text></Text></Texts></TextExport>",
    )
    .expect("write texts");
    let editor_files = dir.path().join("EditorFiles");
    std::fs::create_dir_all(&editor_files).expect("folder");
    let opts = LaunchOptions {
        assets: Some(assets),
        texts: Some(texts),
        editor_files: Some(editor_files),
        guid: Some("1010516".to_owned()),
        exit_after_bind: true,
        ..options()
    };
    let mut app = PublicApp::new(opts).expect("window");
    app.run_loop();
    assert_eq!(app.test_model().expect("model").guid, "1010516");
    check_texts(&app, &[("$BTCHOOSEINFLUENCECOSTTYPE", "GuildHouse")]);
    app.test_set_picker_result("Guildhouse");
    app.test_click("$BTCHOOSEINFLUENCECOSTTYPE");
    check_texts(&app, &[("$BTCHOOSEINFLUENCECOSTTYPE", "GuildHouse")]);
    let file = dir.path().join("export.xml");
    let xml = export(&mut app, &file);
    assert!(
        xml.contains("<InfluenceCostType>GuildHouse</InfluenceCostType>"),
        "{xml}"
    );
    assert!(!xml.contains("<InfluenceCostType>Guildhouse</InfluenceCostType>"));
}

#[test]
fn saved_building_is_a_complete_mod() {
    let mut opts = options();
    opts.guid = Some("1010371".to_owned());
    opts.exit_after_bind = true;
    let mut app = PublicApp::new(opts).expect("window");
    app.run_loop();
    if app.test_model().is_none() {
        eprintln!("no assets.xml, skipped");
        return;
    }
    let root = tempfile::tempdir().expect("temp folder");
    app.test_set_export_root(root.path());
    app.test_clone("Big Depot");
    app.test_form().set_text("$IDESC", "Stores a lot.");
    let request = app.build_create_mod_request().expect("request");
    let model = app.test_model().unwrap();
    assert!(request.collector.contains(&model.guid) || !request.collector.contains("object name"));
    let built = modtool_features::export::build_mod(&request.export).expect("mod");
    let assets = built
        .mod_dir
        .join("data/config/export/main/asset/assets.xml");
    let xml = std::fs::read_to_string(assets).expect("assets.xml");
    assert!(xml.contains(&format!("<GUID>{}</GUID>", model.guid)));
    assert!(built.mod_dir.starts_with(root.path().join("new_mods")));
    let tag = std::fs::read_to_string(built.mod_dir.join("modtool.tag")).expect("modtool.tag");
    assert_eq!(tag.lines().nth(1), Some("Public"));
    let texts =
        std::fs::read_to_string(built.mod_dir.join("data/config/gui/texts_english.xml")).unwrap();
    assert!(
        texts.contains("Big Depot") && texts.contains("Stores a lot."),
        "{texts}"
    );
}
