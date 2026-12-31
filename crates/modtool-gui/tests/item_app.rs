//! The Item editor in a real window (`ITEM_EDITOR`, 72712): loading, changing
//! and saving items of the game.

use std::fs;
use std::path::Path;

use modtool_core::asset_xml::Document;
use modtool_features::export::SaveXml;
use modtool_gui::editors::item::{DEFAULT_ITEM_GUID, ItemApp};
use modtool_gui::editors::trigger_state::TriggerMode;
use modtool_gui::program::app::{EditorKind, LaunchOptions, take_pending_load_guid};
use modtool_gui::ui::form::Lang;

const TARGETS: &str = "$LTARGETLIST";
const ORIGINS: &str = "$LORIGINSLIST";

fn options() -> LaunchOptions {
    LaunchOptions {
        editor: EditorKind::Item,
        lang: Lang::English,
        auto_close_ms: Some(180_000),
        ..Default::default()
    }
}

/// The editor with an item of the game; `None` without assets.xml.
fn open(guid: &str, editor_files: Option<&Path>) -> Option<ItemApp> {
    let mut opts = options();
    opts.guid = Some(guid.to_owned());
    opts.editor_files = editor_files.map(Path::to_path_buf);
    opts.exit_after_bind = true;
    let mut app = ItemApp::new(opts).expect("window");
    assert_eq!(app.run_loop(), None);
    if app.test_model().is_none() {
        eprintln!("no assets.xml, skipped");
        return None;
    }
    Some(app)
}

fn check_texts(app: &ItemApp, texts: &[(&str, &str)]) {
    for (var, text) in texts {
        assert_eq!(app.test_form().text(var), *text, "{var}");
    }
}

fn check_enabled(app: &ItemApp, enabled: &[&str], disabled: &[&str]) {
    for var in enabled {
        assert!(app.test_form().is_enabled_var(var), "{var} is enabled");
    }
    for var in disabled {
        assert!(!app.test_form().is_enabled_var(var), "{var} is disabled");
    }
}

fn rows(app: &ItemApp, list: &str) -> Vec<Vec<String>> {
    let form = app.test_form();
    (0..form.listview_count(list))
        .map(|row| form.listview_cells(list, row, 4))
        .map(|mut cells| {
            while cells.last().is_some_and(String::is_empty) {
                cells.pop();
            }
            cells
        })
        .collect()
}

fn sorted_lines(model: &impl std::fmt::Debug) -> Vec<String> {
    let mut lines: Vec<String> = format!("{model:#?}").lines().map(str::to_owned).collect();
    lines.sort();
    lines
}

fn export(app: &mut ItemApp, path: &Path) -> String {
    let xml = app.test_export_to(path).expect("exported file");
    Document::parse(&xml).expect("well-formed export");
    xml
}

fn check_xml(xml: &str, parts: &[&str], missing: &[&str]) {
    for part in parts {
        assert!(xml.contains(part), "{part} is missing in {xml}");
    }
    for part in missing {
        assert!(!xml.contains(part), "{part} is in {xml}");
    }
}

#[test]
fn starts_without_game_data() {
    let mut opts = options();
    opts.no_load = true;
    let app = ItemApp::new(opts).expect("window");
    check_texts(
        &app,
        &[
            ("$LBTOP", "Item Editor"),
            ("$LBAPPTITLE", ""),
            ("$IPRICE", "100000"),
            ("$LBACTIONTARGET", "-"),
        ],
    );
    for (combo, row) in [
        ("$CBRARITY", 4),
        ("$CBALLOCATION", 0),
        ("$CBITEMTYPE", 1),
        ("$IACTIONITEMACTION", 0),
        ("$IACTIONTARGET", 0),
        ("$IACTIONSCOPE", 0),
    ] {
        assert_eq!(app.test_form().combo_selected(combo), Some(row), "{combo}");
    }
    assert!(app.test_form().is_checked("$CTRIGGERTRUE"));
    check_enabled(
        &app,
        &["$CTRIGGERUNLOCK"],
        &[
            "$LBLTRIG1",
            "$BTTRIGGERUNHIDEOBJECT",
            "$ITRIGGERUNLOCKOBJECT",
        ],
    );
    assert!(app.test_model().is_none());
}

