//! Real Win32 end-to-end tests of the native Public buildings editor
//! (`PublicApp`): catalog binding, `UPDATEPUBLICGUI` visibility profiles,
//! edits, description GUID allocation, ModOps XML export and cloning.

use std::path::Path;

use modtool_core::asset_xml::Document;
use modtool_gui::app::{EditorKind, LaunchOptions};
use modtool_gui::form::Lang;
use modtool_gui::public_app::PublicApp;

fn options() -> LaunchOptions {
    LaunchOptions {
        editor: EditorKind::Public,
        lang: Lang::English,
        auto_close_ms: Some(120_000),
        ..Default::default()
    }
}

fn report_line<'a>(report: &'a str, prefix: &str) -> Option<&'a str> {
    report.lines().find(|line| line.starts_with(prefix))
}

fn has_line(report: &str, expected: &str) -> bool {
    report.lines().any(|line| line == expected)
}

/// The TSV child-control line for an AutoIt variable (`$NAME`).
fn control_line<'a>(report: &'a str, var: &str) -> &'a str {
    let needle = format!("\t{var}\tclass=");
    report
        .lines()
        .find(|line| line.contains(&needle))
        .unwrap_or_else(|| panic!("control {var} not found in report"))
}

fn assert_control_text(report: &str, var: &str, text: &str) {
    let line = control_line(report, var);
    let expected = format!("text={text:?}");
    assert!(
        line.contains(&expected),
        "{var} expected {expected}, got: {line}"
    );
}

fn assert_control_visible(report: &str, var: &str, expected: bool) {
    let line = control_line(report, var);
    let actual = line.contains("\tvisible=true\t");
    assert_eq!(
        actual, expected,
        "{var} visibility expected {expected}: {line}"
    );
}

fn assert_export_ok(status: &str, path: &Path) {
    assert!(
        status.contains(&format!("export_path: {}", path.display())),
        "{status}"
    );
    assert!(status.contains("export_ok: true"), "{status}");
}

#[test]
fn public_app_initialises_without_catalog() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report_path = dir.path().join("public-noload.txt");
    let mut opts = options();
    opts.no_load = true;
    opts.auto_close_ms = Some(80);
    opts.dump_report = Some(report_path.clone());
    let mut app = PublicApp::new(opts).expect("PublicApp::new");
    assert_eq!(app.run_loop(), None);
    assert_eq!(app.test_form().text("$LBTOP"), "Public Editor");
    assert_eq!(app.test_form().text("$DEFPUBLIC"), "Public buildings");
    assert_eq!(app.test_form().text("$CMENUPOSITION"), "after");
    // Terrain combo items (PUBLIC_EDITOR 73878-73881).
    assert_eq!(app.test_form().text("$CBTERRAINTYPE"), "Solid ground");
    assert_eq!(app.test_form().combo_selected("$CBTERRAINTYPE"), Some(0));
    // Default host menu 25000189 (TEXTFORID = "Farmers") with real
    // BuildMenus entries.
    assert_eq!(app.test_form().text("$IBUILDMENUGUID"), "25000189");
    assert_eq!(app.test_form().text("$BTBUILDMENU"), "Farmers");

    let report = std::fs::read_to_string(&report_path).expect("report written");
    assert!(has_line(&report, "editor: Public (Public)"));
    assert!(has_line(&report, "assets_loaded: false"));
    assert!(has_line(&report, "main_child_windows: 291"));
    assert!(has_line(&report, "cm_position_state: 1"));
    assert!(has_line(&report, "cm_position_text: after"));
    assert!(has_line(&report, "build_mode: After"));
    assert!(has_line(&report, "build_preview_enabled: false"));
    assert!(has_line(&report, "build_preview_menu: 25000189"));
    assert!(has_line(&report, "build_preview_scroll: 0"));
    assert!(has_line(&report, "build_preview_selected: None"));
    let entries: usize = report_line(&report, "build_preview_entries: ")
        .expect("preview entries line")
        .trim_start_matches("build_preview_entries: ")
        .parse()
        .expect("preview entry count");
    assert!(entries > 10, "expected a populated Farmers menu: {entries}");
    assert!(has_line(&report, "warehouse2_enabled: label=1 input=1"));
    // UPDATEPUBLICGUI baseline for an unknown template: optional panels hidden,
    // effect list visible, assembly hidden.
    assert_control_visible(&report, "$LBTOP", true);
    assert_control_text(&report, "$LBTOP", "Public Editor");
    assert_control_visible(&report, "$LBLWAREHOUSE1", false);
    assert_control_visible(&report, "$LBLDISTANCE", false);
    assert_control_visible(&report, "$LBLRESOLVER", false);
    assert_control_visible(&report, "$IFULLSATISFACTIONDISTANCE", false);
    assert_control_visible(&report, "$BTOUTPUT", false);
    assert_control_visible(&report, "$PCULTURE", false);
    assert_control_visible(&report, "$LBYARD", false);
    assert_control_visible(&report, "$SHIPYARD[0]", false);
    assert_control_visible(&report, "$CNEEDSPOWER", false);
    assert_control_visible(&report, "$LTARGETLIST", true);
    assert_control_text(&report, "$EFFLABEL", "");
    assert!(!report.contains("# bound editor model"));
    // The built-in build menu preview is populated (BMP fallback artwork).
    assert_control_text(&report, "$MENUARR[1]", &app.test_form().text("$MENUARR[1]"));
    assert!(!app.test_form().text("$MENUARR[1]").is_empty());
}

