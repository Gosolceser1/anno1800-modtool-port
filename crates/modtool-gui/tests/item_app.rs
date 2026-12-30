//! Native Item editor application tests.
//!
//! * Fast construction test without catalog load (`no_load`): combo items,
//!   defaults, trigger radio panel.
//! * One real retail end-to-end pass (`target/retail-live`/`retail-current`,
//!   96,102 assets): bind 110936 GuildhouseItem "Writing Machine", verify the
//!   `--dump-report` output and the form, edit inputs/checkboxes, export a
//!   ModOps XML file, clone the item and export the clone with the 191388
//!   anchor, bind CultureItem 191057 and ActiveItem 191832, and exercise the
//!   straightforward buttons (list clear/delete, `$BTREMOVEMODE`,
//!   `$BTREMOVECLEAR`, default effect target lists, trader filter, trigger
//!   radios).

use std::fs;

use modtool_core::asset_xml::Document;
use modtool_gui::app::{EditorKind, LaunchOptions};
use modtool_gui::item_app::{DEFAULT_ITEM_GUID, ItemApp};
use tempfile::tempdir;

#[test]
fn item_editor_initialises_controls_without_loading() {
    let app = ItemApp::new(LaunchOptions {
        editor: EditorKind::Item,
        no_load: true,
        ..LaunchOptions::default()
    })
    .expect("ItemApp::new (no_load)");
    let form = app.test_form();
    assert_eq!(form.text("$LBTOP"), "Item Editor");
    assert_eq!(form.text("$LBAPPTITLE"), "");
    assert_eq!(form.text("$IPRICE"), "100000");
    assert_eq!(form.text("$LBACTIONTARGET"), "-");
    // ITEM_EDITOR 72726–72750 combo selections.
    assert_eq!(form.combo_selected("$CBRARITY"), Some(4));
    assert_eq!(form.combo_selected("$IACTIONITEMACTION"), Some(0));
    assert_eq!(form.combo_selected("$IACTIONTARGET"), Some(0));
    assert_eq!(form.combo_selected("$IACTIONSCOPE"), Some(0));
    assert_eq!(form.combo_selected("$CBALLOCATION"), Some(0));
    assert_eq!(form.combo_selected("$CBITEMTYPE"), Some(1));
    // Trigger panel: "Always active" checked, trigger target controls disabled.
    assert!(form.is_checked("$CTRIGGERTRUE"));
    assert!(!form.is_checked("$CTRIGGERPOPULATION"));
    assert!(!form.is_checked("$CTRIGGEROBJECT"));
    assert!(!form.is_checked("$CTRIGGERUNLOCK"));
    assert!(!form.is_enabled_var("$LBLTRIG1"));
    assert!(!form.is_enabled_var("$LBLTRIG2"));
    assert!(!form.is_enabled_var("$BTTRIGGERUNHIDEOBJECT"));
    assert!(!form.is_enabled_var("$BTTRIGGERUNLOCKOBJECT"));
    assert!(!form.is_enabled_var("$ITRIGGERUNHIDEOBJECT"));
    assert!(!form.is_enabled_var("$ITRIGGERUNLOCKOBJECT"));
    assert!(!form.is_enabled_var("$BTTRIGGERUNHIDEPOPULATION"));
    assert!(!form.is_enabled_var("$BTTRIGGERUNLOCKPOPULATION"));
    assert!(!form.is_enabled_var("$ITRIGGERUNHIDEPOPULATION"));
    assert!(!form.is_enabled_var("$ITRIGGERUNLOCKPOPULATION"));
    assert!(form.is_enabled_var("$CTRIGGERUNLOCK"));
    // No asset bound yet.
    assert!(app.test_model().is_none());
    assert!(!app.test_is_bound());
    drop(app);
}