#[test]
fn loads_items() {
    let Some(mut app) = open(DEFAULT_ITEM_GUID, None) else {
        return;
    };
    check_texts(
        &app,
        &[
            ("$IGUID", "110936"),
            ("$IGUID_D", "110939"),
            ("$INAME", "Writing Machine"),
            (
                "$IDESC",
                "Workers are enthused by the new system of written labour notes to reward their efforts.",
            ),
            ("$BTTEMPLATE", "GuildhouseItem"),
            ("$IPRICE", "17500"),
            ("$IMAXSTACK", "1"),
            ("$IMAINTENANCEUPGRADE", "10"),
            ("$IWORKFORCE", "-20"),
            ("$IPRODUCTIVITY", ""),
            ("$LBACTIONTARGET", "-"),
        ],
    );
    let form = app.test_form();
    assert_eq!(form.combo_selected("$CBRARITY"), Some(1), "Uncommon");
    assert_eq!(form.combo_selected("$CBALLOCATION"), Some(0), "Guildhouse");
    assert_eq!(form.combo_selected("$CBITEMTYPE"), Some(0), "Normal");
    assert_eq!(rows(&app, TARGETS).len(), 1);
    assert_eq!(rows(&app, TARGETS)[0][1], "6000018");
    // No action and no crafting for this item.
    check_enabled(
        &app,
        &["$IPOWERDISTANCE"],
        &[
            "$IACTIONITEMACTION",
            "$BTACTIONBUFF",
            "$LCRAFTITEMS",
            "$BTCRAFTING",
        ],
    );
    let model = app.test_model().expect("item");
    assert_eq!(model.item.item_type.as_deref(), Some("Normal"));
    assert_eq!(model.item.allocation.as_deref(), Some("GuildHouse"));

    assert!(app.test_bind_guid("191057"), "CultureItem");
    check_texts(
        &app,
        &[
            ("$INAME", "Domestic Cat"),
            ("$IGUID_D", "13679"),
            ("$IATTRACTIVITY", "10"),
            ("$IEXPGUID1", "Faith"),
            ("$IEXP1", "-5"),
            ("$BTEXP1", "Faith"),
        ],
    );
    let model = app.test_model().expect("item");
    assert_eq!(model.item.allocation, None);
    assert_eq!(model.expedition.attributes.len(), 1);

    let Some(app) = open("191832", None) else {
        return;
    };
    check_texts(
        &app,
        &[
            ("$IACTIONACTIONDURATION", "0:30"),
            ("$IACTIONACTIONCOOLDOWN", "0:45"),
            ("$IACTIONBUFF", "191835"),
            ("$BTACTIONBUFF", "Ship Turbine"),
            ("$IEXPBASEMORALE", "0"),
            ("$IEXPGUID1", "Navigation"),
            ("$IEXP1", "20"),
        ],
    );
    let allocation = app.test_form().combo_selected("$CBALLOCATION");
    assert_eq!(allocation, Some(10), "SteamShip");
    check_enabled(&app, &[], &["$IACTIONITEMACTION", "$IACTIONCHARGES"]);
}

#[test]
fn saves_changes_and_clones() {
    let Some(mut app) = open(DEFAULT_ITEM_GUID, None) else {
        return;
    };
    let folder = tempfile::tempdir().expect("temp folder");
    let file = folder.path().join("export.xml");
    let unchanged = export(&mut app, &file);
    check_xml(
        &unchanged,
        &[
            "<!-- Author: ",
            "<ModOp GUID='110936' Type=\"Replace\" Path=\"/\">",
            "<Template>GuildhouseItem</Template>",
            // 56398
            "<Name>writing_machine</Name>",
            "<IconFilename>data/ui/2kimages/main/3dicons/machine_items/icon_writing_machine.png</IconFilename>",
            "<InfoDescription>110939</InfoDescription>",
            "<BuildingDecoration>142628</BuildingDecoration>",
            "<ModToolItemCraftable>",
        ],
        // The original makes a specialist of it (56404) and writes an expedition text.
        &["addNextSibling", "<ItemType>", "<FluffText>"],
    );

    app.test_commit("$IPRICE", "23456");
    app.test_commit("$IPRODUCTIVITY", "55");
    app.test_commit("$IATTACKRANGE", "12");
    app.test_check("$CINDUSTRIALIZABLEUPGRADE", true);
    app.test_commit("$IDESC", "A brand new description.");
    let changed = [
        "<TradePrice>23456</TradePrice>",
        "<ProductivityUpgrade><Value>55</Value><Percental>1</Percental></ProductivityUpgrade>",
        "<AttackRangeUpgrade><Value>12</Value><Percental>1</Percental></AttackRangeUpgrade>",
        "<ProvideIndustrialization>1</ProvideIndustrialization>",
        "<BuildingDecoration>142628</BuildingDecoration>",
    ];
    let xml = export(&mut app, &file);
    check_xml(&xml, &changed, &["<InfoDescription>110939<"]);
    // A changed description gets a text number of its own, once.
    check_xml(&xml, &["<InfoDescription>1400000000<"], &[]);
    assert_eq!(app.test_form().text("$IGUID_D"), "1400000000");
    assert_eq!(export(&mut app, &file), xml, "saving twice gives the same");

    // Clone: everything stays, only the numbers and the name are new.
    app.test_clone("Cloned Writing Machine");
    let guid = app.test_form().text("$IGUID");
    let description = app.test_form().text("$IGUID_D");
    assert_ne!(guid, description);
    let clone = export(&mut app, &file);
    check_xml(&clone, &changed, &["Type=\"Replace\""]);
    check_xml(
        &clone,
        &[
            "<ModOp GUID='191388' Type=\"addNextSibling\">",
            "<Name>cloned_writing_machine</Name>",
            "icon_writing_machine.png</IconFilename>",
            &format!("<GUID>{guid}</GUID>"),
            &format!("<InfoDescription>{description}</InfoDescription>"),
            "<GUID>6000018</GUID>",
        ],
        &[],
    );

    let icon = folder.path().join("icon_item.png");
    fs::write(&icon, b"\x89PNG\r\n\x1a\n").expect("icon");
    app.test_set_current_icon(&icon.to_string_lossy());
    let request = app.build_create_mod_request().expect("request");
    assert_eq!(request.export.object_name, "Cloned Writing Machine");
    assert_eq!(request.export.object_guid, guid);
    assert_eq!(request.export.region, "");
    assert_eq!(request.export.icon_source.as_deref(), Some(icon.as_path()));
    let names = format!("{guid} (object name);{description} (description text);");
    assert!(
        request.collector.starts_with(&names),
        "{}",
        request.collector
    );
    let SaveXml::Inline(xml) = &request.export.save else {
        panic!("inline XML expected");
    };
    check_xml(
        xml,
        &["icon_cloned_writing_machine.png</IconFilename>"],
        &[],
    );

    // The loaded game data was not touched.
    assert!(app.test_bind_guid("110936"));
    check_texts(&app, &[("$IGUID_D", "110939"), ("$IPRICE", "17500")]);
    assert_eq!(export(&mut app, &file), unchanged);
}

