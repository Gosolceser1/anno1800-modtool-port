//! Every Place that writes a ModOp uses the canonical Anno 1800 `Type`
//! spellings: `add`, `addNextSibling`, `addPrevSibling`, `remove`, `replace`,
//! `merge` (exact case).

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_core::modop_type::ALL;
use modtool_features::buildmenu::{
    BuildMenuLayout, BuildMenuList, BuildMenuRow, CustomAssetKind, IconTable, InsertMode,
    NewMenuPart, PoolListRow, append_new_menu_xml_part, append_new_prodchain_xml_part,
    new_prodchain_write_file, output_build_menu, output_pool_lists, output_removed_menu_rows,
};
use modtool_features::docklands::{TradeRouteSettings, build_traderoute_document};
use modtool_features::editors::{
    FERTILITY_FIELDS, FertilityCheck, FertilityChecks, NameMap, fert_save, fert_update,
};
use modtool_features::export::product_list_modops;
use modtool_features::item::{ItemModel, OriginRow, PassiveTradeGen, RewardPoolItem};
use modtool_features::public::PublicModel;
use modtool_features::settings::{FleetKind, GLOBAL_REGION_TOGGLES, GlobalSwitchState};
use modtool_features::ship::Shipyard;
use modtool_features::translation::{add_gui_text, language_file_xml};
use modtool_features::triggers::{
    TriggerFragment, TriggerNames, TriggerOutputOptions, TriggerRole, TriggerTarget,
    render_trigger_fragment, render_trigger_reset_modop,
};
use modtool_mods::Guid;

/// Every `Type="..."` / `Type='...'` value in `xml` must be exactly one of the
/// six canonical spellings.
#[track_caller]
fn assert_canonical_types(label: &str, xml: &str) {
    let mut found = 0usize;
    for quote in ['"', '\''] {
        let needle = format!("Type={quote}");
        let mut rest = xml;
        while let Some(start) = rest.find(&needle) {
            rest = &rest[start + needle.len()..];
            let Some(end) = rest.find(quote) else {
                break;
            };
            let value = &rest[..end];
            rest = &rest[end + quote.len_utf8()..];
            found += 1;
            assert!(
                ALL.contains(&value),
                "{label}: non-canonical Type={quote}{value}{quote} in: {xml}"
            );
        }
    }
    assert!(found > 0, "{label}: no ModOp Type found in: {xml}");
}

#[track_caller]
fn assert_file_canonical(label: &str, path: &Path) {
    let xml = fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("{label}: read {}: {error}", path.display()));
    assert_canonical_types(label, &xml);
}

fn temp_build_layout(temp: &tempfile::TempDir) -> BuildMenuLayout {
    BuildMenuLayout::new(temp.path().join("app"), temp.path().join("mods"))
}

fn buildmenu_row(menu: &str, position: &str, mode: InsertMode) -> BuildMenuRow {
    BuildMenuRow {
        menu_name: "Menu".to_owned(),
        position_label: "mode".to_owned(),
        object_name: "Object".to_owned(),
        menu_id: menu.to_owned(),
        position_id: position.to_owned(),
        mode,
        emergency_position: 1,
    }
}