#[test]
fn item_editor_real_retail_bind_edit_export_clone() {
    let dir = tempdir().expect("tempdir");
    let report_path = dir.path().join("item-report.txt");
    let opts = LaunchOptions {
        editor: EditorKind::Item,
        exit_after_bind: true,
        dump_report: Some(report_path.clone()),
        auto_close_ms: Some(180_000),
        ..LaunchOptions::default()
    };
    let mut app = ItemApp::new(opts).expect("ItemApp::new");
    assert_eq!(
        app.run_loop(),
        None,
        "exit_after_bind returns no next editor"
    );
    assert!(app.test_is_bound(), "bound to the default item");
    assert!(!app.test_is_new());

    // ---- 1. Report + bound model for 110936 GuildhouseItem ----
    let report = fs::read_to_string(&report_path).expect("report written");
    assert!(report.contains("editor: Item (Item)"), "{report}");
    assert!(report.contains("window_title: ModTool"));
    assert!(report.contains("main_child_windows: 549"), "{report}");
    assert!(report.contains("main_tab: items=7 pages=7 selected=Some(0) visible_pages=[true, false, false, false, false, false, false]"), "{report}");
    assert!(report.contains("guid: 110936"), "{report}");
    assert!(report.contains("name: Writing Machine"), "{report}");
    assert!(
        report.contains(
            "description: Workers are enthused by the new system of written labour notes to reward their efforts."
        ),
        "{report}"
    );
    assert!(report.contains("description_guid: 110939"), "{report}");
    assert!(report.contains("template: GuildhouseItem"), "{report}");
    assert!(
        report.contains(
            "icon_filename: data/ui/2kimages/main/3dicons/machine_items/icon_writing_machine.png"
        ),
        "{report}"
    );
    assert!(
        report.contains(
            "item_fields: ItemFields { max_stack_size: Some(\"1\"), rarity: Some(\"Uncommon\"), item_type: None, allocation: Some(\"Guildhouse\"), trade_price: Some(\"17500\") }"
        ),
        "{report}"
    );
    assert!(
        report.contains("maintenance: Some(\"10\")")
            && report.contains("workforce_amount: Some(\"-20\")"),
        "{report}"
    );
    assert!(
        report.contains("item_effect: ItemEffectFields { targets: [\"6000018\"] }"),
        "{report}"
    );
    assert!(
        report.contains("expedition: ExpeditionFields { base_morale: None, attributes: [], item_difficulties: Some(\"Easy;Average\"), fluff_text: None }"),
        "{report}"
    );
    assert!(report.contains("trigger_mode: Always"), "{report}");
    assert!(report.contains("rows: "), "{report}");
    assert!(report.contains("target_list=1 "), "{report}");
    assert!(report.contains("is_new: false"), "{report}");

    let model = app.test_model().expect("model").clone();
    assert_eq!(model.guid, "110936");
    assert_eq!(model.template, "GuildhouseItem");
    assert_eq!(model.item.trade_price.as_deref(), Some("17500"));
    assert_eq!(model.item.rarity.as_deref(), Some("Uncommon"));
    assert_eq!(model.item.allocation.as_deref(), Some("Guildhouse"));
    assert_eq!(model.standard.info_description.as_deref(), Some("110939"));
    assert_eq!(model.item_effect.targets, vec!["6000018".to_owned()]);
    assert_eq!(model.building.maintenance.as_deref(), Some("10"));
    assert_eq!(model.building.workforce_amount.as_deref(), Some("-20"));
    assert!(model.passive_trade.is_none());
    assert!(!model.nate_trelawney);
    assert!(!model.nate_arctic);

    // Form state from LOADITEMXML_INTERNAL / ITEM_EDITOR init.
    {
        let form = app.test_form();
        assert_eq!(form.text("$IGUID"), "110936");
        assert_eq!(form.text("$IGUID_D"), "110939");
        assert_eq!(form.text("$INAME"), "Writing Machine");
        assert_eq!(
            form.text("$IDESC"),
            "Workers are enthused by the new system of written labour notes to reward their efforts."
        );
        assert_eq!(form.text("$BTTEMPLATE"), "GuildhouseItem");
        assert_eq!(form.text("$IPRICE"), "17500");
        assert_eq!(form.text("$IMAXSTACK"), "1");
        assert_eq!(form.combo_selected("$CBRARITY"), Some(1), "Uncommon");
        assert_eq!(form.combo_selected("$CBALLOCATION"), Some(0), "GuildHouse");
        assert_eq!(
            form.combo_selected("$CBITEMTYPE"),
            Some(1),
            "Specialist default"
        );
        assert_eq!(form.text("$IMAINTENANCEUPGRADE"), "10");
        assert_eq!(form.text("$IWORKFORCE"), "-20");
        assert_eq!(form.text("$IPRODUCTIVITY"), "");
        assert!(!form.text("$IDESC").is_empty());
        assert_eq!(form.text("$LBACTIONTARGET"), "-");
        assert_eq!(form.listview_count("$LTARGETLIST"), 1);
        assert_eq!(form.listview_cell("$LTARGETLIST", 0, 1), "6000018");
        assert_eq!(form.listview_count("$LREPLACE"), 0);
        // Tab pages: Production visible, Residents/Ships/... hidden.
        assert!(form.is_visible_var("$IPRODUCTIVITY"));
        assert!(!form.is_visible_var("$ISUPPLYAMOUNT"));
        assert!(!form.is_visible_var("$ISCRAPAMOUNTLEVELUPGRADE"));
        // Item Action controls disabled for non-ItemSpecialAction templates.
        assert!(!form.is_enabled_var("$IACTIONITEMACTION"));
        assert!(!form.is_enabled_var("$BTACTIONBUFF"));
        assert!(!form.is_enabled_var("$IACTIONACTIONDURATION"));
        // NATE crafting controls disabled (both boxes unchecked).
        assert!(!form.is_checked("$CNATETRELAWNEY"));
        assert!(!form.is_checked("$CNATEARCTIC"));
        assert!(!form.is_enabled_var("$LCRAFTITEMS"));
        assert!(!form.is_enabled_var("$ICRAFTAMOUNT"));
        assert!(!form.is_enabled_var("$BTCRAFTING"));
        // Trigger panel: always active, target controls disabled.
        assert!(form.is_checked("$CTRIGGERTRUE"));
        assert!(!form.is_enabled_var("$LBLTRIG1"));
        assert!(!form.is_enabled_var("$BTTRIGGERUNHIDEOBJECT"));
        assert!(form.is_enabled_var("$IPOWERDISTANCE"));
    }

    // ---- 2. Edit inputs / checkbox, export ModOps XML ----
    app.test_commit("$IPRICE", "23456");
    app.test_commit("$IPRODUCTIVITY", "55");
    app.test_commit("$IATTACKRANGE", "12");
    app.test_check("$CINDUSTRIALIZABLEUPGRADE", true);
    app.test_commit("$IDESC", "A brand new description.");
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.item.trade_price.as_deref(), Some("23456"));
        assert_eq!(model.factory.productivity.as_deref(), Some("55"));
        assert_eq!(model.attacker.attack_range.as_deref(), Some("12"));
        assert!(model.provide_industrialization);
    }
    let out1 = dir.path().join("export1.xml");
    app.test_export_to(&out1).expect("export existing asset");
    let xml1 = fs::read_to_string(&out1).expect("export1 written");
    assert!(xml1.contains("<!-- Author: Pogobuckel -->"), "{xml1}");
    assert!(xml1.contains("<ModOps>"), "{xml1}");
    assert!(
        xml1.contains("<ModOp GUID='110936' Type=\"Replace\" Path=\"/\">"),
        "{xml1}"
    );
    assert!(!xml1.contains("addNextSibling"), "{xml1}");
    assert!(xml1.contains("<Asset>"), "{xml1}");
    assert!(
        xml1.contains("<Template>GuildhouseItem</Template>"),
        "{xml1}"
    );
    assert!(xml1.contains("<GUID>110936</GUID>"), "{xml1}");
    assert!(xml1.contains("<TradePrice>23456</TradePrice>"), "{xml1}");
    assert!(
        xml1.contains(
            "<ProductivityUpgrade><Value>55</Value><Percental>1</Percental></ProductivityUpgrade>"
        ),
        "{xml1}"
    );
    assert!(
        xml1.contains(
            "<AttackRangeUpgrade><Value>12</Value><Percental>1</Percental></AttackRangeUpgrade>"
        ),
        "{xml1}"
    );
    assert!(
        xml1.contains("<ProvideIndustrialization>1</ProvideIndustrialization>"),
        "{xml1}"
    );
    // Description changed → new text GUID allocated and written to the asset.
    assert!(
        xml1.contains("<InfoDescription>1400000000</InfoDescription>"),
        "{xml1}"
    );
    assert!(
        !xml1.contains("<InfoDescription>110939</InfoDescription>"),
        "{xml1}"
    );
    // Unchanged name/icon/difficulty stay as loaded.
    assert!(xml1.contains("<Name>Writing Machine</Name>"), "{xml1}");
    assert!(
        xml1.contains(
            "<IconFilename>data/ui/2kimages/main/3dicons/machine_items/icon_writing_machine.png</IconFilename>"
        ),
        "{xml1}"
    );
    assert!(
        xml1.contains("<ItemDifficulties>Easy;Average</ItemDifficulties>"),
        "{xml1}"
    );
    // Sibling elements of ItemEffect survive the surgical patch.
    assert!(xml1.contains("<EffectTargets>"), "{xml1}");
    assert!(xml1.contains("<GUID>6000018</GUID>"), "{xml1}");
    assert!(
        xml1.contains("<BuildingDecoration>142628</BuildingDecoration>"),
        "{xml1}"
    );
    // 57226 SAVEMODTOOLDATA: <ModTool> block inside the first <Asset>.
    assert!(
        xml1.contains("<ModToolVersion>24.10.2022</ModToolVersion>"),
        "{xml1}"
    );
    assert!(xml1.contains("<ModToolAuthor>"), "{xml1}");
    assert!(xml1.contains("<ModToolTrigger>"), "{xml1}");
    assert!(xml1.contains("<ModToolItemCraftable>"), "{xml1}");
    // Wrapper closes and the document parses.
    assert!(xml1.trim_end().ends_with("</ModOps>"), "{xml1}");
    let doc1 = Document::parse(&xml1).expect("export1 is well-formed XML");
    assert_eq!(
        doc1.root_element().and_then(|id| doc1.name(id)),
        Some("ModOps")
    );
    assert_eq!(app.test_form().text("$IGUID_D"), "1400000000");
    let status = app.test_export_status().expect("export status");
    assert!(status.contains("export_ok: true"), "{status}");
    assert!(status.contains("export_is_new: false"), "{status}");
    assert!(status.contains("export_changed: true"), "{status}");
    assert!(status.contains("new text GUID 1400000000"), "{status}");

    // F14 CREATEMOD request built from the current Item model (no modal):
    // Item names carry no region suffix; the request carries name/GUID/XML/icon.
    let icon_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/wave7b-f14-item");
    fs::create_dir_all(&icon_dir).expect("icon scratch dir");
    let icon = icon_dir.join("icon_item.png");
    fs::write(&icon, b"\x89PNG\r\n\x1a\n").expect("write icon");
    app.test_set_current_icon(&icon.to_string_lossy());
    let request = app.build_create_mod_request().expect("item F14 request");
    assert!(app.test_last_create_request().is_some());
    assert_eq!(
        request.export.editor,
        modtool_mods::compiler::LegacyEditor::Item
    );
    assert_eq!(request.export.object_name, "Writing Machine");
    assert_eq!(request.export.object_guid, "110936");
    assert_eq!(request.export.region, "");
    match &request.export.save {
        modtool_features::export::SaveXml::Inline(xml) => {
            assert!(xml.contains("<ModTool>"), "{xml}");
            assert!(xml.contains("<GUID>110936</GUID>"), "{xml}");
        }
        other => panic!("expected inline save XML, got {other:?}"),
    }
    assert_eq!(request.export.icon_source.as_deref(), Some(icon.as_path()));
    let _ = fs::remove_dir_all(&icon_dir);
    let plan = modtool_features::export::plan_export(&request.export).expect("preflight");
    assert!(
        plan.folder_name.ends_with("writing_machine"),
        "{}",
        plan.folder_name
    );
    assert!(!plan.folder_name.ends_with("_aw"), "{}", plan.folder_name);

    // A second export without edits is byte-identical.
    let out1b = dir.path().join("export1b.xml");
    app.test_export_to(&out1b).expect("second export");
    let xml1b = fs::read_to_string(&out1b).expect("export1b written");
    assert_eq!(xml1, xml1b, "no-op re-export");

    // ---- 3. Clone → render_new_asset with anchor 191388 ----
    let (clone_guid, clone_desc) = app.test_clone("Cloned Writing Machine").expect("clone");
    assert_eq!(clone_guid, "1400000000");
    assert_eq!(clone_desc, "1400000001");
    assert!(app.test_is_new());
    {
        let form = app.test_form();
        assert_eq!(form.text("$IGUID"), "1400000000");
        assert_eq!(form.text("$INAME"), "Cloned Writing Machine");
        assert_eq!(form.text("$IGUID_D"), "1400000001");
    }
    let out2 = dir.path().join("export-clone.xml");
    app.test_export_to(&out2).expect("export clone");
    let xml2 = fs::read_to_string(&out2).expect("clone export written");
    assert!(
        xml2.contains("<ModOp GUID='191388' Type=\"addNextSibling\">"),
        "{xml2}"
    );
    assert!(!xml2.contains("Type=\"Replace\""), "{xml2}");
    assert!(
        xml2.contains("<Asset><Template>GuildhouseItem</Template>"),
        "{xml2}"
    );
    assert!(xml2.contains("<GUID>1400000000</GUID>"), "{xml2}");
    assert!(
        xml2.contains("<Name>cloned_writing_machine</Name>"),
        "{xml2}"
    );
    assert!(
        xml2.contains(
            "<IconFilename>data/modgraphics/icons/icon_cloned_writing_machine.png</IconFilename>"
        ),
        "{xml2}"
    );
    assert!(
        xml2.contains("<InfoDescription>1400000001</InfoDescription>"),
        "{xml2}"
    );
    assert!(xml2.contains("<TradePrice>23456</TradePrice>"), "{xml2}");
    assert!(
        xml2.contains(
            "<ProductivityUpgrade><Value>55</Value><Percental>1</Percental></ProductivityUpgrade>"
        ),
        "{xml2}"
    );
    assert!(
        xml2.contains("<ProvideIndustrialization>1</ProvideIndustrialization>"),
        "{xml2}"
    );
    assert!(
        xml2.contains("<MaintenanceUpgrade><Value>10</Value>"),
        "{xml2}"
    );
    assert!(
        xml2.contains("<WorkforceAmountUpgrade><Value>-20</Value>"),
        "{xml2}"
    );
    assert!(
        xml2.contains("<ItemEffect><EffectTargets><Item><GUID>6000018</GUID></Item></EffectTargets></ItemEffect>"),
        "{xml2}"
    );
    assert!(xml2.trim_end().ends_with("</ModOps>"), "{xml2}");
    let doc2 = Document::parse(&xml2).expect("clone export parses");
    assert_eq!(
        doc2.root_element().and_then(|id| doc2.name(id)),
        Some("ModOps")
    );
    let status = app.test_export_status().expect("clone export status");
    assert!(status.contains("export_ok: true"), "{status}");
    assert!(status.contains("export_is_new: true"), "{status}");
    assert!(status.contains("export_guid: 1400000000"), "{status}");

    // ---- 4. Second asset: CultureItem 191057 ----
    assert!(app.test_bind_guid("191057"), "bind CultureItem 191057");
    let model = app.test_model().expect("model").clone();
    assert_eq!(model.guid, "191057");
    assert_eq!(model.template, "CultureItem");
    assert_eq!(model.item.rarity.as_deref(), Some("Common"));
    assert_eq!(model.item.allocation, None);
    assert_eq!(model.item.trade_price.as_deref(), Some("4300"));
    assert_eq!(model.attractiveness.as_deref(), Some("10"));
    assert_eq!(model.expedition.attributes.len(), 1);
    assert_eq!(
        model.expedition.attributes[0].attribute.as_deref(),
        Some("Faith")
    );
    assert_eq!(model.expedition.attributes[0].amount.as_deref(), Some("-5"));
    {
        let form = app.test_form();
        assert_eq!(form.text("$IGUID"), "191057");
        assert_eq!(form.text("$INAME"), "Domestic Cat");
        assert_eq!(form.text("$IGUID_D"), "13679");
        assert!(
            form.text("$IDESC").contains("Felis catus."),
            "{}",
            form.text("$IDESC")
        );
        assert_eq!(form.text("$IPRICE"), "4300");
        assert_eq!(form.text("$IATTRACTIVITY"), "10");
        assert_eq!(form.text("$IEXPGUID1"), "Faith");
        assert_eq!(form.text("$IEXP1"), "-5");
        assert_eq!(form.text("$BTEXP1"), "Faith");
        assert_eq!(form.combo_selected("$CBRARITY"), Some(0), "Common");
        assert_eq!(form.combo_selected("$CBALLOCATION"), Some(0));
        assert_eq!(form.combo_selected("$CBITEMTYPE"), Some(1));
        // Residents page stays hidden; switching tabs shows its controls.
        assert!(!form.is_visible_var("$IATTRACTIVITY"));
        assert!(form.select_tab("$TAB1", 2));
        assert!(form.is_visible_var("$IATTRACTIVITY"));
        assert!(!form.is_visible_var("$IPRODUCTIVITY"));
        assert_eq!(form.tab_page_count("$TAB1"), 7);
        assert!(form.select_tab("$TAB1", 0));
        assert!(form.is_visible_var("$IPRODUCTIVITY"));
        assert!(!form.is_visible_var("$IATTRACTIVITY"));
        // A second bind clears the old description state.
        assert_eq!(form.text("$LBACTIONTARGET"), "-");
    }

    // ---- 5. ActiveItem 191832 (ItemAction data, action page disabled) ----
    assert!(app.test_bind_guid("191832"), "bind ActiveItem 191832");
    let model = app.test_model().expect("model").clone();
    assert_eq!(model.template, "ActiveItem");
    assert_eq!(model.item.allocation.as_deref(), Some("SteamShip"));
    assert_eq!(model.item_action.active_buff.as_deref(), Some("191835"));
    assert_eq!(model.item_action.action_duration.as_deref(), Some("0:30"));
    assert_eq!(model.item_action.action_cooldown.as_deref(), Some("0:45"));
    assert!(!model.item_action.can_end_item_action);
    assert_eq!(model.expedition.base_morale.as_deref(), Some("0"));
    {
        let form = app.test_form();
        assert_eq!(form.text("$IGUID"), "191832");
        assert_eq!(form.combo_selected("$CBALLOCATION"), Some(10), "SteamShip");
        assert_eq!(form.text("$IACTIONACTIONDURATION"), "0:30");
        assert_eq!(form.text("$IACTIONACTIONCOOLDOWN"), "0:45");
        assert_eq!(form.text("$IACTIONBUFF"), "191835");
        assert_eq!(form.text("$BTACTIONBUFF"), "Ship Turbine");
        assert_eq!(form.text("$IEXPBASEMORALE"), "0");
        // Template != ItemSpecialAction → action controls disabled.
        assert!(!form.is_enabled_var("$IACTIONITEMACTION"));
        assert!(!form.is_enabled_var("$IACTIONCANENDITEMACTION"));
        assert!(!form.is_enabled_var("$IACTIONCHARGES"));
    }

    // ---- 6. Trigger radio panel ----
    app.test_radio("$CTRIGGERPOPULATION");
    {
        let form = app.test_form();
        assert!(form.is_checked("$CTRIGGERPOPULATION"));
        assert!(!form.is_checked("$CTRIGGERTRUE"));
        assert!(form.is_enabled_var("$LBLTRIG1"));
        assert!(form.is_enabled_var("$BTTRIGGERUNHIDEPOPULATION"));
        assert!(form.is_visible_var("$BTTRIGGERUNHIDEPOPULATION"));
        assert!(!form.is_visible_var("$BTTRIGGERUNHIDEOBJECT"));
        assert!(app.test_trigger().mode == modtool_gui::product::TriggerMode::Population);
    }
    app.test_radio("$CTRIGGERTRUE");
    {
        let form = app.test_form();
        assert!(form.is_checked("$CTRIGGERTRUE"));
        assert!(!form.is_enabled_var("$LBLTRIG1"));
        assert!(!form.is_enabled_var("$BTTRIGGERUNHIDEPOPULATION"));
        assert!(app.test_trigger().mode == modtool_gui::product::TriggerMode::Always);
    }

    // ---- 7. Straightforward buttons on 110936 again ----
    assert!(app.test_bind_guid("110936"));
    // Default effect target list button (QREFRESHLIST over _lEffectsGuildhouse).
    app.test_click("$BTDEFAULTEFFECTTARGETSGH");
    assert_eq!(app.test_form().listview_count("$LTARGETLIST"), 5);
    {
        let model = app.test_model().expect("model");
        assert_eq!(
            model.item_effect.targets,
            vec![
                "193400".to_owned(),
                "193770".to_owned(),
                "193856".to_owned(),
                "193875".to_owned(),
                "6000018".to_owned()
            ]
        );
    }
    app.test_click("$BTCLEARTARGET");
    assert_eq!(app.test_form().listview_count("$LTARGETLIST"), 0);
    assert!(
        app.test_model()
            .expect("model")
            .item_effect
            .targets
            .is_empty()
    );

    // Trader filter populates the origin list; Clear empties it.
    app.test_click("$BTOLDNATE");
    let origins_after_filter = app.test_form().listview_count("$LORIGINSLIST");
    assert!(origins_after_filter > 0, "Nate trader lists found");
    assert_eq!(
        origins_after_filter,
        app.test_model().expect("model").origins.len()
    );
    app.test_click("$BTCLEARORIGIN");
    assert_eq!(app.test_form().listview_count("$LORIGINSLIST"), 0);

    // $BTREMOVEMODE: toggles the sign and adds/removes the legacy 1591/1955
    // replace-input rows; $BTREMOVECLEAR clears the input-amount product.
    app.test_commit("$LREMOVEGUID", "1010196");
    app.test_commit("$IREMOVEAMOUNT", "-2");
    assert_eq!(
        app.test_model().expect("model").factory.input_amounts[0]
            .amount
            .as_deref(),
        Some("-2")
    );
    app.test_click("$BTREMOVEMODE");
    {
        let form = app.test_form();
        assert_eq!(form.text("$IREMOVEAMOUNT"), "1");
        assert_eq!(form.text("$LREMOVE"), "Timber");
        assert_eq!(form.text("$LREMOVEGUID"), "1010196");
        assert_eq!(form.listview_count("$LREPLACE"), 2);
        assert_eq!(form.listview_cell("$LREPLACE", 0, 2), "1591");
        assert_eq!(form.listview_cell("$LREPLACE", 0, 3), "1010196");
        assert_eq!(form.listview_cell("$LREPLACE", 1, 2), "1955");
    }
    app.test_click("$BTREMOVEMODE");
    {
        let form = app.test_form();
        assert_eq!(form.text("$IREMOVEAMOUNT"), "-1");
        assert_eq!(form.listview_count("$LREPLACE"), 0);
        assert_eq!(form.text("$LREMOVEGUID"), "1010196");
    }
    app.test_click("$BTREMOVECLEAR");
    assert_eq!(app.test_form().text("$LREMOVE"), "");
    assert_eq!(app.test_form().text("$LREMOVEGUID"), "");
    assert!(
        app.test_model()
            .expect("model")
            .factory
            .input_amounts
            .is_empty()
    );

    // $CNATETRELAWNEY / $CNATEARCTIC + HANDLENATECONTROL.
    app.test_check("$CNATETRELAWNEY", true);
    assert!(app.test_form().is_enabled_var("$LCRAFTITEMS"));
    assert!(app.test_form().is_enabled_var("$ICRAFTAMOUNT"));
    assert!(app.test_model().expect("model").nate_trelawney);
    app.test_check("$CNATETRELAWNEY", false);
    assert!(!app.test_form().is_enabled_var("$LCRAFTITEMS"));
    assert!(!app.test_model().expect("model").nate_trelawney);

    // Helper GUI inputs commit into the app state.
    app.test_commit("$ICRAFTAMOUNT", "15");
    app.test_commit("$INEEDAMOUNT", "-20");
    assert_eq!(
        app.test_helper_state(),
        ("15".to_owned(), String::new(), "-20".to_owned())
    );

    // ---- 7b. GLOBALFINDER catalog + INFOBOX help panel wiring ----
    let catalog = app.test_finder_catalog();
    assert!(
        !catalog.is_empty(),
        "finder catalog seeded from the loaded catalog"
    );
    let hits = catalog.search("Writing");
    assert!(
        hits.iter()
            .any(|entry| entry.guid == "110936" && entry.template_text() == "GuildhouseItem"),
        "{hits:?}"
    );
    app.test_click("$BTHELP");
    {
        let panel = app.test_help_panel().expect("INFOBOX help panel opened");
        assert!(panel.is_visible());
        assert_eq!(panel.current_tag(), "#itemeditor");
        assert!(!panel.content_text().trim().is_empty());
    }

    // ---- 8. Language switch rebuilds the form and re-syncs the model ----
    // Re-binding after the export reads the working DOM: the asset now carries
    // the new text GUID 1400000000 (the description text itself is not part of
    // assets.xml; language files are not exported).
    assert_eq!(app.test_form().text("$IGUID_D"), "1400000000");
    assert_eq!(app.test_form().text("$IDESC"), "1400000000");
    app.test_switch_language();
    assert!(
        app.test_help_panel().is_none(),
        "language switch closes the help panel"
    );
    assert_eq!(app.test_form().text("$LBTOP"), "Items");
    assert_eq!(app.test_form().text("$IGUID"), "110936");
    assert_eq!(app.test_form().text("$INAME"), "Writing Machine");
    assert_eq!(app.test_form().text("$IDESC"), "1400000000");
    assert_eq!(app.test_form().text("$IPRICE"), "23456");
    assert_eq!(
        app.test_model().expect("model").item.trade_price.as_deref(),
        Some("23456")
    );
    app.test_switch_language();
    assert_eq!(app.test_form().text("$LBTOP"), "Item Editor");
    assert_eq!(app.test_form().text("$INAME"), "Writing Machine");
    assert_eq!(app.test_form().text("$IPRICE"), "23456");
    assert!(app.test_form().is_checked("$CTRIGGERTRUE"));

    // ---- 9. Wave 7a QUICKLOAD / GETOBJECTPERCENT / GETOBJECTREPLACE arms ----
    // $BTADDTARGETGROUP (73433–73441): effect target appended to the model and
    // $LTARGETLIST.
    app.test_set_picker_result("193400");
    app.test_click("$BTADDTARGETGROUP");
    assert_eq!(
        app.test_model().expect("model").item_effect.targets,
        vec!["193400".to_owned()]
    );
    assert_eq!(app.test_form().listview_count("$LTARGETLIST"), 1);
    assert_eq!(
        app.test_form().listview_cell("$LTARGETLIST", 0, 1),
        "193400"
    );
    assert!(
        !app.test_form()
            .listview_cell("$LTARGETLIST", 0, 0)
            .is_empty()
    );

    // $BTPEEK (ITEM_EDITOR 73012–73014): traces the listed target GUIDs.
    app.test_capture_peek();
    app.test_click("$BTPEEK");
    assert_eq!(app.test_peek_rows(), Some(vec!["193400".to_owned()]));

    // $BTADDORIGINGROUP (73428–73432): origin row with TEXTFORID + list GUID.
    app.test_set_picker_result("1010196");
    app.test_click("$BTADDORIGINGROUP");
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.origins.len(), 1);
        assert_eq!(model.origins[0].name.as_deref(), Some("Timber"));
        assert_eq!(model.origins[0].list_type, "1010196");
        assert_eq!(model.origins[0].weight, None);
    }
    assert_eq!(app.test_form().listview_count("$LORIGINSLIST"), 1);
    assert_eq!(
        app.test_form().listview_cell("$LORIGINSLIST", 0, 0),
        "Timber"
    );
    assert_eq!(
        app.test_form().listview_cell("$LORIGINSLIST", 0, 1),
        "1010196"
    );

    // $BTREPLACEWORKFORCE (73278–73283) / $BTADDFERTILITY (73284–73289).
    app.test_set_picker_result("1010052");
    app.test_click("$BTREPLACEWORKFORCE");
    assert_eq!(app.test_form().text("$IREPLACEWORKFORCEGUID"), "1010052");
    assert_eq!(
        app.test_form().text("$BTREPLACEWORKFORCE"),
        "Farmer Workforce"
    );
    assert_eq!(
        app.test_model()
            .expect("model")
            .building
            .replacing_workforce
            .as_deref(),
        Some("1010052")
    );
    app.test_set_picker_result("1010571");
    app.test_click("$BTADDFERTILITY");
    assert_eq!(app.test_form().text("$IADDFERTILITYGUID"), "1010571");
    assert_eq!(app.test_form().text("$BTADDFERTILITY"), "Grain Fertility");
    assert_eq!(
        app.test_model()
            .expect("model")
            .factory
            .added_fertility
            .as_deref(),
        Some("1010571")
    );

    // $BTREPLACEADD (72980–72985, GETOBJECTREPLACE): OldInput → NewInput row.
    app.test_set_picker_replace("1010196", "1010192");
    app.test_click("$BTREPLACEADD");
    {
        let model = app.test_model().expect("model");
        assert_eq!(model.factory.replace_inputs.len(), 1);
        assert_eq!(
            model.factory.replace_inputs[0].old_input.as_deref(),
            Some("1010196")
        );
        assert_eq!(
            model.factory.replace_inputs[0].new_input.as_deref(),
            Some("1010192")
        );
    }
    assert_eq!(app.test_form().listview_count("$LREPLACE"), 1);
    assert_eq!(app.test_form().listview_cell("$LREPLACE", 0, 0), "Timber");
    assert_eq!(app.test_form().listview_cell("$LREPLACE", 0, 1), "Grain");
    assert_eq!(app.test_form().listview_cell("$LREPLACE", 0, 2), "1010196");
    assert_eq!(app.test_form().listview_cell("$LREPLACE", 0, 3), "1010192");

    // $LREMOVE (72973–72979): #_pProduct sets $LREMOVE / $LREMOVEGUID and the
    // InputAmountUpgrade last row.
    app.test_commit("$IREMOVEAMOUNT", "5");
    app.test_set_picker_result("1010196");
    app.test_click("$LREMOVE");
    assert_eq!(app.test_form().text("$LREMOVE"), "Timber");
    assert_eq!(app.test_form().text("$LREMOVEGUID"), "1010196");
    {
        let model = app.test_model().expect("model");
        let entry = model
            .factory
            .input_amounts
            .last()
            .expect("InputAmountUpgrade row");
        assert_eq!(entry.product.as_deref(), Some("1010196"));
        assert_eq!(entry.amount.as_deref(), Some("5"));
    }

    // $BTADDITIONAL (73444–73458): product + ratio/cycle list row.
    app.test_commit("$IADDPRODUCT", "2");
    app.test_commit("$ICYCLE", "6");
    app.test_set_picker_result("1010192");
    app.test_click("$BTADDITIONAL");
    {
        let model = app.test_model().expect("model");
        let entry = model
            .factory
            .additional_outputs
            .last()
            .expect("additional output row");
        assert_eq!(entry.product.as_deref(), Some("1010192"));
        assert_eq!(entry.amount.as_deref(), Some("2"));
        assert_eq!(entry.additional_output_cycle.as_deref(), Some("6"));
        assert!(!entry.force_same_as_factory_output);
    }
    let action_rows = app.test_form().listview_count("$LGUILDHOUSEACTIONS");
    assert_eq!(action_rows, 1);
    assert_eq!(
        app.test_form().listview_cell("$LGUILDHOUSEACTIONS", 0, 0),
        "Grain"
    );
    assert_eq!(
        app.test_form().listview_cell("$LGUILDHOUSEACTIONS", 0, 1),
        "2/6"
    );
    assert_eq!(
        app.test_form().listview_cell("$LGUILDHOUSEACTIONS", 0, 2),
        "1010192"
    );

    // $BTALLOW1..4 (73471–73494): #_sShips sets $IALLOWGUIDn / $BTALLOWn and
    // rebuilds the shipyard assembly option list.
    app.test_set_picker_result("100438");
    app.test_click("$BTALLOW1");
    assert_eq!(app.test_form().text("$IALLOWGUID1"), "100438");
    assert_eq!(app.test_form().text("$BTALLOW1"), "Schooner");
    assert_eq!(
        app.test_model().expect("model").shipyard_assembly_options,
        vec!["100438".to_owned()]
    );

    // $BTADDPASSIVELIST (73023–73027): passive trade pool item.
    app.test_set_picker_result("1010196");
    app.test_click("$BTADDPASSIVELIST");
    {
        let model = app.test_model().expect("model");
        let passive = model
            .passive_trade
            .as_ref()
            .expect("PassiveTradeGoodGenUpgrade");
        assert_eq!(
            passive
                .pool_items
                .last()
                .and_then(|entry| entry.item_link.as_deref()),
            Some("1010196")
        );
    }
    assert_eq!(app.test_form().listview_count("$LPASSIVELIST"), 1);
    assert_eq!(
        app.test_form().listview_cell("$LPASSIVELIST", 0, 0),
        "Timber"
    );
    assert_eq!(
        app.test_form().listview_cell("$LPASSIVELIST", 0, 1),
        "1010196"
    );

    // $BTCRAFTING (73294–73304, GETOBJECTPERCENT): product + percent row;
    // $ICRAFTAMOUNT defaults to 15 when empty/0.
    app.test_commit("$ICRAFTAMOUNT", "");
    app.test_set_picker_percent("1010192", "15");
    app.test_click("$BTCRAFTING");
    assert_eq!(app.test_form().text("$ICRAFTAMOUNT"), "15");
    {
        let model = app.test_model().expect("model");
        let entry = model.crafting_costs.last().expect("crafting cost row");
        assert_eq!(entry.product.as_deref(), Some("1010192"));
        assert_eq!(entry.amount.as_deref(), Some("15"));
    }
    assert_eq!(app.test_form().listview_count("$LCRAFTITEMS"), 1);
    assert_eq!(app.test_form().listview_cell("$LCRAFTITEMS", 0, 0), "Grain");
    assert_eq!(app.test_form().listview_cell("$LCRAFTITEMS", 0, 1), "15");
    assert_eq!(
        app.test_form().listview_cell("$LCRAFTITEMS", 0, 2),
        "1010192"
    );

    // $BTADDRESBONUS (73034–73048): resident input benefit, deduplicated by
    // the displayed product text.
    let bonus_before = app
        .test_model()
        .expect("model")
        .population
        .input_benefits
        .len();
    app.test_set_picker_result("1010196");
    app.test_click("$BTADDRESBONUS");
    let bonus_after = app
        .test_model()
        .expect("model")
        .population
        .input_benefits
        .len();
    assert_eq!(bonus_after, bonus_before + 1);
    let bonus_rows = app.test_form().listview_count("$LRESIDENTBONUS");
    assert_eq!(bonus_rows, bonus_after);
    assert_eq!(
        app.test_form()
            .listview_cell("$LRESIDENTBONUS", bonus_rows - 1, 2),
        "1010196"
    );
    app.test_set_picker_result("1010196");
    app.test_click("$BTADDRESBONUS");
    assert_eq!(
        app.test_model()
            .expect("model")
            .population
            .input_benefits
            .len(),
        bonus_after,
        "duplicate TEXTFORID entry is ignored"
    );

    // $BTNEEDPROVIDEADD (72990–73002): product + percent from $INEEDAMOUNT.
    app.test_commit("$INEEDAMOUNT", "-20");
    app.test_set_picker_result("1010196");
    app.test_click("$BTNEEDPROVIDEADD");
    {
        let model = app.test_model().expect("model");
        let entry = model
            .residence
            .good_consumptions
            .last()
            .expect("good consumption row");
        assert_eq!(entry.provided_need.as_deref(), Some("1010196"));
        assert_eq!(entry.amount_in_percent.as_deref(), Some("-20"));
    }
    assert_eq!(app.test_form().listview_count("$LNEEDBONUS"), 1);
    assert_eq!(app.test_form().listview_cell("$LNEEDBONUS", 0, 0), "Timber");
    assert_eq!(app.test_form().listview_cell("$LNEEDBONUS", 0, 1), "-20 %");
    assert_eq!(
        app.test_form().listview_cell("$LNEEDBONUS", 0, 2),
        "1010196"
    );

    // $BTPROVIDEBUILDING / $BTPROVIDEPRODUCT (73459–73470): last
    // NeedProvideNeed pair + button labels.
    app.test_set_picker_result("1010192");
    app.test_click("$BTPROVIDEBUILDING");
    assert_eq!(app.test_form().text("$IPROVIDEBUILDINGGUID"), "1010192");
    assert_eq!(app.test_form().text("$BTPROVIDEBUILDING"), "Grain");
    app.test_set_picker_result("1010196");
    app.test_click("$BTPROVIDEPRODUCT");
    assert_eq!(app.test_form().text("$IPROVIDEPRODUCTGUID"), "1010196");
    assert_eq!(app.test_form().text("$BTPROVIDEPRODUCT"), "Timber");
    {
        let model = app.test_model().expect("model");
        let entry = model
            .residence
            .need_provides
            .last()
            .expect("NeedProvideNeed pair");
        assert_eq!(entry.provided_need.as_deref(), Some("1010192"));
        assert_eq!(entry.substitute_need.as_deref(), Some("1010196"));
    }

    // $BTEXP1..6 (CHECKEXPEDITION → SETEXPEDITION 49320–49334): #_lExpedition,
    // $ODICTEXP mapping, Perk* amount 1 vs ability amount 15.
    app.test_set_picker_result("12260");
    app.test_click("$BTEXP1");
    assert_eq!(app.test_form().text("$BTEXP1"), "Jack of all Traits");
    assert_eq!(app.test_form().text("$IEXPGUID1"), "PerkJackOfAllTraits");
    assert_eq!(app.test_form().text("$IEXP1"), "1");
    app.test_set_picker_result("3924");
    app.test_click("$BTEXP2");
    assert_eq!(app.test_form().text("$BTEXP2"), "Medicine");
    assert_eq!(app.test_form().text("$IEXPGUID2"), "Medicine");
    assert_eq!(app.test_form().text("$IEXP2"), "15");
    {
        let model = app.test_model().expect("model");
        let attributes = &model.expedition.attributes;
        assert!(
            attributes.iter().any(|entry| {
                entry.attribute.as_deref() == Some("PerkJackOfAllTraits")
                    && entry.amount.as_deref() == Some("1")
            }),
            "{attributes:?}"
        );
        assert!(
            attributes.iter().any(|entry| {
                entry.attribute.as_deref() == Some("Medicine")
                    && entry.amount.as_deref() == Some("15")
            }),
            "{attributes:?}"
        );
    }

    // $BTACTIONBUFF (72924–72932): #_tBuff sets $IACTIONBUFF / $BTACTIONBUFF
    // and opens the item PROPSPREVIEW panel.
    app.test_set_picker_result("191835");
    app.test_click("$BTACTIONBUFF");
    assert_eq!(app.test_form().text("$IACTIONBUFF"), "191835");
    assert_eq!(app.test_form().text("$BTACTIONBUFF"), "Ship Turbine");
    assert_eq!(
        app.test_model()
            .expect("model")
            .item_action
            .active_buff
            .as_deref(),
        Some("191835")
    );

    // Trigger target pick (CHECKTRIGGERRADIO): object target gets GUID, amount
    // 1 and label; an empty paired row receives the same target.
    app.test_radio("$CTRIGGEROBJECT");
    let unlock_object_was_empty = app.test_trigger().unlock_object.guid.trim().is_empty();
    app.test_set_picker_result("15000001");
    app.test_click("$BTTRIGGERUNHIDEOBJECT");
    assert_eq!(app.test_form().text("$BTTRIGGERUNHIDEOBJECT"), "Workers");
    assert_eq!(app.test_form().text("$ITRIGGERUNHIDEOBJECT"), "1");
    assert_eq!(
        app.test_form().text("$ITRIGGERUNHIDEOBJECTGUID"),
        "15000001"
    );
    let trigger = app.test_trigger().clone();
    assert_eq!(trigger.unhide_object.guid, "15000001");
    assert_eq!(trigger.unhide_object.amount, "1");
    assert_eq!(trigger.unhide_object.label, "Workers");
    if unlock_object_was_empty {
        assert_eq!(trigger.unlock_object.guid, "15000001");
        assert_eq!(trigger.unlock_object.amount, "1");
    }

    // $BTSHOWMYITEMS (SHOWRELATEDITEMS 43780–43793): catalog query → native
    // picker → LOADOBJECT (re-binds CultureItem 191057).
    app.test_set_picker_result("191057");
    app.test_click("$BTSHOWMYITEMS");
    assert_eq!(app.test_form().text("$IGUID"), "191057");
    assert_eq!(app.test_model().expect("model").guid, "191057");

    // Wave 7b: IMPORTOBJECT (49386–49394) via F9 → LOADOBJECT.
    let _ = modtool_gui::app::take_pending_load_guid();
    app.test_set_import_result(Some("Writing Machine->110936"));
    app.test_key(0x78, false);
    assert_eq!(app.test_form().text("$IGUID"), "110936");
    assert_eq!(app.test_model().expect("model").guid, "110936");

    // Quick-save DEFSAVE ($DEFCANCEL) + DEFLOAD into a temp sandbox workspace.
    let quick_root = dir.path().join("quicksave");
    app.test_set_quick_root(&quick_root);
    app.test_form().set_text("$INAME", "Quick Saved Item");
    app.test_click("$DEFCANCEL");
    let quick_file = quick_root.join("Temp").join("items.quick");
    assert!(quick_file.is_file(), "DEFSAVE writes items.quick");
    app.test_form().set_text("$INAME", "Changed");
    app.test_quick_load();
    assert_eq!(app.test_form().text("$INAME"), "Quick Saved Item");
    assert!(!quick_file.exists(), "DEFLOAD consumes items.quick");

    // Cross-editor handoff: a Farm GUID queues Farm + the pending GUID.
    app.test_load_finder_result("1010262");
    assert_eq!(app.run_loop(), Some(EditorKind::Farm));
    assert_eq!(
        modtool_gui::app::take_pending_load_guid().as_deref(),
        Some("1010262")
    );
    drop(app);
}

/// Default GUID constant is the real retail Writing Machine.
#[test]
fn default_item_guid_is_writing_machine() {
    assert_eq!(DEFAULT_ITEM_GUID, "110936");
}