/// Every item of the game that has something in the lists is saved as it was.
#[test]
fn unchanged_items_keep_their_values() {
    let Some(mut app) = open(DEFAULT_ITEM_GUID, None) else {
        return;
    };
    let assets = std::env::var_os("MODTOOL_ASSETS_XML").expect("MODTOOL_ASSETS_XML");
    let loaded =
        modtool_gui::data::loader::load_assets_file(assets.as_ref(), &mut |_| {}).expect("game");
    let assets = &loaded.catalog.assets;
    let items: Vec<String> = assets
        .iter()
        .filter(|asset| asset.template.ends_with("Item"))
        .step_by(100)
        .map(|asset| asset.guid.clone())
        .collect();
    assert!(!items.is_empty());
    for guid in items {
        if !app.test_bind_guid(&guid) {
            let _ = take_pending_load_guid();
            continue;
        }
        let model = app.test_model().expect("item");
        let loaded = app.test_loaded_model().expect("item");
        // The lists are sorted by name.
        assert_eq!(sorted_lines(&loaded), sorted_lines(&model), "{guid}");
    }
}

#[test]
fn action_target_label_uses_todays_target_names() {
    let dir = tempfile::tempdir().expect("temp folder");
    let assets = dir.path().join("assets.xml");
    let target = |guid: &str, name: &str| {
        format!(
            "<Asset><Template>Target</Template><Values><Standard><GUID>{guid}</GUID><Name>{name}</Name></Standard></Values></Asset>"
        )
    };
    let asset_text = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><AssetList><Assets>
{}</Assets></AssetList>"#,
        [
            target("2001744", "Special Action"),
            target("501575", "Torpedo"),
            target("2001747", "Military Items Water"),
            target("501232", "Special Action Heal Incident"),
            target("2001748", "Special Action Repair"),
            target("500659", "Use Item In Area"),
            "<Asset><Template>ItemSpecialAction</Template><Values><Standard>\
             <GUID>1400000001</GUID><Name>Test Mortar</Name>\
             <InfoDescription>1400000002</InfoDescription></Standard>\
             <ItemAction><ItemAction>ITEM</ItemAction>\
             <ActionTarget>2001747</ActionTarget>\
             <ActionScope>TargetRadius</ActionScope></ItemAction>\
             </Values></Asset>"
                .to_owned(),
        ]
        .concat()
    );
    fs::write(&assets, asset_text).expect("write assets");
    let texts = dir.path().join("texts_english.xml");
    fs::write(
        &texts,
        "<TextExport><Texts><Text><GUID>1400000002</GUID><Text>Test description</Text></Text></Texts></TextExport>",
    )
    .expect("write texts");
    let editor_files = dir.path().join("EditorFiles");
    fs::create_dir_all(&editor_files).expect("folder");
    let opts = LaunchOptions {
        editor: EditorKind::Item,
        lang: Lang::English,
        assets: Some(assets),
        texts: Some(texts),
        editor_files: Some(editor_files),
        guid: Some("1400000001".to_owned()),
        exit_after_bind: true,
        ..options()
    };
    let mut app = ItemApp::new(opts).expect("window");
    assert_eq!(app.run_loop(), None);
    assert_eq!(app.test_form().text("$IACTIONTARGET"), "2001747");
    assert_eq!(app.test_form().text("$LBACTIONTARGET"), "Military Items Water");
    assert_eq!(
        app.test_model().expect("item").item_action.action_target.as_deref(),
        Some("2001747")
    );
    for (row, guid, name) in [
        (1, "2001744", "Special Action"),
        (2, "501575", "Torpedo"),
        (3, "2001747", "Military Items Water"),
        (4, "501232", "Special Action Heal Incident"),
        (5, "2001748", "Special Action Repair"),
        (6, "500659", "Use Item In Area"),
    ] {
        app.test_form().combo_select("$IACTIONTARGET", row);
        let id = app
            .test_form()
            .control_id_for_var("$IACTIONTARGET")
            .expect("combo id");
        app.test_event(modtool_gui::ui::native::UiEvent::Command {
            window: app.test_form().hwnd as isize,
            id,
            code: 1,
        });
        assert_eq!(app.test_form().text("$LBACTIONTARGET"), name);
        assert_eq!(
            app.test_model().expect("item").item_action.action_target.as_deref(),
            Some(guid)
        );
    }
    app.test_reload_with(|item| item.item_action.action_target = Some("0".to_owned()));
    assert_eq!(app.test_form().text("$LBACTIONTARGET"), "0");
}