#[test]
fn buildmenu_writers_emit_only_canonical_types() {
    let temp = tempfile::TempDir::new().unwrap();
    let layout = temp_build_layout(&temp);

    // OUTPUTBUILDMENU: before/after/replace rows and the deleted-row remove.
    let mut list = BuildMenuList::new();
    list.add_row(buildmenu_row("112790", "1400000002", InsertMode::Before));
    list.add_row(buildmenu_row("112791", "1400000002", InsertMode::After));
    list.add_row(buildmenu_row(
        "1400000001",
        "1400000002",
        InsertMode::Replace,
    ));
    let output = output_build_menu(&list, "1400000005", Some("1400000009"), &layout).unwrap();
    assert_canonical_types("output_build_menu", &output.xml);
    let removed = output_removed_menu_rows(&[("112790", "1400000001")]).unwrap();
    assert_canonical_types("output_removed_menu_rows", &removed);
    let pools = output_pool_lists(
        &[PoolListRow {
            name: "Pool".to_owned(),
            guid: "1400000010".to_owned(),
        }],
        "1400000005",
    )
    .unwrap();
    assert_canonical_types("output_pool_lists", &pools);

    // Builders for new menus/chains: own asset addNextSibling, base replace,
    // and all three insertion modes.
    let items: Vec<String> = ["10", "20"].into_iter().map(String::from).collect();
    let icon = layout
        .modgraphics_dir()
        .join("data/icons/icon.png")
        .to_string_lossy()
        .into_owned();
    for (id, insert_menu, position_id, mode) in [
        ("1400000001", Some("112790"), "500", InsertMode::After),
        ("1400000002", Some("112790"), "501", InsertMode::Before),
        ("1400000003", Some("112790"), "502", InsertMode::Replace),
    ] {
        let mut doc = Document::parse("<ModOps></ModOps>").unwrap();
        let part = NewMenuPart {
            id,
            name: "Spelling Menu",
            icon_raw: Some(&icon),
            insert_menu,
            position_id,
            fallback_position: 4,
            insert_mode: mode,
            items: &items,
        };
        append_new_menu_xml_part(&layout, &mut doc, &part).unwrap();
        assert_canonical_types("append_new_menu_xml_part", &doc.to_string());
    }
    let mut doc = Document::parse("<ModOps></ModOps>").unwrap();
    let base_part = NewMenuPart {
        id: "112790",
        name: "Base Menu",
        icon_raw: None,
        insert_menu: None,
        position_id: "0",
        fallback_position: 0,
        insert_mode: InsertMode::After,
        items: &[],
    };
    append_new_menu_xml_part(&layout, &mut doc, &base_part).unwrap();
    assert_canonical_types("append_new_menu_xml_part replace", &doc.to_string());

    // Language files written by the menu builder and REMOVEGUITEXT empty file.
    let english = layout
        .custom_text_dir(CustomAssetKind::Menu)
        .join("texts_english.xml");
    assert_file_canonical("buildmenu texts_english", &english);

    // NEWMENUWRITEFILE/NEWPRODCHAINWRITEFILE through the public writers.
    let icon_path = layout
        .modgraphics_dir()
        .join("data/modgraphics/icons/icon_chain.png");
    fs::create_dir_all(icon_path.parent().unwrap()).unwrap();
    fs::write(&icon_path, b"png").unwrap();
    let mut icons = IconTable::new();
    icons.insert("1400000010", icon_path.to_string_lossy().into_owned());
    let mut slots =
        modtool_features::buildmenu::TierSlots::new(modtool_features::buildmenu::ChainMode::Binary);
    slots.tier0 = "500".to_owned();
    slots.tier1[0] = "10".to_owned();
    slots.tier2[0] = "20".to_owned();
    slots.tier3[0] = "30".to_owned();
    let write = modtool_features::buildmenu::NewProdChainWrite {
        id: "1400000010",
        name: "Spelling Chain",
        insert_menu: Some("112790"),
        position_id: "777",
        fallback_position: 2,
        insert_mode: InsertMode::Before,
        slots: &slots,
        triggers_xml: None,
    };
    let _ = append_new_prodchain_xml_part(
        &layout,
        &mut Document::parse("<ModOps></ModOps>").unwrap(),
        &modtool_features::buildmenu::NewProdChainPart {
            id: "1400000010",
            name: "Spelling Chain",
            icon_raw: Some(&icon_path.to_string_lossy()),
            insert_menu: Some("112790"),
            position_id: "777",
            fallback_position: 2,
            insert_mode: InsertMode::Before,
            slots: &slots,
        },
    )
    .unwrap();
    let report = new_prodchain_write_file(&layout, &write, &icons).unwrap();
    assert_file_canonical("new_prodchain_write_file aggregate", &report.aggregate_file);
    assert_file_canonical("new_prodchain_write_file per asset", &report.per_asset_file);
}

fn no_names() -> NameMap {
    NameMap::new()
}

#[test]
fn trigger_writers_emit_only_canonical_types() {
    let options = TriggerOutputOptions::default();
    let names = TriggerNames::new();
    let asset = Guid::new(15_000_002);
    let trigger = Guid::new(1_400_000_100);
    let target = TriggerTarget::with_amount(Guid::new(500_447), 2);
    let fragments = [
        TriggerFragment::AlwaysTrue,
        TriggerFragment::Object {
            role: TriggerRole::Unhide,
            target,
        },
        TriggerFragment::Unlocked {
            role: TriggerRole::Unlock,
            target,
        },
        TriggerFragment::Population {
            role: TriggerRole::Unhide,
            target,
        },
    ];
    for (index, fragment) in fragments.iter().enumerate() {
        let xml = render_trigger_fragment(fragment, asset, trigger, &options, &names);
        assert_canonical_types(&format!("trigger fragment {index}"), &xml);
    }
    let reset = render_trigger_reset_modop(Guid::new(1_400_000_027), &[trigger]);
    assert_canonical_types("trigger reset", &reset);
}