#[test]
fn public_app_binds_profiles_and_exports_existing_asset() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report_path = dir.path().join("public-report.txt");
    let mut opts = options();
    opts.exit_after_bind = true;
    opts.dump_report = Some(report_path.clone());
    let mut app = PublicApp::new(opts).expect("PublicApp::new");
    assert_eq!(app.run_loop(), None);

    // ---- 1. Default asset: Guildhouse 1010516 ---------------------------
    let report = std::fs::read_to_string(&report_path).expect("report written");
    assert!(has_line(&report, "editor: Public (Public)"));
    assert!(has_line(&report, "assets_loaded: true"));
    assert!(has_line(&report, "main_child_windows: 291"));
    assert!(has_line(&report, "guid: 1010516"));
    assert!(has_line(&report, "name: Trade Union"));
    assert!(has_line(&report, "template: Guildhouse"));
    assert!(has_line(&report, "family: GuildhouseLike"));
    assert!(has_line(&report, "description_guid: 118031"));
    assert!(has_line(
        &report,
        "description: Only useful if equipped with items. Attach items here to provide bonuses to production."
    ));
    assert!(has_line(
        &report,
        "icon_filename: Some(\"data/ui/2kimages/main/3dicons/icon_guildhouse.png\")"
    ));
    assert!(has_line(&report, "region: Moderate"));
    assert!(has_line(&report, "terrain: None (combo 0)"));
    assert!(has_line(&report, "add_decal: false"));
    assert!(has_line(&report, "influence_cost_type: None"));
    assert!(has_line(&report, "influence_cost_points: None"));
    assert!(has_line(&report, "costs: 6"));
    assert!(has_line(
        &report,
        "cost[0]: ingredient=Some(\"1010017\") amount=Some(\"2500\")"
    ));
    assert!(has_line(
        &report,
        "cost[1]: ingredient=Some(\"1010196\") amount=Some(\"25\")"
    ));
    assert!(has_line(
        &report,
        "cost[3]: ingredient=Some(\"1010218\") amount=None"
    ));
    assert!(has_line(&report, "maintenances: 1"));
    assert!(has_line(
        &report,
        "maintenance[0]: product=Some(\"1010017\") amount=Some(\"50\") inactive_amount=Some(\"25\")"
    ));
    assert!(has_line(&report, "storage_max: None"));
    assert!(has_line(
        &report,
        "full_satisfaction_distance: Some(\"15\")"
    ));
    assert!(has_line(&report, "no_satisfaction_distance: Some(\"3\")"));
    assert!(has_line(&report, "resolver_kind: None"));
    assert!(has_line(&report, "overlap_none: false"));
    assert!(has_line(&report, "culture_kind: Zoo"));
    assert!(has_line(&report, "model_guid_control: 1010516"));
    assert!(has_line(&report, "model_label: Trade Union"));
    assert!(has_line(&report, "model_guid: Some(\"1010516\")"));
    assert!(has_line(
        &report,
        "model_filename: Some(\"data/graphics/buildings/special/guild_house/guild_house.cfg\")"
    ));
    assert!(has_line(&report, "build_menu_rows: 3"));
    assert!(has_line(&report, "effect_lists: []"));
    assert!(has_line(&report, "trigger_mode: Population"));
    assert!(
        report_line(&report, "trigger_targets: ")
            .expect("trigger targets")
            .contains("guid: \"15000001\"")
    );
    assert!(has_line(&report, "is_new: false"));
    assert!(has_line(&report, "cloned: false"));

    // GUI state: build mode replace (3 menu rows), trigger mode Population,
    // target "Workers"/"1"/"15000001".
    assert!(has_line(&report, "build_mode: Replace"));
    assert!(has_line(&report, "cm_position_state: 2"));
    assert!(has_line(&report, "cm_position_text: replace"));
    assert!(has_line(
        &report,
        "radios: trigger_true=0 trigger_population=1 trigger_object=0 trigger_unlock=0 hospital=0 fire=0 police=0 polar=0"
    ));
    assert!(has_line(
        &report,
        "checkboxes: moderate=1 colony01=0 arctic=0 africa=0 add_decal=0 overlap=0 needs_power=0 decal_enabled=0"
    ));
    assert!(has_line(&report, "terrain_combo_selected: Some(0)"));
    assert!(has_line(&report, "build_menu_list_rows: 3"));
    assert!(
        report_line(&report, "build_menu_list_row[0]: ")
            .expect("build menu row 0")
            .contains("\"25000190\"")
    );
    assert!(has_line(
        &report,
        "trigger_target[unhide_population]: label=\"Workers\" amount=\"1\" guid=\"15000001\""
    ));
    assert!(has_line(
        &report,
        "trigger_target[unlock_population]: label=\"Workers\" amount=\"1\" guid=\"15000001\""
    ));

    // Controls driven from the model/profile (`UPDATEPUBLICGUI` Guildhouse).
    assert_control_text(&report, "$IGUID", "1010516");
    assert_control_text(&report, "$IGUID_D", "118031");
    assert_control_text(&report, "$INAME", "Trade Union");
    assert_control_text(&report, "$BTTEMPLATE", "Guildhouse");
    assert_control_text(
        &report,
        "$IDESC",
        "Only useful if equipped with items. Attach items here to provide bonuses to production.",
    );
    assert_control_visible(&report, "$PCULTURE", true);
    assert_control_visible(&report, "$LBLDISTANCE", true);
    assert_control_text(&report, "$LBLDISTANCE", "Properties");
    assert_control_visible(&report, "$LBLFULLSATISFACTIONDISTANCE", true);
    assert_control_text(&report, "$LBLFULLSATISFACTIONDISTANCE", "Item effect range");
    assert_control_visible(&report, "$IFULLSATISFACTIONDISTANCE", true);
    assert_control_text(&report, "$IFULLSATISFACTIONDISTANCE", "15");
    assert_control_visible(&report, "$LBLNOSATISFACTIONDISTANCE", true);
    assert_control_text(
        &report,
        "$LBLNOSATISFACTIONDISTANCE",
        "Socket count (max. 4)",
    );
    assert_control_visible(&report, "$INOSATISFACTIONDISTANCE", true);
    assert_control_text(&report, "$INOSATISFACTIONDISTANCE", "3");
    assert_control_visible(&report, "$LBLWAREHOUSE3", true);
    assert_control_text(&report, "$LBLWAREHOUSE3", "Allow overlapping");
    assert_control_visible(&report, "$CWAREHOUSE3", true);
    // Guildhouse-like profile hides $EFFLABEL (UPDATEPUBLICGUI 60184-60196
    // never shows it) but keeps the effect list visible.
    assert_control_visible(&report, "$EFFLABEL", false);
    assert_control_text(&report, "$EFFLABEL", "");
    assert_control_visible(&report, "$LTARGETLIST", true);
    // Hidden Guildhouse panels / controls.
    assert_control_visible(&report, "$LBLWAREHOUSE1", false);
    assert_control_visible(&report, "$IWAREHOUSE1", false);
    assert_control_visible(&report, "$LBLWAREHOUSE2", false);
    assert_control_visible(&report, "$IWAREHOUSE3", false);
    assert_control_visible(&report, "$IWAREHOUSEUPGRADE", false);
    assert_control_visible(&report, "$IPICKINGASSET", false);
    assert_control_visible(&report, "$LBLRESOLVER", false);
    assert_control_visible(&report, "$CHOSPITAL", false);
    assert_control_visible(&report, "$IRESOLVERCOUNT", false);
    assert_control_visible(&report, "$LBLSERVICE1", false);
    assert_control_visible(&report, "$BTSERVICEVALUE1", false);
    assert_control_visible(&report, "$BTOUTPUT", false);
    assert_control_visible(&report, "$BTINPUT1", false);
    assert_control_visible(&report, "$BTOUTPUTPOWER", false);
    assert_control_visible(&report, "$LBYARD", false);
    assert_control_visible(&report, "$SHIPYARD[0]", false);
    assert_control_visible(&report, "$CNEEDSPOWER", false);
    assert_control_visible(&report, "$LBLWAREHOUSE4", false);
    assert_control_visible(&report, "$LBLWAREHOUSE6", false);
    assert_control_text(&report, "$BTINGREDIENT1", "");

    // ---- 2. Warehouse 1010371 (UPDATEPUBLICGUI warehouse branch) --------
    assert!(app.test_bind_guid("1010371"), "Warehouse 1010371 binds");
    let warehouse = app.test_report();
    assert!(has_line(&warehouse, "guid: 1010371"));
    assert!(has_line(&warehouse, "name: Small Warehouse"));
    assert!(has_line(&warehouse, "template: Warehouse"));
    assert!(has_line(&warehouse, "family: Warehouse"));
    assert!(has_line(&warehouse, "description_guid: 2975"));
    assert!(has_line(&warehouse, "costs: 6"));
    assert!(has_line(
        &warehouse,
        "cost[0]: ingredient=Some(\"1010017\") amount=Some(\"500\")"
    ));
    assert!(has_line(&warehouse, "maintenances: 1"));
    assert!(has_line(
        &warehouse,
        "maintenance[0]: product=Some(\"1010017\") amount=Some(\"20\") inactive_amount=Some(\"20\")"
    ));
    assert!(has_line(&warehouse, "storage_max: Some(\"0\")"));
    assert!(has_line(&warehouse, "upgrade_guid: Some(\"100516\")"));
    assert!(has_line(&warehouse, "current_tier: Some(\"1\")"));
    assert!(has_line(&warehouse, "picking_asset: None"));
    assert!(has_line(&warehouse, "build_menu_rows: 2"));
    assert!(has_line(&warehouse, "trigger_mode: Always"));
    assert!(has_line(&warehouse, "build_mode: Replace"));
    assert!(has_line(
        &warehouse,
        "radios: trigger_true=1 trigger_population=0 trigger_object=0 trigger_unlock=0 hospital=0 fire=0 police=0 polar=0"
    ));
    // Warehouse-specific controls visible, range/resolver controls hidden.
    assert_control_visible(&warehouse, "$LBLWAREHOUSE1", true);
    assert_control_text(&warehouse, "$LBLWAREHOUSE1", "Storage bonus");
    assert_control_visible(&warehouse, "$IWAREHOUSE1", true);
    assert_control_text(&warehouse, "$IWAREHOUSE1", "0");
    assert_control_visible(&warehouse, "$LBLWAREHOUSE2", true);
    assert_control_text(&warehouse, "$LBLWAREHOUSE2", "Processing queue");
    assert_control_visible(&warehouse, "$IWAREHOUSE2", true);
    assert_control_visible(&warehouse, "$LBLWAREHOUSE3", true);
    assert_control_text(&warehouse, "$LBLWAREHOUSE3", "Current tier");
    assert_control_visible(&warehouse, "$IWAREHOUSE3", true);
    assert_control_text(&warehouse, "$IWAREHOUSE3", "1");
    assert_control_visible(&warehouse, "$LBLWAREHOUSEUPGRADE", true);
    assert_control_visible(&warehouse, "$IWAREHOUSEUPGRADE", true);
    assert_control_text(&warehouse, "$IWAREHOUSEUPGRADE", "Medium Warehouse");
    assert_control_visible(&warehouse, "$IWAREHOUSENEXT", true);
    assert_control_visible(&warehouse, "$LBLPICKINGASSET", true);
    assert_control_visible(&warehouse, "$IPICKINGASSET", true);
    assert_control_text(&warehouse, "$IPICKINGASSET", "---");
    assert_control_visible(&warehouse, "$IPICKINGASSETLOAD", true);
    assert_control_visible(&warehouse, "$PCULTURE", true);
    assert_control_text(&warehouse, "$EFFLABEL", "Warehouse");
    assert_control_visible(&warehouse, "$EFFLABEL", true);
    assert_control_visible(&warehouse, "$CWAREHOUSE3", false);
    assert_control_visible(&warehouse, "$LBLDISTANCE", false);
    assert_control_visible(&warehouse, "$IFULLSATISFACTIONDISTANCE", false);
    assert_control_visible(&warehouse, "$INOSATISFACTIONDISTANCE", false);
    assert_control_visible(&warehouse, "$CHOSPITAL", false);
    assert_control_visible(&warehouse, "$BTOUTPUT", false);
    assert_control_visible(&warehouse, "$LBYARD", false);
    assert_control_visible(&warehouse, "$IGUID", true);
    assert_control_text(&warehouse, "$IGUID", "1010371");
    assert_control_text(&warehouse, "$IGUID_D", "2975");

    // ---- 3. CityInstitution 1010462 (resolver/services) -----------------
    assert!(
        app.test_bind_guid("1010462"),
        "CityInstitution 1010462 binds"
    );
    let city = app.test_report();
    assert!(has_line(&city, "guid: 1010462"));
    assert!(has_line(&city, "name: Police Station"));
    assert!(has_line(&city, "template: CityInstitutionBuilding"));
    assert!(has_line(&city, "family: CityInstitution"));
    assert!(has_line(&city, "description_guid: 3788"));
    assert!(has_line(&city, "resolver_kind: Police"));
    assert!(has_line(&city, "resolver_unit: Some(\"100581\")"));
    assert!(has_line(&city, "resolver_unit_count: Some(\"1\")"));
    assert!(has_line(&city, "resolvable_incidents: Some(\"Riot\")"));
    assert!(has_line(
        &city,
        "service[Riot]: value=Some(\"-7\") distance=Some(\"15\")"
    ));
    assert!(has_line(
        &city,
        "radios: trigger_true=1 trigger_population=0 trigger_object=0 trigger_unlock=0 hospital=0 fire=0 police=1 polar=0"
    ));
    assert_control_text(&city, "$IGUID", "1010462");
    assert_control_text(&city, "$IGUID_D", "3788");
    assert_control_text(&city, "$INAME", "Police Station");
    assert_control_visible(&city, "$EFFLABEL", true);
    assert_control_text(&city, "$EFFLABEL", "Effect");
    assert_control_visible(&city, "$LBLRESOLVER", true);
    assert_control_visible(&city, "$CHOSPITAL", true);
    assert_control_visible(&city, "$CFIRE", true);
    assert_control_visible(&city, "$CPOLICE", true);
    assert_control_visible(&city, "$CPOLAR", true);
    assert_control_visible(&city, "$LBLRESOLVERCOUNT", true);
    assert_control_visible(&city, "$IRESOLVERCOUNT", true);
    assert_control_text(&city, "$IRESOLVERCOUNT", "1");
    assert_control_visible(&city, "$LBLSERVICE1", true);
    assert_control_visible(&city, "$LBLSERVICE5", true);
    assert_control_visible(&city, "$BTSERVICEDISTANCE0", true);
    assert_control_visible(&city, "$BTSERVICEVALUE0", true);
    assert_control_visible(&city, "$BTSERVICEDISTANCE3", true);
    assert_control_text(&city, "$BTSERVICEDISTANCE3", "15");
    assert_control_visible(&city, "$BTSERVICEVALUE3", true);
    assert_control_text(&city, "$BTSERVICEVALUE3", "-7");
    assert_control_visible(&city, "$BTSERVICEVALUE1", true);
    assert_control_text(&city, "$BTSERVICEVALUE1", "");
    assert_control_visible(&city, "$LBLWAREHOUSE1", false);
    assert_control_visible(&city, "$LBLDISTANCE", false);
    assert_control_visible(&city, "$IFULLSATISFACTIONDISTANCE", false);
    assert_control_visible(&city, "$BTOUTPUT", false);
    assert_control_visible(&city, "$PCULTURE", false);
    assert_control_visible(&city, "$LBYARD", false);

    // ---- 3b. Remaining PublicFamily profiles (same loaded catalog) ------
    // Shipyard 1010520: assembly grid + electricity checkbox.
    assert!(app.test_bind_guid("1010520"), "Shipyard 1010520 binds");
    let shipyard = app.test_report();
    assert!(has_line(&shipyard, "template: Shipyard"));
    assert!(has_line(&shipyard, "family: Shipyard"));
    assert_control_visible(&shipyard, "$LBYARD", true);
    assert_control_visible(&shipyard, "$BTRESTOREYARD", true);
    assert_control_visible(&shipyard, "$BTSHIPYARDUP", true);
    assert_control_visible(&shipyard, "$BTSHIPYARDDOWN", true);
    assert_control_visible(&shipyard, "$CNEEDSPOWER", true);
    assert_control_visible(&shipyard, "$SHIPYARD[0]", true);
    assert_control_visible(&shipyard, "$SHIPYARD[8]", true);
    assert!(!app.test_form().text("$SHIPYARD[0]").is_empty());
    let cell0 = report_line(&shipyard, "shipyard_cell[0]: ").expect("shipyard cell 0");
    assert!(cell0.contains("visible=true"), "{cell0}");
    assert!(!cell0.contains("text=\"\""), "{cell0}");
    // 6 vehicles → second row cells populated, remaining cells empty.
    assert!(!app.test_form().text("$SHIPYARD[5]").is_empty());
    assert_eq!(app.test_form().text("$SHIPYARD[6]"), "");
    assert_control_visible(&shipyard, "$IWAREHOUSE1", false);
    assert_control_visible(&shipyard, "$BTINPUT1", false);
    app.test_form().set_checked("$CNEEDSPOWER", true);
    app.test_click("$CNEEDSPOWER");
    assert!(has_line(
        &app.test_report(),
        "mandatory_industrialization: Some(true)"
    ));

    // DocklandStorageModule 601463: warehouse branch with disabled queue.
    assert!(app.test_bind_guid("601463"), "DocklandStorageModule binds");
    let dockland = app.test_report();
    assert!(has_line(&dockland, "template: DocklandStorageModule"));
    assert!(has_line(&dockland, "family: Warehouse"));
    assert!(has_line(&dockland, "warehouse2_enabled: label=0 input=0"));
    assert!(has_line(&dockland, "costs: 6"));
    assert!(has_line(
        &dockland,
        "cost[0]: ingredient=None amount=Some(\"5000\")"
    ));
    assert!(has_line(
        &dockland,
        "maintenance[0]: product=Some(\"1010017\") amount=Some(\"25\") inactive_amount=Some(\"10\")"
    ));
    assert_control_visible(&dockland, "$LBLWAREHOUSE1", true);
    assert_control_text(&dockland, "$LBLWAREHOUSE1", "Storage bonus");
    assert_control_visible(&dockland, "$LBLWAREHOUSE2", true);
    assert_control_text(&dockland, "$LBLWAREHOUSE2", "Processing queue");
    assert_control_visible(&dockland, "$IWAREHOUSE2", true);
    // Effective regional material for slot 0 (Coins / MATERIAL_MODERATE[0])
    // is shown in the hidden input (XMLGETCOSTSFARMSFACTORIES 51226-51235).
    assert_control_text(&dockland, "$IINGREDIENTGUID1", "1010017");
    assert_control_text(&dockland, "$IAMOUNT1", "5000");
    assert_control_text(&dockland, "$EFFLABEL", "Warehouse");

    // HarborDepot 1010519: warehouse branch with disabled queue.
    assert!(app.test_bind_guid("1010519"), "HarborDepot binds");
    let depot = app.test_report();
    assert!(has_line(&depot, "family: Warehouse"));
    assert!(has_line(&depot, "warehouse2_enabled: label=0 input=0"));

    // HarborLandingStage7 100519: LandingPier branch (loading speed / piers).
    assert!(app.test_bind_guid("100519"), "LandingPier binds");
    let pier = app.test_report();
    assert!(has_line(&pier, "family: LandingPier"));
    assert_control_visible(&pier, "$LBLWAREHOUSE1", true);
    assert_control_text(&pier, "$LBLWAREHOUSE1", "Loading speed");
    assert_control_visible(&pier, "$IWAREHOUSE1", true);
    assert_control_visible(&pier, "$LBLWAREHOUSE2", true);
    assert_control_text(&pier, "$LBLWAREHOUSE2", "Piers");
    assert_control_visible(&pier, "$IWAREHOUSE2", true);
    assert_control_visible(&pier, "$IWAREHOUSE3", true);
    assert_control_text(&pier, "$LBLWAREHOUSE3", "Current tier");
    assert_control_visible(&pier, "$IPICKINGASSET", true);
    assert!(has_line(&pier, "warehouse2_enabled: label=1 input=1"));
    assert_control_text(&pier, "$EFFLABEL", "Warehouse");

    // PowerplantBuilding 100780: factory input + power output + ranges.
    assert!(app.test_bind_guid("100780"), "Powerplant 100780 binds");
    let power = app.test_report();
    assert!(has_line(&power, "template: PowerplantBuilding"));
    assert!(has_line(&power, "family: Powerplant"));
    assert!(has_line(&power, "industrialization_distance: Some(\"35\")"));
    assert!(has_line(&power, "electricity_distance: None"));
    assert!(has_line(&power, "factory_input_product: Some(\"1010566\")"));
    assert!(has_line(&power, "factory_input_storage: Some(\"100\")"));
    assert!(has_line(&power, "public_service_output_product: None"));
    assert!(has_line(&power, "full_satisfaction_distance: Some(\"50\")"));
    assert!(has_line(&power, "no_satisfaction_distance: Some(\"35\")"));
    assert_control_visible(&power, "$EFFLABEL", true);
    assert_control_text(&power, "$EFFLABEL", "Inputs");
    assert_control_visible(&power, "$BTOUTPUT", true);
    assert_control_visible(&power, "$BTINPUT1", true);
    assert_control_visible(&power, "$BTSTORAGE1", true);
    assert_control_visible(&power, "$BTOUTPUTPOWER", true);
    assert_control_visible(&power, "$LBLOUTPUTPOWER", true);
    assert_control_visible(&power, "$LBLOUTPUTPOWER_TEXT1", true);
    assert_control_visible(&power, "$LBLOUTPUTPOWER_TEXT2", true);
    assert_control_visible(&power, "$LBLDISTANCE", true);
    assert_control_text(&power, "$LBLDISTANCE", "Service distance");
    assert_control_visible(&power, "$LBLFULLSATISFACTIONDISTANCE", true);
    assert_control_text(
        &power,
        "$LBLFULLSATISFACTIONDISTANCE",
        "Full satisfaction range",
    );
    assert_control_visible(&power, "$LBLNOSATISFACTIONDISTANCE", true);
    assert_control_text(&power, "$LBLNOSATISFACTIONDISTANCE", "Satisfaction range");
    assert_control_text(&power, "$IFULLSATISFACTIONDISTANCE", "50");
    assert_control_text(&power, "$INOSATISFACTIONDISTANCE", "35");
    assert_control_text(&power, "$IOUTPUTGUID", "1010566");
    assert_control_visible(&power, "$PCULTURE", false);
    assert_control_visible(&power, "$CHOSPITAL", false);
    assert_control_visible(&power, "$LBLWAREHOUSE1", false);

    // CultureBuilding 1010470: module radius / connector limit / zoo picture.
    assert!(app.test_bind_guid("1010470"), "CultureBuilding binds");
    let culture = app.test_report();
    assert!(has_line(&culture, "family: Culture"));
    assert!(has_line(&culture, "culture_kind: Zoo"));
    assert!(has_line(
        &culture,
        "full_satisfaction_distance: Some(\"0\")"
    ));
    assert!(has_line(
        &culture,
        "no_satisfaction_distance: Some(\"500\")"
    ));
    assert_control_visible(&culture, "$PCULTURE", true);
    assert_control_visible(&culture, "$EFFLABEL", true);
    assert_control_text(&culture, "$EFFLABEL", "Modules");
    assert_control_visible(&culture, "$LBLFULLSATISFACTIONDISTANCE", true);
    assert_control_text(
        &culture,
        "$LBLFULLSATISFACTIONDISTANCE",
        "Module build radius",
    );
    assert_control_visible(&culture, "$LBLNOSATISFACTIONDISTANCE", true);
    assert_control_text(
        &culture,
        "$LBLNOSATISFACTIONDISTANCE",
        "Connecting elements",
    );
    assert_control_visible(&culture, "$IFULLSATISFACTIONDISTANCE", true);
    assert_control_text(&culture, "$IFULLSATISFACTIONDISTANCE", "0");
    assert_control_text(&culture, "$INOSATISFACTIONDISTANCE", "500");
    assert_control_visible(&culture, "$BTOUTPUT", false);
    assert_control_visible(&culture, "$LBLDISTANCE", false);

    // Heater_Arctic 114751: heat range / inputs / Arctic region.
    assert!(app.test_bind_guid("114751"), "Heater_Arctic binds");
    let heater = app.test_report();
    assert!(has_line(&heater, "template: Heater_Arctic"));
    assert!(has_line(&heater, "family: HeaterArctic"));
    assert!(has_line(&heater, "region: Arctic"));
    assert!(has_line(
        &heater,
        "factory_input_product: Some(\"1010226\")"
    ));
    assert!(has_line(&heater, "heat_range: None"));
    assert!(has_line(
        &heater,
        "full_satisfaction_distance: Some(\"50\")"
    ));
    assert_control_visible(&heater, "$EFFLABEL", true);
    assert_control_text(&heater, "$EFFLABEL", "Inputs");
    assert_control_visible(&heater, "$LBLFULLSATISFACTIONDISTANCE", true);
    assert_control_text(&heater, "$LBLFULLSATISFACTIONDISTANCE", "Heat range");
    assert_control_visible(&heater, "$IFULLSATISFACTIONDISTANCE", true);
    assert_control_text(&heater, "$IFULLSATISFACTIONDISTANCE", "50");
    assert_control_visible(&heater, "$INOSATISFACTIONDISTANCE", false);
    assert_control_visible(&heater, "$BTOUTPUT", true);
    assert_control_visible(&heater, "$BTINPUT1", true);
    assert_control_visible(&heater, "$BTSTORAGE1", true);
    assert_control_visible(&heater, "$BTOUTPUTPOWER", false);
    assert_control_visible(&heater, "$LBLDISTANCE", true);
    assert_control_text(&heater, "$IOUTPUTGUID", "1010226");
    assert!(has_line(
        &heater,
        "checkboxes: moderate=0 colony01=0 arctic=1 africa=0 add_decal=0 overlap=0 needs_power=0 decal_enabled=0"
    ));

    // PublicServiceBuilding 1010358: output product + satisfaction ranges.
    assert!(app.test_bind_guid("1010358"), "PublicServiceBuilding binds");
    let service = app.test_report();
    assert!(has_line(&service, "family: PublicService"));
    // 1010358 has no Standard/InfoDescription → __LOADPUBLICXML 60521-60525
    // allocates the first free mod GUID as description GUID.
    assert!(has_line(&service, "description_guid: 1400000000"));
    assert!(has_line(&service, "is_new: false"));
    assert!(has_line(
        &service,
        "full_satisfaction_distance: Some(\"30\")"
    ));
    assert!(has_line(&service, "no_satisfaction_distance: Some(\"60\")"));
    assert!(has_line(
        &service,
        "public_service_output_product: Some(\"1010349\")"
    ));
    assert_control_visible(&service, "$BTOUTPUT", true);
    assert_control_text(&service, "$IOUTPUTGUID", "1010349");
    assert_control_visible(&service, "$EFFLABEL", true);
    assert_control_text(&service, "$EFFLABEL", "Effect");
    assert_control_visible(&service, "$LBLFULLSATISFACTIONDISTANCE", true);
    assert_control_text(
        &service,
        "$LBLFULLSATISFACTIONDISTANCE",
        "Full satisfaction range",
    );
    assert_control_visible(&service, "$LBLNOSATISFACTIONDISTANCE", true);
    assert_control_text(&service, "$LBLNOSATISFACTIONDISTANCE", "Satisfaction range");
    assert_control_visible(&service, "$IFULLSATISFACTIONDISTANCE", true);
    assert_control_text(&service, "$IFULLSATISFACTIONDISTANCE", "30");
    assert_control_text(&service, "$INOSATISFACTIONDISTANCE", "60");
    assert_control_visible(&service, "$LBLDISTANCE", true);
    assert_control_text(&service, "$LBLDISTANCE", "Service distance");
    assert_control_visible(&service, "$BTINPUT1", false);
    assert_control_visible(&service, "$BTSTORAGE1", false);
    assert_control_visible(&service, "$BTOUTPUTPOWER", false);
    assert_control_visible(&service, "$PCULTURE", false);

    // ResearchCenter 118938: Other family, effect list hidden.
    assert!(app.test_bind_guid("118938"), "ResearchCenter binds");
    let research = app.test_report();
    assert!(has_line(&research, "template: ResearchCenter"));
    assert!(has_line(&research, "family: Other"));
    assert!(has_line(&research, "description_guid: 118947"));
    assert_control_visible(&research, "$LTARGETLIST", false);
    assert_control_visible(&research, "$BTTARGETCLEAR", false);
    assert_control_visible(&research, "$G_EFF_LABEL", false);
    assert_control_visible(&research, "$LBLWAREHOUSE1", false);
    assert_control_visible(&research, "$PCULTURE", false);
    assert_control_visible(&research, "$LBYARD", false);
    assert_control_visible(&research, "$BTOUTPUT", false);

    // ---- 4. Back to Guildhouse: build-menu editing ----------------------
    assert!(app.test_bind_guid("1010516"), "Guildhouse re-binds");
    // PICMENUMODE cycles replace -> before -> after -> replace (SETBUILDMENUPOS).
    app.test_click("$PICMENUMODE");
    let mode_report = app.test_report();
    assert!(has_line(&mode_report, "build_mode: Before"));
    assert!(has_line(&mode_report, "cm_position_state: 0"));
    assert!(has_line(&mode_report, "cm_position_text: before"));
    app.test_click("$PICMENUMODE");
    let mode_report = app.test_report();
    assert!(has_line(&mode_report, "build_mode: After"));
    assert!(has_line(&mode_report, "cm_position_state: 1"));
    app.test_click("$PICMENUMODE");
    assert!(has_line(&app.test_report(), "build_mode: Replace"));
    // Select the first preview slot of host menu 25000189 and insert it.
    let first_entry = app.test_form().text("$MENUARR[1]");
    assert!(!first_entry.is_empty());
    app.test_click("$MENUARR[1]");
    app.test_click("$BTADDBUILDMENU");
    let added = app.test_report();
    assert!(has_line(&added, "build_menu_rows: 4"), "{added}");
    assert!(has_line(&added, "build_menu_list_rows: 4"));
    let last_list_row = report_line(&added, "build_menu_list_row[3]: ").expect("row 3");
    assert!(last_list_row.contains("\"Farmers\""), "{last_list_row}");
    assert!(last_list_row.contains("\"replace\""), "{last_list_row}");
    let added_row = added
        .lines()
        .rfind(|line| line.starts_with("build_menu_row: "))
        .unwrap_or("");
    assert!(added_row.contains("menu_guid: \"25000189\""), "{added_row}");
    assert!(
        added_row.contains("position_guid: \"601471\""),
        "{added_row}"
    );
    assert!(added_row.contains("mode: Replace"), "{added_row}");
    assert!(added_row.contains("emergency_position: 1"), "{added_row}");
    // Remove the selected (new) row again, then clear and rebind.
    app.test_form().listview_select("$LBUILDMENULIST", 3);
    app.test_click("$BTREMOVEBUILDMENU");
    assert!(has_line(&app.test_report(), "build_menu_rows: 3"));
    app.test_click("$BTREMOVEALLBUILDMENU");
    assert!(has_line(&app.test_report(), "build_menu_rows: 0"));
    assert!(has_line(&app.test_report(), "build_menu_list_rows: 0"));
    // CONVERTREGION (CHECKINGREDIENTS 66875-66894): toggling Enbesa swaps
    // Timber 1010196 ↔ 114356 and Bricks 1010205 ↔ 114402.
    app.test_form().set_checked("$CAFRICA", true);
    app.test_click("$CAFRICA");
    let converted = app.test_report();
    assert!(has_line(&converted, "region: Moderate;Africa"));
    assert!(has_line(
        &converted,
        "cost[1]: ingredient=Some(\"114356\") amount=Some(\"25\")"
    ));
    assert!(has_line(
        &converted,
        "cost[2]: ingredient=Some(\"114402\") amount=Some(\"5\")"
    ));
    assert_control_text(&converted, "$IINGREDIENTGUID2", "114356");
    app.test_form().set_checked("$CAFRICA", false);
    app.test_click("$CAFRICA");
    let restored = app.test_report();
    assert!(has_line(&restored, "region: Moderate"));
    assert!(has_line(
        &restored,
        "cost[1]: ingredient=Some(\"1010196\") amount=Some(\"25\")"
    ));
    assert!(has_line(
        &restored,
        "cost[2]: ingredient=Some(\"1010205\") amount=Some(\"5\")"
    ));
    assert_control_text(&restored, "$IINGREDIENTGUID2", "1010196");

    // ---- 5. Guildhouse: edits and existing-asset export ------------------
    assert!(app.test_bind_guid("1010516"), "Guildhouse re-binds clean");
    app.test_commit_text("$IFULLSATISFACTIONDISTANCE", "25");
    app.test_commit_text("$IAMOUNT2", "30");
    app.test_commit_text("$INOSATISFACTIONDISTANCE", "2");
    app.test_form().set_checked("$CWAREHOUSE3", true);
    app.test_click("$CWAREHOUSE3");
    app.test_commit_text("$IDESC", "A custom trade union description.");
    app.test_commit_text("$INAME", "Custom Trade Union");
    let edited = app.test_report();
    assert!(has_line(&edited, "name: Custom Trade Union"));
    assert!(has_line(
        &edited,
        "description: A custom trade union description."
    ));
    assert!(has_line(&edited, "description_guid: 118031"));
    assert!(has_line(
        &edited,
        "full_satisfaction_distance: Some(\"25\")"
    ));
    assert!(has_line(&edited, "no_satisfaction_distance: Some(\"2\")"));
    assert!(has_line(&edited, "overlap_none: true"));
    assert!(has_line(
        &edited,
        "cost[1]: ingredient=Some(\"1010196\") amount=Some(\"30\")"
    ));
    assert_eq!(app.test_form().text("$IAMOUNT2"), "30");

    let export_path = dir.path().join("guildhouse_export.xml");
    let status = app.test_export_to(&export_path).expect("export status");
    assert_export_ok(&status, &export_path);
    assert!(status.contains("export_is_new: false"), "{status}");
    assert!(status.contains("export_changed: true"), "{status}");
    assert!(
        status.contains("export_wrapper: Replace Path=/"),
        "{status}"
    );
    assert!(status.contains("export_companion_modops: 2"), "{status}");
    assert!(status.contains("export_build_menu_modops: 0"), "{status}");
    // SAVEPUBLIC 60700-60701 updates $IGUID_D to a freshly allocated
    // description GUID (1400000000 was already used by PublicService 1010358,
    // whose asset has no InfoDescription and allocated it on bind).
    let new_desc = app.test_form().text("$IGUID_D");
    assert_ne!(new_desc, "118031");
    assert!(new_desc.starts_with("14000000"), "{new_desc}");
    assert!(
        status.contains(&format!("description text GUID {new_desc} allocated")),
        "{status}"
    );
    assert!(
        status.contains("language files (SAVELANGUAGES/ADDTHISTEXT) are not written"),
        "{status}"
    );
    let model = app.test_model().expect("model");
    assert_eq!(model.full_satisfaction_distance.as_deref(), Some("25"));
    assert_eq!(model.no_satisfaction_distance.as_deref(), Some("2"));
    assert!(model.overlap_none);
    assert_eq!(
        model.standard.info_description.as_deref(),
        Some(new_desc.as_str())
    );

    let xml = std::fs::read_to_string(&export_path).expect("export file");
    assert!(xml.starts_with("<?xml version=\"1.0\"?>\n"), "{xml:.200}");
    assert!(xml.contains("<!-- Author: Pogobuckel -->"));
    assert!(xml.contains("<ModOp GUID='1010516' Type=\"Replace\" Path=\"/\">"));
    assert!(!xml.contains("addNextSibling"));
    // 61058 SAVEMODTOOLDATA: <ModTool> block inside the first <Asset>.
    assert!(
        xml.contains("<ModToolVersion>24.10.2022</ModToolVersion>"),
        "{xml}"
    );
    assert!(xml.contains("<ModToolAuthor>"), "{xml}");
    assert!(xml.contains("<ModToolTrigger>"), "{xml}");
    assert!(xml.contains("<Template>Guildhouse</Template>"));
    assert!(xml.contains("<GUID>1010516</GUID>"));
    assert!(xml.contains("<Name>Custom Trade Union</Name>"));
    assert!(xml.contains(&format!("<InfoDescription>{new_desc}</InfoDescription>")));
    assert!(xml.contains("<SocketScopeRadius>25</SocketScopeRadius>"));
    assert!(xml.contains("<SocketCount>2</SocketCount>"));
    assert!(
        xml.contains("<SocketScopeRadiusOverlapCategory>none</SocketScopeRadiusOverlapCategory>")
    );
    assert!(xml.contains("<ForwardEffectRange>25</ForwardEffectRange>"));
    assert!(xml.contains("<ModOp Type=\"remove\" GUID=\"249965,"));
    assert!(xml.contains("<ModOp Type=\"add\" GUID=\"249965,"));
    // Cost amount 25 → 30 is written into the second cost item.
    assert!(xml.contains("<Ingredient>1010196</Ingredient>"));
    assert!(xml.contains("<Amount>30</Amount>"));
    // Unknown/original XML sections survive the patch.
    assert!(xml.contains("<UnsocketSound>247106</UnsocketSound>"));
    assert!(xml.contains("<Template>Guildhouse</Template>"));
    assert!(
        Document::parse(&xml).is_ok(),
        "exported ModOps XML must be well-formed"
    );
    // ---- 6. Wave 7a QUICKLOAD / QuickChoice / model-viewer picker arms ----
    assert!(
        app.test_bind_guid("1010516"),
        "Guildhouse re-binds for pickers"
    );
    // $BTOBJID (no PUBLIC_EDITOR handler in source; public_ids.cache picker).
    app.test_set_picker_result("KontorSlot");
    app.test_click("$BTOBJID");
    assert_eq!(app.test_form().text("$BTOBJID"), "KontorSlot");
    assert_eq!(app.test_object_id(), Some("KontorSlot"));

    // $BTSOUND (74282–74287): #_tFarms;#_tFactories → $BTSOUND/$ISOUNDGUID.
    app.test_set_picker_result("1010196");
    app.test_click("$BTSOUND");
    assert_eq!(app.test_form().text("$BTSOUND"), "Timber");
    assert_eq!(app.test_form().text("$ISOUNDGUID"), "1010196");
    assert_eq!(app.test_sound_guid(), Some("1010196"));
    app.test_click("$BTSOUNDDEF");
    assert_eq!(app.test_form().text("$BTSOUND"), "Trade Union");
    assert_eq!(app.test_form().text("$ISOUNDGUID"), "1010516");
    assert_eq!(app.test_sound_guid(), Some("1010516"));

    // $BTINGREDIENT1..6 + $BTMAINTENANCE1/2 (CHECKINGREDIENTS 66806–66874):
    // slot 1 keeps the loaded amount 2500; slot 4 has no amount → default 10.
    app.test_set_picker_result("1010192");
    app.test_click("$BTINGREDIENT1");
    assert_eq!(app.test_form().text("$IINGREDIENTGUID1"), "1010192");
    assert_eq!(app.test_form().text("$IAMOUNT1"), "2500");
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.costs[0].ingredient.as_deref(), Some("1010192"));
        assert_eq!(model.costs[0].amount.as_deref(), Some("2500"));
    }
    app.test_set_picker_result("1010196");
    app.test_click("$BTINGREDIENT4");
    assert_eq!(app.test_form().text("$IINGREDIENTGUID4"), "1010196");
    assert_eq!(app.test_form().text("$IAMOUNT4"), "10");
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.costs[3].ingredient.as_deref(), Some("1010196"));
        assert_eq!(model.costs[3].amount.as_deref(), Some("10"));
    }
    app.test_set_picker_result("1010192");
    app.test_click("$BTMAINTENANCE1");
    assert_eq!(app.test_form().text("$IMAINTENANCEGUID1"), "1010192");
    assert_eq!(app.test_form().text("$IMAINTENANCEAMOUNT1"), "50");
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.maintenances[0].product.as_deref(), Some("1010192"));
        assert_eq!(model.maintenances[0].amount.as_deref(), Some("50"));
    }
    app.test_set_picker_result("1010196");
    app.test_click("$BTMAINTENANCE2");
    assert_eq!(app.test_form().text("$IMAINTENANCEGUID2"), "1010196");
    assert_eq!(app.test_form().text("$IMAINTENANCEAMOUNT2"), "250");
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.maintenances[1].product.as_deref(), Some("1010196"));
        assert_eq!(model.maintenances[1].amount.as_deref(), Some("250"));
    }

    // $BTADDTARGETGROUP (74231–74238): #_lEffects appends TEXTFORID | GUID.
    app.test_set_picker_result("193400");
    app.test_click("$BTADDTARGETGROUP");
    let target_count = app.test_form().listview_count("$LTARGETLIST");
    assert_eq!(target_count, 1);
    assert_eq!(
        app.test_form().listview_cell("$LTARGETLIST", 0, 1),
        "193400"
    );
    assert!(
        !app.test_form()
            .listview_cell("$LTARGETLIST", 0, 0)
            .is_empty()
    );
    assert_eq!(
        app.test_model().expect("model").effect_lists,
        vec!["193400".to_owned()]
    );
    // $BTPEEK (CHECKINGREDIENTS 66897–66899): traces the listed target GUIDs.
    app.test_capture_peek();
    app.test_click("$BTPEEK");
    assert_eq!(app.test_peek_rows(), Some(vec!["193400".to_owned()]));

    // $BTMODEL / $BTMODELDEF / $BTMODELVIEW (74270–74281).
    app.test_set_picker_result("100438");
    app.test_click("$BTMODEL");
    assert_eq!(app.test_form().text("$BTMODEL"), "Schooner");
    assert_eq!(app.test_form().text("$IMODELGUID"), "100438");
    assert_eq!(
        app.test_model().expect("model").model_guid.as_deref(),
        Some("100438")
    );
    assert!(has_line(&app.test_report(), "model_label: Schooner"));
    app.test_click("$BTMODELDEF");
    assert_eq!(app.test_form().text("$BTMODEL"), "Trade Union");
    assert_eq!(app.test_form().text("$IMODELGUID"), "1010516");
    assert_eq!(
        app.test_model().expect("model").model_guid.as_deref(),
        Some("1010516")
    );
    app.test_click("$BTMODELVIEW");
    assert!(
        app.test_model_viewer()
            .is_some_and(|viewer| !viewer.is_closed()),
        "model viewer opens for $IMODELGUID"
    );
    app.test_click("$BTMODELVIEW");
    assert!(
        app.test_model_viewer().is_none(),
        "second $BTMODELVIEW click closes and drops the viewer"
    );

    // Trigger target pick (CHECKTRIGGERRADIO): object target gets GUID, amount
    // 1 and label; an empty paired row receives the same target.
    app.test_form().set_checked("$CTRIGGEROBJECT", true);
    app.test_click("$CTRIGGEROBJECT");
    assert!(has_line(&app.test_report(), "trigger_mode: Objects"));
    app.test_set_picker_result("15000001");
    app.test_click("$BTTRIGGERUNHIDEOBJECT");
    assert_eq!(app.test_form().text("$BTTRIGGERUNHIDEOBJECT"), "Workers");
    assert_eq!(app.test_form().text("$ITRIGGERUNHIDEOBJECT"), "1");
    assert_eq!(
        app.test_form().text("$ITRIGGERUNHIDEOBJECTGUID"),
        "15000001"
    );
    assert_eq!(app.test_form().text("$BTTRIGGERUNLOCKOBJECT"), "Workers");
    assert_eq!(
        app.test_form().text("$ITRIGGERUNLOCKOBJECTGUID"),
        "15000001"
    );
    assert!(app.test_report().contains(
        "unhide_object=TriggerTarget { label: \"Workers\", amount: \"1\", guid: \"15000001\" }"
    ));

    // Warehouse profile: $IPICKINGASSET / $IWAREHOUSEUPGRADE
    // (74097–74113, _tPublicWarehouse;_tPublicMODs).
    assert!(
        app.test_bind_guid("1010371"),
        "Warehouse re-binds for pickers"
    );
    app.test_set_picker_result("1010371");
    app.test_click("$IPICKINGASSET");
    assert_eq!(app.test_form().text("$IPICKINGASSETGUID"), "1010371");
    assert_eq!(app.test_form().text("$IPICKINGASSET"), "Small Warehouse");
    assert_eq!(
        app.test_model().expect("model").picking_asset.as_deref(),
        Some("1010371")
    );
    assert!(has_line(
        &app.test_report(),
        "pick_asset_label: \"1010371\""
    ));
    app.test_set_picker_result("1010371");
    app.test_click("$IWAREHOUSEUPGRADE");
    assert_eq!(app.test_form().text("$IWAREHOUSEUPGRADEGUID"), "1010371");
    assert_eq!(
        app.test_form().text("$IWAREHOUSEUPGRADE"),
        "Small Warehouse"
    );
    assert_eq!(
        app.test_model().expect("model").upgrade_guid.as_deref(),
        Some("1010371")
    );
    assert!(has_line(
        &app.test_report(),
        "upgrade_guid_control: \"1010371\""
    ));
    app.test_set_picker_result("100516");
    app.test_click("$IWAREHOUSEUPGRADE");
    assert_eq!(
        app.test_form().text("$IWAREHOUSEUPGRADE"),
        "Medium Warehouse"
    );
    assert_eq!(
        app.test_model().expect("model").upgrade_guid.as_deref(),
        Some("100516")
    );

    // Powerplant profile: $BTOUTPUT / $BTOUTPUTPOWER (74256–74269).
    assert!(
        app.test_bind_guid("100780"),
        "Powerplant re-binds for pickers"
    );
    app.test_set_picker_result("1010196");
    app.test_click("$BTOUTPUT");
    assert_eq!(app.test_form().text("$IOUTPUTGUID"), "1010196");
    assert_eq!(
        app.test_model()
            .expect("model")
            .factory_input_product
            .as_deref(),
        Some("1010196")
    );
    app.test_set_picker_result("1010192");
    app.test_click("$BTOUTPUTPOWER");
    assert_eq!(app.test_form().text("$IOUTPUTPOWERGUID"), "1010192");
    assert_eq!(
        app.test_model()
            .expect("model")
            .public_service_output_product
            .as_deref(),
        Some("1010192")
    );

    // Shipyard profile: empty $SHIPYARD[6] click + $YARDMENUADD
    // (73955–73997, #_sShips).
    assert!(
        app.test_bind_guid("1010520"),
        "Shipyard re-binds for pickers"
    );
    let shipyard_count = app
        .test_model()
        .expect("model")
        .shipyard
        .as_ref()
        .expect("shipyard")
        .vehicles
        .len();
    assert_eq!(shipyard_count, 6);
    assert_eq!(app.test_form().text("$SHIPYARD[6]"), "");
    app.test_set_picker_result("100438");
    app.test_click("$SHIPYARD[6]");
    assert_eq!(app.test_form().text("$SHIPYARD[6]"), "100438");
    {
        let model = app.test_model().expect("model");
        let vehicles = &model.shipyard.as_ref().expect("shipyard").vehicles;
        assert_eq!(vehicles.len(), 7);
        assert_eq!(vehicles[6], "100438");
    }
    assert!(has_line(&app.test_report(), "shipyard_selected: Some(6)"));
    app.test_set_picker_result("100438");
    app.test_yard_menu("$YARDMENUADD");
    assert_eq!(app.test_form().text("$SHIPYARD[7]"), "100438");
    {
        let model = app.test_model().expect("model");
        let vehicles = &model.shipyard.as_ref().expect("shipyard").vehicles;
        assert_eq!(vehicles.len(), 8);
        assert_eq!(vehicles[7], "100438");
    }
    assert!(has_line(&app.test_report(), "shipyard_selected: Some(7)"));

    // $BTSHOWMYITEMS (SHOWRELATEDITEMS 43780–43793): catalog query → native
    // picker → LOADOBJECT (re-binds PublicService 1010358 "Pub").
    app.test_set_picker_result("1010358");
    app.test_click("$BTSHOWMYITEMS");
    assert_eq!(app.test_form().text("$IGUID"), "1010358");
    assert_eq!(app.test_model().expect("model").guid, "1010358");

    // Wave 7b: IMPORTOBJECT (49386–49394) via F9 → LOADOBJECT.
    let _ = modtool_gui::app::take_pending_load_guid();
    app.test_set_import_result(Some("Small Warehouse->1010371"));
    app.test_key(0x78, false);
    assert_eq!(app.test_form().text("$IGUID"), "1010371");
    assert_eq!(app.test_model().expect("model").guid, "1010371");

    // F14 CREATEMOD request built from the current Public model (no modal):
    // name/GUID/XML/icon and the region suffix are carried in the request.
    let icon_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/wave7b-f14-public");
    std::fs::create_dir_all(&icon_dir).expect("icon scratch dir");
    let icon = icon_dir.join("icon_public.png");
    std::fs::write(&icon, b"\x89PNG\r\n\x1a\n").expect("write icon");
    app.test_set_current_icon(&icon.to_string_lossy());
    let request = app.build_create_mod_request().expect("public F14 request");
    assert!(app.test_last_create_request().is_some());
    assert_eq!(
        request.export.editor,
        modtool_mods::compiler::LegacyEditor::Public
    );
    assert_eq!(request.export.object_name, app.test_form().text("$INAME"));
    assert_eq!(request.export.object_guid, "1010371");
    match &request.export.save {
        modtool_features::export::SaveXml::Inline(xml) => {
            assert!(xml.contains("<ModTool>"), "{xml}");
            assert!(xml.contains("<GUID>1010371</GUID>"), "{xml}");
        }
        other => panic!("expected inline save XML, got {other:?}"),
    }
    assert_eq!(request.export.icon_source.as_deref(), Some(icon.as_path()));
    let _ = std::fs::remove_dir_all(&icon_dir);
    let plan = modtool_features::export::plan_export(&request.export).expect("preflight");
    if request.export.region.contains("Moderate") {
        assert!(plan.folder_name.ends_with("_aw"), "{}", plan.folder_name);
    }
    assert_eq!(
        plan.mod_dir.file_name().and_then(|name| name.to_str()),
        Some(plan.folder_name.as_str())
    );

    // Quick-save DEFSAVE ($DEFCANCEL) + DEFLOAD into a temp sandbox workspace.
    let quick_root = dir.path().join("quicksave");
    app.test_set_quick_root(&quick_root);
    app.test_form().set_text("$INAME", "Quick Saved Pub");
    app.test_click("$DEFCANCEL");
    let quick_file = quick_root.join("Temp").join("public.quick");
    assert!(quick_file.is_file(), "DEFSAVE writes public.quick");
    app.test_form().set_text("$INAME", "Changed");
    app.test_quick_load();
    assert_eq!(app.test_form().text("$INAME"), "Quick Saved Pub");
    assert!(!quick_file.exists(), "DEFLOAD consumes public.quick");

    // Cross-editor handoff: Item GUID → Item editor + pending GUID.
    app.test_load_finder_result("110936");
    assert_eq!(app.run_loop(), Some(EditorKind::Item));
    assert_eq!(
        modtool_gui::app::take_pending_load_guid().as_deref(),
        Some("110936")
    );
}