/// A value the list does not have is shown and saved as it is. The original adds the row but
/// does not select it (49520, 49653).
#[test]
fn unknown_values_become_a_row() {
    let Some(mut app) = open(DEFAULT_ITEM_GUID, None) else {
        return;
    };
    app.test_reload_with(|item| {
        item.item_action.action_target = Some("0".to_owned());
        item.item.rarity = Some("Quest".to_owned());
    });
    let values = |app: &ItemApp| {
        let model = app.test_model().expect("item");
        (model.item_action.action_target, model.item.rarity)
    };
    let own = (Some("0".to_owned()), Some("Quest".to_owned()));
    check_texts(
        &app,
        &[
            ("$IACTIONTARGET", "0"),
            ("$LBACTIONTARGET", "0"),
            ("$CBRARITY", "Quest"),
        ],
    );
    assert_eq!(values(&app), own);
    app.test_form().combo_select("$IACTIONTARGET", 1);
    app.test_form().combo_select("$CBRARITY", 0);
    let chosen = (Some("2001744".to_owned()), Some("Common".to_owned()));
    assert_eq!(values(&app), chosen);
    app.test_form().combo_select("$IACTIONTARGET", 7);
    app.test_form().combo_select("$CBRARITY", 5);
    assert_eq!(values(&app), own);

    // The next item does not have the row, so its own rarity stays selected.
    app.test_reload_with(|item| item.item.rarity = Some("Epic".to_owned()));
    app.test_form().combo_select("$CBRARITY", 5);
    assert_eq!(app.test_form().combo_selected("$CBRARITY"), Some(3));
}