#[test]
fn docklands_ship_public_item_settings_writers_emit_only_canonical_types() {
    // Docklands trade route: replace, add, add and the cargo add/remove/add.
    let route = TradeRouteSettings {
        auto_adjust_ship_cargo: true,
        ..TradeRouteSettings::default()
    };
    let document = build_traderoute_document(&route).unwrap();
    assert_canonical_types("docklands trade route", &document.to_string());

    // Ship placement (add/remove/addnextsibling/addprevsibling) and replacement.
    let shipyard = Shipyard {
        guid: "1010520".to_owned(),
        ships: vec!["100438".to_owned(), "100437".to_owned()],
    };
    for ship in ["100438", "100437"] {
        let (requests, _) = shipyard.placement(ship).unwrap();
        let xml = modtool_features::modops::modops_document(&requests);
        assert_canonical_types("ship placement", &xml);
    }
    let replacement = modtool_features::modops::modops_document(&[shipyard.replacement()]);
    assert_canonical_types("ship replacement", &replacement);

    // Public companion ModOps (EffectForward remove + add, workforce add).
    let mut public = PublicModel {
        guid: "1010516".to_owned(),
        template: "Guildhouse".to_owned(),
        full_distance: "15".to_owned(),
        ..PublicModel::default()
    };
    let xml = modtool_features::modops::modops_document(&public.companion_modops());
    assert_canonical_types("public companion", &xml);
    public.template = "WorkforceConnector".to_owned();
    public.regions.africa = true;
    let xml = modtool_features::modops::modops_document(&public.companion_modops());
    assert_canonical_types("public workforce companion", &xml);

    // Item write_lists: trade pool addNextSibling and reward list adds/removes.
    let item = ItemModel {
        guid: "1400000001".to_owned(),
        origins: vec![OriginRow {
            name: None,
            list_type: "192728".to_owned(),
            weight: None,
        }],
        passive_trade: PassiveTradeGen {
            probability: Some("10".to_owned()),
            gen_pool: None,
            pool_items: vec![RewardPoolItem::default()],
        },
        ..ItemModel::default()
    };
    let mut doc = Document::parse("<ModOps/>").unwrap();
    let template = |_guid: &str| "RewardItemPool".to_owned();
    item.write_lists(&mut doc, "8", &template).unwrap();
    assert_canonical_types("item write_lists", &doc.to_string());

    // Global start options: replace (funds/fleets/locked), add (regions),
    // remove (islands), add (southern islands).
    let mut state = GlobalSwitchState {
        enable_africa: true,
        enable_new_world: true,
        enable_trelawney: true,
        enable_arctic: true,
        remove_northern: true,
        remove_southern: true,
        ..GlobalSwitchState::default()
    };
    let xml = state.to_modops_xml();
    assert_canonical_types("global start options", &xml);
    for toggle in GLOBAL_REGION_TOGGLES {
        toggle.set(&mut state, true);
    }
    let _ = FleetKind::ALL;
}

#[test]
fn fertility_and_translation_writers_emit_only_canonical_types() {
    // Fertility FERTSAVE farm-fix document.
    let region_doc = Document::parse(
        "<ModOps><ModOp GUID=\"5000000\" Type=\"replace\" Path=\"//AllowedFertilities\">\
         <AllowedFertilities><Item><Fertility>1010569</Fertility></Item></AllowedFertilities>\
         </ModOp></ModOps>",
    )
    .unwrap();
    let mut docs = vec![region_doc];
    let mut checks = FertilityChecks::new();
    checks.set(0, 0, FertilityCheck::Checked);
    checks.set(0, 14, FertilityCheck::Checked);
    let names = no_names();
    let outcome = fert_save(&checks, &mut docs, &names).unwrap();
    assert_canonical_types("fertility farm fix", &outcome.farm_fix);
    assert_eq!(FERTILITY_FIELDS[0], "1010273");
    let _ = fert_update(&docs, None).unwrap();

    // Translation: generated language file and an existing file without ModOp.
    let text = language_file_xml([("1400000001", "Hello")]);
    assert_canonical_types("language_file_xml", &text);
    let temp = tempfile::TempDir::new().unwrap();
    let gui = temp.path().join("data/config/gui");
    fs::create_dir_all(&gui).unwrap();
    fs::write(gui.join("texts_english.xml"), "<ModOps></ModOps>").unwrap();
    let report = add_gui_text(temp.path(), "1400000001", "Hello").unwrap();
    assert!(!report.written_files.is_empty());
    for file in &report.written_files {
        assert_file_canonical("translation add_gui_text", file);
    }

    // Export product list ModOps: add, remove, addPrevSibling.
    let product = product_list_modops(
        "1400000001",
        &[("1400000002".to_owned(), "1010017".to_owned())],
    );
    assert_canonical_types("product_list_modops", &product);
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace root")
        .to_path_buf()
}

fn res_dir() -> Option<PathBuf> {
    let res = workspace_root().join("ModTool_5.5/ModTool/res");
    if res.is_dir() {
        return Some(res);
    }
    let dir = std::env::var_os("MODTOOL_DIR")?;
    let res = PathBuf::from(dir).join("res");
    res.is_dir().then_some(res)
}

#[test]
fn templates_in_res_have_only_canonical_types() {
    let Some(res) = res_dir() else {
        eprintln!("SKIP: no res folder (set MODTOOL_DIR or the bundled app tree)");
        return;
    };
    for relative in [
        "chain_add.xml",
        "chain_replace.xml",
        "ModToolLogo/data/config/export/main/asset/assets.xml",
        "zzzTrigger/data/config/export/main/asset/assets.xml",
    ] {
        assert_file_canonical(relative, &res.join(relative));
    }
}