#[test]
fn public_app_clones_and_exports_full_asset() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut opts = options();
    opts.exit_after_bind = true;
    let mut app = PublicApp::new(opts).expect("PublicApp::new");
    assert_eq!(app.run_loop(), None);
    assert_eq!(app.test_form().text("$IGUID"), "1010516");

    // BTGETFRESHGUID 74244-74255: new name, object GUID and description GUID.
    app.test_clone("My Trade Union");
    assert_eq!(app.test_form().text("$INAME"), "My Trade Union");
    assert_eq!(app.test_form().text("$IGUID"), "1400000000");
    assert_eq!(app.test_form().text("$IGUID_D"), "1400000001");
    let report = app.test_report();
    assert!(has_line(&report, "guid: 1400000000"));
    assert!(has_line(&report, "name: My Trade Union"));
    assert!(has_line(&report, "description_guid: 1400000001"));
    assert!(has_line(&report, "build_mode: Before"));
    assert!(has_line(&report, "cm_position_state: 0"));
    assert!(has_line(&report, "cm_position_text: before"));
    assert!(has_line(&report, "build_menu_list_rows: 3"));
    assert!(has_line(&report, "is_new: true"));
    assert!(has_line(&report, "cloned: true"));
    assert!(has_line(
        &report,
        "icon_filename: Some(\"data/modgraphics/icons/icon_my_trade_union.png\")"
    ));
    // SETBUILDMENUENTRIES(0) switched all three rows to "before" (flag 0).
    let row0 = report_line(&report, "build_menu_list_row[0]: ").expect("row 0");
    assert!(row0.contains("\"before\""), "{row0}");
    assert!(row0.contains("\"0\""), "{row0}");
    let row_lines: Vec<&str> = report
        .lines()
        .filter(|line| line.starts_with("build_menu_list_row["))
        .collect();
    assert_eq!(row_lines.len(), 3);
    for row in &row_lines {
        assert!(row.contains("\"before\""), "{row}");
    }

    let export_path = dir.path().join("clone_export.xml");
    let status = app.test_export_to(&export_path).expect("export status");
    assert_export_ok(&status, &export_path);
    assert!(status.contains("export_is_new: true"), "{status}");
    assert!(status.contains("export_changed: true"), "{status}");
    assert!(
        status.contains("export_wrapper: addNextSibling anchor 114341"),
        "{status}"
    );
    assert!(status.contains("export_build_menu_modops: 3"), "{status}");
    assert!(status.contains("export_companion_modops: 0"), "{status}");
    assert!(status.contains("export_warnings: []"), "{status}");

    let xml = std::fs::read_to_string(&export_path).expect("clone export file");
    assert!(xml.starts_with("<?xml version=\"1.0\"?>\n"));
    assert!(xml.contains("<ModOp GUID='114341' Type=\"addNextSibling\">"));
    assert!(xml.contains("<Template>Guildhouse</Template>"));
    assert!(xml.contains("<GUID>1400000000</GUID>"));
    assert!(xml.contains("<Name>My Trade Union</Name>"));
    assert!(
        xml.contains("<IconFilename>data/modgraphics/icons/icon_my_trade_union.png</IconFilename>")
    );
    assert!(xml.contains("<InfoDescription>1400000001</InfoDescription>"));
    // The complete source asset is kept (including non-model sections).
    assert!(xml.contains("<UnsocketSound>247106</UnsocketSound>"));
    assert!(xml.contains("<SocketScopeRadius>15</SocketScopeRadius>"));
    // 1010516 inherits SocketCount 3 from the template (no XML element);
    // baseline-diffed saving keeps it absent like an untouched asset.
    assert!(!xml.contains("<SocketCount>"));
    assert!(xml.contains("<AssociatedRegions>Moderate</AssociatedRegions>"));
    assert!(xml.contains("<Maintenance>"));
    assert!(xml.contains("<Costs>"));
    // Build-menu ModOps (SETBUILDMENUENTRIES(0) → addPrevSibling) follow the
    // main ModOp inside the same <ModOps> document.
    assert_eq!(xml.matches("Type=\"addPrevSibling\"").count(), 3, "{xml}");
    assert_eq!(xml.matches("<Building>1400000000</Building>").count(), 3);
    assert!(xml.contains("Type=\"addPrevSibling\" GUID='25000190'"));
    assert!(xml.contains("Type=\"addPrevSibling\" GUID='500944'"));
    assert!(xml.contains("Type=\"addPrevSibling\" GUID='501002'"));
    assert!(
        Document::parse(&xml).is_ok(),
        "cloned ModOps XML must be well-formed"
    );

    // A second export without edits stays stable (no second description GUID,
    // wrapper still anchored, new GUID still written).
    let second_path = dir.path().join("clone_export_2.xml");
    let status2 = app
        .test_export_to(&second_path)
        .expect("second export status");
    assert_export_ok(&status2, &second_path);
    assert!(status2.contains("export_is_new: true"), "{status2}");
    assert!(status2.contains("export_build_menu_modops: 3"), "{status2}");
    let xml2 = std::fs::read_to_string(&second_path).expect("second clone export");
    assert!(xml2.contains("<ModOp GUID='114341' Type=\"addNextSibling\">"));
    assert!(xml2.contains("<GUID>1400000000</GUID>"));
    assert!(xml2.contains("<InfoDescription>1400000001</InfoDescription>"));
    // 60734 OUTPUTTRIGGERS: the mod-range export appends one AlwaysTrue trigger
    // asset whose GUID is allocated after the asset (1400000000) and the
    // description (1400000001), i.e. 1400000002.
    assert!(xml2.contains("<ModOp Type=\"addnextSibling\" GUID='130248'>"));
    assert!(xml2.contains("<GUID>1400000002</GUID>"), "{xml2}");
    assert_eq!(xml2.matches("Type=\"addPrevSibling\"").count(), 3);
    assert_eq!(app.test_form().text("$IGUID_D"), "1400000001");
    assert!(
        Document::parse(&xml2).is_ok(),
        "second cloned ModOps XML must be well-formed"
    );
}