#[test]
fn lists_and_buttons() {
    let Some(mut app) = open(DEFAULT_ITEM_GUID, None) else {
        return;
    };
    // Target buttons add to the list; what is there already is skipped.
    app.test_click("$BTDEFAULTEFFECTTARGETSGH");
    let mut targets = app.test_model().expect("item").item_effect.targets;
    targets.sort();
    assert_eq!(targets, ["193400", "193770", "193856", "193875", "6000018"]);
    app.test_click("$BTDEFAULTEFFECTTARGETSGH");
    assert_eq!(rows(&app, TARGETS).len(), 5);
    app.test_click("$BTCLEARTARGET");
    app.test_set_picker_result("193400");
    app.test_click("$BTADDTARGETGROUP");
    assert_eq!(rows(&app, TARGETS)[0][1], "193400");
    app.test_capture_peek();
    app.test_click("$BTPEEK");
    assert_eq!(app.test_peek_rows(), Some(vec!["193400".to_owned()]));

    app.test_click("$BTCLEARORIGIN");
    app.test_click("$BTOLDNATE");
    let nate = rows(&app, ORIGINS).len();
    assert!(nate > 0);
    app.test_click("$BTELI");
    assert!(rows(&app, ORIGINS).len() > nate);
    app.test_click("$BTCLEARORIGIN");
    app.test_set_picker_result("1010196");
    app.test_click("$BTADDORIGINGROUP");
    assert_eq!(rows(&app, ORIGINS), [["Timber", "1010196"]]);

    // Adding an input instead of removing one.
    app.test_commit("$LREMOVEGUID", "1010196");
    app.test_commit("$IREMOVEAMOUNT", "-2");
    let inputs = app.test_model().expect("item").factory.input_amounts;
    assert_eq!(inputs[0].amount.as_deref(), Some("-2"));
    app.test_click("$BTREMOVEMODE");
    check_texts(&app, &[("$IREMOVEAMOUNT", "1"), ("$LREMOVE", "Timber")]);
    let replaced: Vec<_> = rows(&app, "$LREPLACE")
        .iter()
        .map(|row| row[2..].to_vec())
        .collect();
    assert_eq!(replaced, [["1591", "1010196"], ["1955", "1010196"]]);
    app.test_click("$BTREMOVEMODE");
    check_texts(&app, &[("$IREMOVEAMOUNT", "-1")]);
    assert!(rows(&app, "$LREPLACE").is_empty());
    app.test_click("$BTREMOVECLEAR");
    let model = app.test_model().expect("item");
    assert!(model.factory.input_amounts.is_empty());

    app.test_check("$CNATETRELAWNEY", true);
    check_enabled(&app, &["$LCRAFTITEMS", "$ICRAFTAMOUNT"], &[]);
    app.test_set_picker_percent("1010192", "15");
    app.test_click("$BTCRAFTING");
    check_texts(&app, &[("$ICRAFTAMOUNT", "15")]);
    assert_eq!(rows(&app, "$LCRAFTITEMS"), [["Grain", "15", "1010192"]]);

    app.test_set_picker_replace("1010196", "1010192");
    app.test_click("$BTREPLACEADD");
    let replaced = [["Timber", "Grain", "1010196", "1010192"]];
    assert_eq!(rows(&app, "$LREPLACE"), replaced);

    app.test_commit("$IADDPRODUCT", "2");
    app.test_commit("$ICYCLE", "6");
    app.test_set_picker_result("1010192");
    app.test_click("$BTADDITIONAL");
    assert_eq!(
        rows(&app, "$LGUILDHOUSEACTIONS"),
        [["Grain", "2/6", "1010192"]]
    );

    app.test_commit("$INEEDAMOUNT", "-20");
    app.test_set_picker_result("1010196");
    app.test_click("$BTNEEDPROVIDEADD");
    assert_eq!(rows(&app, "$LNEEDBONUS"), [["Timber", "-20 %", "1010196"]]);

    app.test_set_picker_result("1010196;1010192");
    app.test_click("$BTADDPASSIVELIST");
    let goods = [["Grain", "1010192"], ["Timber", "1010196"]];
    assert_eq!(rows(&app, "$LPASSIVELIST"), goods);
    app.test_commit("$IPASSIVETRADE", "10");

    app.test_commit("$ISUPPLYAMOUNT", "3");
    for _ in 0..2 {
        app.test_set_picker_result("1010196");
        app.test_click("$BTADDRESBONUS");
    }
    assert_eq!(rows(&app, "$LRESIDENTBONUS"), [["Timber", " ", "1010196"]]);

    // Double-clicks change the selected row.
    let form = app.test_form();
    for list in [
        "$LCRAFTITEMS",
        "$LGUILDHOUSEACTIONS",
        "$LNEEDBONUS",
        "$LREPLACE",
    ] {
        form.listview_select(list, 0);
    }
    app.test_set_picker_percent("1010196", "7");
    app.test_double_click("$LCRAFTITEMS");
    app.test_set_picker_percent("1010196", "4");
    app.test_double_click("$LGUILDHOUSEACTIONS");
    app.test_set_picker_percent("1010192", "30");
    app.test_double_click("$LNEEDBONUS");
    app.test_set_picker_replace("1010192", "1010196");
    app.test_double_click("$LREPLACE");
    let model = app.test_model().expect("item");
    assert_eq!(rows(&app, "$LCRAFTITEMS"), [["Timber", "7", "1010196"]]);
    assert_eq!(
        rows(&app, "$LGUILDHOUSEACTIONS"),
        [["Timber", "4/7", "1010196"]]
    );
    assert_eq!(rows(&app, "$LNEEDBONUS"), [["Grain", "30 %", "1010192"]]);
    let need = &model.residence.good_consumptions[0];
    assert_eq!(need.amount_in_percent.as_deref(), Some("30"));
    let replaced = &model.factory.replace_inputs[0];
    assert_eq!(replaced.old_input.as_deref(), Some("1010192"));
    let output = &model.factory.additional_outputs[0];
    assert_eq!(output.amount.as_deref(), Some("4"));
    assert_eq!(output.additional_output_cycle.as_deref(), Some("7"));
    let benefit = &model.population.input_benefits[0];
    assert_eq!(benefit.additional_supply.as_deref(), Some("3"));

    // On an empty place a double-click adds a row (72899).
    app.test_set_picker_replace("1010196", "1010192");
    app.test_double_click("$LREPLACE");
    let replaced = rows(&app, "$LREPLACE");
    assert_eq!(replaced.len(), 2);
    let new = replaced.iter().position(|row| row[2] == "1010196");
    app.test_form()
        .listview_select("$LREPLACE", new.expect("the new row"));
    app.test_form().listview_delete_selected("$LREPLACE");

    for (button, hidden, guid, name) in [
        (
            "$BTREPLACEWORKFORCE",
            "$IREPLACEWORKFORCEGUID",
            "1010052",
            "Farmer Workforce",
        ),
        (
            "$BTADDFERTILITY",
            "$IADDFERTILITYGUID",
            "1010571",
            "Grain Fertility",
        ),
        ("$LREMOVE", "$LREMOVEGUID", "1010196", "Timber"),
        ("$BTALLOW1", "$IALLOWGUID1", "100438", "Schooner"),
        (
            "$BTPROVIDEBUILDING",
            "$IPROVIDEBUILDINGGUID",
            "1010192",
            "Grain",
        ),
        (
            "$BTPROVIDEPRODUCT",
            "$IPROVIDEPRODUCTGUID",
            "1010196",
            "Timber",
        ),
        ("$BTEXP1", "$IEXPGUID1", "12260", "Jack of all Traits"),
        ("$BTEXP2", "$IEXPGUID2", "3924", "Medicine"),
        ("$BTACTIONBUFF", "$IACTIONBUFF", "191835", "Ship Turbine"),
    ] {
        app.test_set_picker_result(guid);
        app.test_click(button);
        let expected = match button {
            "$BTEXP1" => "PerkJackOfAllTraits",
            "$BTEXP2" => "Medicine",
            _ => guid,
        };
        check_texts(&app, &[(button, name), (hidden, expected)]);
    }
    check_texts(&app, &[("$IEXP1", "1"), ("$IEXP2", "15")]);

    let folder = tempfile::tempdir().expect("temp folder");
    let file = folder.path().join("export.xml");
    let xml = export(&mut app, &file);
    check_xml(
        &xml,
        &[
            "<GenProbability>10</GenProbability>",
            "<ItemLink>1010192</ItemLink>",
            "<ModToolItemHarbourActivity>",
            "<ReplacingWorkforce>1010052</ReplacingWorkforce>",
            "<NewOption>100438</NewOption>",
        ],
        &[],
    );

    // A right click empties a slot; without an amount it is not saved.
    app.test_right_click("$BTREPLACEWORKFORCE");
    app.test_right_click("$BTEXP2");
    check_texts(
        &app,
        &[
            ("$BTREPLACEWORKFORCE", ""),
            ("$IREPLACEWORKFORCEGUID", ""),
            ("$BTEXP2", ""),
        ],
    );
    let xml = export(&mut app, &file);
    check_xml(
        &xml,
        &["<Attribute>PerkJackOfAllTraits</Attribute>"],
        &["<ReplacingWorkforce>", "<Attribute>Medicine</Attribute>"],
    );

    // ZEROITEM keeps name, price and origins.
    app.test_clear();
    check_texts(
        &app,
        &[
            ("$INAME", "Writing Machine"),
            ("$IPRICE", "17500"),
            ("$IWORKFORCE", ""),
            ("$BTEXP1", ""),
        ],
    );
    assert_eq!(rows(&app, ORIGINS).len(), 1);
    let xml = export(&mut app, &file);
    check_xml(
        &xml,
        &["<TradePrice>17500</TradePrice>"],
        &[
            "<WorkforceAmountUpgrade>",
            "<GenPool>",
            "<EffectTargets><Item>",
        ],
    );
}

#[test]
fn residents_and_automatic_calculation() {
    let Some(mut app) = open(DEFAULT_ITEM_GUID, None) else {
        return;
    };
    // The item has no residents as targets: opening the page shows them grey.
    check_texts(&app, &[("$IRESIDENTSMAX", "0"), ("$LBACTIONTARGET", "-")]);
    app.test_open_page(2);
    check_enabled(&app, &[], &["$LBLWORKER", "$LBLFARMER", "$LBLELDER"]);
    app.test_click("$BTCLEARTARGET");
    assert_eq!(app.test_residents(), (0, false));
    // Without residents the value stays as it is.
    app.test_commit("$ISUPPLYAMOUNT", "3");
    app.test_commit("$IRESIDENTSMAX", "42");
    app.test_click("$BTCALC");
    check_texts(&app, &[("$IRESIDENTSMAX", "42"), ("$IBASE", "999")]);

    app.test_set_picker_result("1010344");
    app.test_click("$BTADDTARGETGROUP");
    assert_eq!(app.test_residents(), (1, true));
    check_texts(&app, &[("$IBASE", "20")]);
    check_enabled(&app, &["$LBLWORKER"], &["$LBLFARMER", "$LBLELDER"]);
    app.test_set_picker_result("1010196;1010192");
    app.test_click("$BTADDRESBONUS");
    app.test_click("$BTCALC");
    // 100 * 2 goods * 3 / 20
    check_texts(&app, &[("$IRESIDENTSMAX", "30")]);
    // Leaving the changed supply calculates, too.
    app.test_commit("$ISUPPLYAMOUNT", "5");
    app.test_leave("$ISUPPLYAMOUNT");
    check_texts(&app, &[("$IRESIDENTSMAX", "50")]);

    app.test_set_picker_result("1010343");
    app.test_click("$BTADDTARGETGROUP");
    assert_eq!(app.test_residents(), (2, true));
    app.test_click("$BTCALC");
    // Several kinds: 100 * 5 / 10
    check_texts(&app, &[("$IBASE", "10"), ("$IRESIDENTSMAX", "50")]);

    // The artistas, whom the original does not know.
    app.test_click("$BTCLEARTARGET");
    app.test_set_picker_result("5405");
    app.test_click("$BTADDTARGETGROUP");
    assert_eq!(app.test_residents(), (1, true));
    check_texts(&app, &[("$IBASE", "40")]);
    check_enabled(&app, &["$LBLARTISTA"], &["$LBLOBRERO", "$LBLELDER"]);
}

#[test]
fn residents_picker_counts_all_game_houses_of_each_kind() {
    // Lists of skyscrapers as today's game has them.
    let folder = tempfile::tempdir().expect("temp folder");
    let files = folder.path().join("EditorFiles");
    fs::create_dir_all(files.join("_lEffects")).expect("folder");
    let investors = ["601882", "601883", "601884", "601886", "601891"];
    let engineers = ["601888", "601889", "601890"];
    for (list, houses) in [
        (
            "194018",
            [&engineers[..], &investors[..], &["406"]].concat(),
        ),
        ("194019", investors.to_vec()),
        ("194020", engineers.to_vec()),
    ] {
        let houses: String = houses
            .iter()
            .map(|house| format!("<Item><GUID>{house}</GUID></Item>"))
            .collect();
        let text = format!(
            "<ModOps><ModOp><Asset><EffectTargetGUIDs>{houses}</EffectTargetGUIDs></Asset></ModOp></ModOps>"
        );
        let path = files.join(format!("_lEffects/{list} [Skyscrapers].xml"));
        fs::write(path, text).expect("list");
    }
    let Some(mut app) = open(DEFAULT_ITEM_GUID, Some(&files)) else {
        return;
    };
    app.test_open_page(2);
    let cases = [
        ("6086", "$LBLARTISTA", "30", "$LBLSCHOLAR"),
        ("24792", "$LBLJOURNALERO", "20", "$LBLELDER"),
        ("24793", "$LBLOBRERO", "30", "$LBLELDER"),
        ("406", "$LBLINVESTOR", "999", "$LBLELDER"),
        ("601882", "$LBLINVESTOR", "75", "$LBLENGINEER"),
        ("601883", "$LBLINVESTOR", "100", "$LBLENGINEER"),
        ("601884", "$LBLINVESTOR", "125", "$LBLENGINEER"),
        ("601886", "$LBLINVESTOR", "150", "$LBLENGINEER"),
        ("601891", "$LBLINVESTOR", "175", "$LBLENGINEER"),
        ("601888", "$LBLENGINEER", "60", "$LBLINVESTOR"),
        ("601889", "$LBLENGINEER", "80", "$LBLINVESTOR"),
        ("601890", "$LBLENGINEER", "100", "$LBLINVESTOR"),
    ];
    for (guid, enabled, ibase, disabled) in cases {
        app.test_click("$BTCLEARTARGET");
        app.test_set_picker_result(guid);
        app.test_click("$BTADDTARGETGROUP");
        assert_eq!(app.test_residents(), (1, true), "{guid}");
        check_texts(&app, &[("$IBASE", ibase)]);
        check_enabled(&app, &[enabled], &[disabled]);
    }
    // The effect lists of the game reach the same houses.
    for (pool, base) in [("194019", "75"), ("194020", "60")] {
        app.test_click("$BTCLEARTARGET");
        app.test_set_picker_result(pool);
        app.test_click("$BTADDTARGETGROUP");
        assert_eq!(app.test_residents(), (1, true), "{pool}");
        check_texts(&app, &[("$IBASE", base)]);
    }
    app.test_click("$BTCLEARTARGET");
    app.test_set_picker_result("194018");
    app.test_click("$BTADDTARGETGROUP");
    assert_eq!(app.test_residents(), (2, false));
    check_texts(&app, &[("$IBASE", "60")]);
    check_enabled(
        &app,
        &["$LBLENGINEER", "$LBLINVESTOR"],
        &["$LBLARTISTA", "$LBLELDER"],
    );
}

/// Origins, crafters and own effect lists of a saved mod.
#[test]
fn own_lists_are_loaded_and_saved() {
    let folder = tempfile::tempdir().expect("temp folder");
    let files = folder.path().join("EditorFiles");
    let write = |path: &str, text: &str| {
        let path = files.join(path);
        fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        fs::write(path, text).expect("file");
    };
    let list = "<ModOps><ModOp GUID=\"6000018\" Type=\"AddNextSibling\"><Asset>\
        <Template>ItemEffectTargetPool</Template><Values><Standard><GUID>1400000500</GUID>\
        <Name>my_list</Name></Standard><ItemEffectTargetPool><EffectTargetGUIDs><Item>\
        <GUID>1010344</GUID></Item></EffectTargetGUIDs></ItemEffectTargetPool></Values></Asset>\
        </ModOp></ModOps>";
    write("_lEffectsMODs/1400000500 [my_list_MOD].xml", list);
    let Some(mut app) = open(DEFAULT_ITEM_GUID, Some(&files)) else {
        return;
    };
    app.test_click("$BTCLEARTARGET");
    app.test_set_picker_result("1400000500");
    app.test_click("$BTADDTARGETGROUP");
    // The booster looks into the list.
    assert_eq!(app.test_residents(), (1, true));
    // 57235-57248: the mod contains the list and its name, once.
    app.test_set_export_root(folder.path());
    let request = app.build_create_mod_request().expect("request");
    let built = modtool_features::export::build_mod(&request.export).expect("build");
    let read = |file: &str| fs::read_to_string(built.mod_dir.join(file)).expect("file");
    let xml = read("data/config/export/main/asset/assets.xml");
    assert_eq!(xml.matches("<Name>my_list</Name>").count(), 1, "{xml}");
    let name = &rows(&app, TARGETS)[0][0];
    let texts = read("data/config/gui/texts_english.xml");
    assert_eq!(texts.matches("<GUID>1400000500</GUID>").count(), 1);
    check_xml(&texts, &[&format!("<Text>{name}</Text>")], &[]);
}

#[test]
fn triggers_quick_files_and_other_editors() {
    let Some(mut app) = open(DEFAULT_ITEM_GUID, None) else {
        return;
    };
    for (radio, mode, enabled) in [
        ("$CTRIGGERPOPULATION", TriggerMode::Population, true),
        ("$CTRIGGERTRUE", TriggerMode::Always, false),
        ("$CTRIGGEROBJECT", TriggerMode::Objects, true),
    ] {
        app.test_check(radio, true);
        assert_eq!(app.test_trigger().mode, mode);
        assert_eq!(app.test_form().is_enabled_var("$LBLTRIG1"), enabled);
    }
    app.test_set_picker_result("15000001");
    app.test_click("$BTTRIGGERUNHIDEOBJECT");
    assert_eq!(app.test_trigger().unhide_object.guid, "15000001");
    assert_eq!(app.test_trigger().unhide_object.label, "Workers");

    app.test_click("$BTHELP");
    assert!(modtool_gui::windows::help::window().is_some());
    modtool_gui::windows::help::close();

    // DEFSAVE and DEFLOAD, with a new item that was not saved yet
    let folder = tempfile::tempdir().expect("temp folder");
    app.test_set_quick_root(folder.path());
    app.test_clone("Quick Item");
    app.test_commit("$IDESC", "Not saved yet");
    let guid = app.test_form().text("$IGUID");
    let description = app.test_form().text("$IGUID_D");
    app.test_click("$DEFCANCEL");
    let quick = folder.path().join("Temp/items.quick");
    assert!(quick.is_file());
    app.test_commit("$INAME", "Changed");
    app.test_quick_load();
    check_texts(&app, &[("$INAME", "Quick Item"), ("$IGUID", &guid)]);
    assert!(!quick.exists(), "used once");
    let xml = export(&mut app, &folder.path().join("export.xml"));
    let text = format!("<InfoDescription>{description}</InfoDescription>");
    check_xml(&xml, &["<Name>quick_item</Name>", &text], &[]);

    let _ = take_pending_load_guid();
    app.test_set_picker_result("110936");
    app.test_key(0x78, false);
    check_texts(&app, &[("$IGUID", "110936"), ("$INAME", "Writing Machine")]);
    app.test_load_finder_result("1010262");
    assert_eq!(app.run_loop(), Some(EditorKind::Farm));
    assert_eq!(take_pending_load_guid().as_deref(), Some("1010262"));
}
