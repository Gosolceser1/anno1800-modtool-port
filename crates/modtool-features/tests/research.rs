//! Integration tests for the AutoIt Research / GODLIKE backend port.
//!
//! All tests are English-only. Synthetic fixtures cover the XML helpers and
//! controller logic; tests that need the bundled ModTool editor files under
//! `ModTool_5.5/ModTool/EditorFiles` copy them into a temporary app directory
//! and skip gracefully when the data is absent.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_features::buildmenu::{IconTable, NameTable};
use modtool_features::research::{
    GODLIKE_BALANCE_GUIDS, GODLIKE_COLORS, GODLIKE_GUIDS, GodlikeChecks, GodlikeForm,
    GodlikeListKind, GodlikeTarget, Quality, ResearchData, ResearchEditor, ResearchError,
    ResearchLayout, TimeValue, default_research_trigger_state, find_research_center_file,
    find_research_feature_file, get_research_source_file, normalize_time_input, refresh_godlikes,
    resolve_research_file, restore_research, save_one_research, save_research_data,
    update_one_research, update_research_state, xml_select_value, xml_select_values,
};
use modtool_tools::common::read_document;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn copy_dir_all(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).expect("create destination directory");
    for entry in fs::read_dir(source).expect("read source directory") {
        let entry = entry.expect("directory entry");
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if path.is_dir() {
            copy_dir_all(&path, &target);
        } else {
            fs::copy(&path, &target).expect("copy fixture file");
        }
    }
}

fn real_editor_files() -> Option<PathBuf> {
    let editor_files = repo_root().join("ModTool_5.5/ModTool/EditorFiles");
    if editor_files
        .join("Godlike/124839 [Lehmvorkommen verschieben].xml")
        .is_file()
        && editor_files
            .join("ResearchFeature/120244 [ResearchFeature].xml")
            .is_file()
    {
        Some(editor_files)
    } else {
        None
    }
}

/// Copy the bundled research editor inputs into a temporary app directory.
fn real_layout() -> Option<(tempfile::TempDir, ResearchLayout)> {
    let editor_files = real_editor_files()?;
    let temp = tempfile::tempdir().expect("tempdir");
    let app = temp.path().join("ModTool");
    for directory in [
        "Godlike",
        "GodlikeBonus",
        "ResearchFeature",
        "ProgressBalancing",
    ] {
        copy_dir_all(
            &editor_files.join(directory),
            &app.join("EditorFiles").join(directory),
        );
    }
    let layout = ResearchLayout::from_app_root(&app);
    Some((temp, layout))
}

fn names_for(pairs: &[(&str, &str)]) -> NameTable {
    let mut table = NameTable::new();
    for (guid, name) in pairs {
        table.insert((*guid).to_owned(), (*name).to_owned());
    }
    table
}

fn xml(raw: &str) -> String {
    raw.strip_prefix('\n')
        .expect("raw XML literal must start with a newline")
        .to_owned()
}

fn select(doc: &Document, xpath: &str) -> String {
    xml_select_value(doc, xpath)
        .expect("xpath evaluation")
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Time helpers
// ---------------------------------------------------------------------------

#[test]
fn unchanged_times_keep_their_milliseconds() {
    assert_eq!(normalize_time_input("5"), "5:00");
    assert_eq!(normalize_time_input("5:30"), "5:30");
    assert_eq!(normalize_time_input("abc"), "0:00");
    let mut time = TimeValue::from_millis(90_500);
    assert_eq!(time.text(), "1:30");
    time.apply_text("1:30");
    assert_eq!(time.millis(), 90_500);
    time.apply_text("2:00");
    assert_eq!(time.millis(), 120_000);
}

// ---------------------------------------------------------------------------
// REFRESHGODLIKES
// ---------------------------------------------------------------------------

#[test]
fn refresh_godlikes_builds_headers_items_groups_and_bonus_row() {
    let pairs: Vec<(&str, &str)> = GODLIKE_GUIDS
        .iter()
        .enumerate()
        .map(|(index, guid)| {
            (
                *guid,
                Box::leak(format!("Godlike {index}").into_boxed_str()) as &str,
            )
        })
        .collect();
    let names = names_for(&pairs);

    let rows = refresh_godlikes(&names, false);
    let headers: Vec<_> = rows
        .iter()
        .filter(|row| matches!(row.kind, GodlikeListKind::QualityHeader(_)))
        .collect();
    assert_eq!(headers.len(), 5);
    assert_eq!(
        headers
            .iter()
            .map(|row| row.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Common", "Uncommon", "Rare", "Epic", "Legendary"]
    );
    assert_eq!(
        headers
            .iter()
            .map(|row| row.guid.as_str())
            .collect::<Vec<_>>(),
        vec!["0", "1", "2", "3", "4"]
    );
    assert!(
        headers
            .iter()
            .all(|row| row.background == GODLIKE_COLORS[0])
    );

    let items: Vec<_> = rows.iter().filter(|row| row.is_item()).collect();
    // 2000006004 is hidden while the bonus mod is disabled.
    assert_eq!(items.len(), 11);
    assert!(!items.iter().any(|row| row.guid == "2000006004"));
    assert_eq!(items[0].name, "Godlike 0");
    assert_eq!(items[0].guid, "124839");
    assert_eq!(
        items.iter().map(|row| row.group).collect::<Vec<_>>(),
        vec![1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3]
    );
    assert_eq!(items[0].background, GODLIKE_COLORS[1]);
    assert_eq!(items[4].background, GODLIKE_COLORS[2]);
    assert_eq!(items[8].background, GODLIKE_COLORS[3]);

    let bonus_rows = refresh_godlikes(&names, true);
    let bonus_items: Vec<_> = bonus_rows.iter().filter(|row| row.is_item()).collect();
    assert_eq!(bonus_items.len(), 12);
    assert_eq!(bonus_items[11].guid, "2000006004");
    assert_eq!(bonus_items[11].name, "Godlike 11");
    assert_eq!(bonus_items[11].group, 3);

    // The legacy loop stops at the first empty TEXTFORID result.
    let mut truncated = NameTable::new();
    truncated.insert("124839", "First");
    truncated.insert("124840", "");
    let rows = refresh_godlikes(&truncated, false);
    let items: Vec<_> = rows.iter().filter(|row| row.is_item()).collect();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].guid, "124839");

    // Unknown GUIDs fall back to the GUID text and are still listed.
    let rows = refresh_godlikes(&NameTable::new(), false);
    assert_eq!(rows.iter().filter(|row| row.is_item()).count(), 11);
}

// ---------------------------------------------------------------------------
// UPDATEONERESEARCH / SAVEONERESEARCH
// ---------------------------------------------------------------------------

#[test]
fn save_and_update_one_research_use_typed_targets() {
    let mut data = ResearchData::default();
    data.quality_mut(Quality::Common).max_points_cost = "250000".to_owned();
    data.quality_mut(Quality::Common).min_time = TimeValue::from_millis(1_800_500);
    data.quality_mut(Quality::Common).max_workforce = "10000".to_owned();
    data.godlike_mut("124839").expect("item").cost.max_workforce = "10000".to_owned();

    // Normal save (UPDATE = 1) normalizes times without a colon and sets only
    // ticked fields.
    let form = GodlikeForm {
        min_workforce: "123".to_owned(),
        min_time: "7".to_owned(),
        max_workforce: "999".to_owned(),
        max_time: "8:15".to_owned(),
        max_points_cost: "500".to_owned(),
    };
    let checks = GodlikeChecks {
        min_workforce: true,
        min_time: true,
        max_workforce: false,
        max_time: true,
        max_points_cost: true,
    };
    let saved = save_one_research(
        &mut data,
        &GodlikeTarget::Quality(Quality::Common),
        &form,
        checks,
        true,
    )
    .expect("save quality");
    assert_eq!(saved.form.min_time, "7:00");
    assert_eq!(saved.form.max_time, "8:15");
    assert!(saved.normalized_times);
    let common = data.quality(Quality::Common);
    assert_eq!(common.min_workforce, "123");
    assert_eq!(common.min_time.millis(), 420_000);
    assert_eq!(common.max_workforce, "10000"); // unticked: untouched
    assert_eq!(common.max_time.millis(), 495_000);
    assert_eq!(common.max_points_cost, "500");
    assert!(!common.max_points_cost_cleared);

    // Auto mode (UPDATE = 0) leaves the raw text un-normalized.
    let auto_form = GodlikeForm {
        min_workforce: "1".to_owned(),
        min_time: "9".to_owned(),
        max_workforce: "2".to_owned(),
        max_time: "10".to_owned(),
        max_points_cost: "0".to_owned(),
    };
    let saved = save_one_research(
        &mut data,
        &GodlikeTarget::Item("124839".to_owned()),
        &auto_form,
        GodlikeChecks::ALL,
        false,
    )
    .expect("save item");
    assert!(!saved.normalized_times);
    assert_eq!(saved.form.min_time, "9");
    let item = data.godlike("124839").expect("item");
    assert_eq!(item.cost.min_time.millis(), 540_000);
    assert_eq!(item.cost.max_time.millis(), 600_000);
    assert_eq!(item.cost.max_workforce, "2");
    assert_eq!(item.cost.max_points_cost, "0");
    // "0" is an explicit clear entry (previous value was empty, new text is
    // non-empty and non-positive).
    assert!(item.cost.max_points_cost_cleared);

    // Clearing a previously positive limit marks it for removal.
    let mut clearing = data.godlike("124839").expect("item").cost.form();
    clearing.max_points_cost = String::new();
    let cleared = save_one_research(
        &mut data,
        &GodlikeTarget::Item("124839".to_owned()),
        &clearing,
        GodlikeChecks::ALL,
        true,
    )
    .expect("clear limit");
    assert!(cleared.form.max_points_cost.is_empty());
    assert!(
        data.godlike("124839")
            .expect("item")
            .cost
            .max_points_cost_cleared
    );

    // A quality selection: label/icon/backdrop/balancing GUID.
    let mut names = NameTable::new();
    names.insert("124839", "Move Clay Deposit");
    let mut icons = IconTable::new();
    icons.insert("124839", "data/ui/icons/clay.png");
    let quality = update_one_research(&data, &GodlikeTarget::Quality(Quality::Uncommon), &names)
        .expect("quality selection");
    assert_eq!(quality.label, "Uncommon");
    assert_eq!(quality.backdrop, "back_uncommon.bmp");
    assert_eq!(quality.quality, Some(Quality::Uncommon));

    let item = update_one_research(&data, &GodlikeTarget::Item("124839".to_owned()), &names)
        .expect("item selection");
    assert_eq!(item.label, "Move Clay Deposit");
    assert_eq!(item.backdrop, "back_common.bmp");
    assert_eq!(item.quality, None);
    assert_eq!(item.form.max_workforce, "2");
    assert_eq!(item.balancing_guid, GODLIKE_BALANCE_GUIDS[0]);

    // Unknown targets are structured errors, not a stale previous form.
    assert!(matches!(
        update_one_research(&data, &GodlikeTarget::Item("999999".to_owned()), &names,),
        Err(ResearchError::UnknownTarget(_))
    ));
    assert!(matches!(
        save_one_research(
            &mut data,
            &GodlikeTarget::Item("999999".to_owned()),
            &form,
            GodlikeChecks::ALL,
            true,
        ),
        Err(ResearchError::UnknownTarget(_))
    ));

    // List row GUIDs "0".."4" are quality targets; anything else is an item.
    assert_eq!(
        GodlikeTarget::from_list_guid("0"),
        GodlikeTarget::Quality(Quality::Common)
    );
    assert_eq!(
        GodlikeTarget::from_list_guid("4"),
        GodlikeTarget::Quality(Quality::Legendary)
    );
    assert_eq!(
        GodlikeTarget::from_list_guid("124839"),
        GodlikeTarget::Item("124839".to_owned())
    );
    // A non-numeric GUID is not silently treated as Common (legacy `$GUID <= 4`
    // compared numerically).
    assert_eq!(
        GodlikeTarget::from_list_guid("abc"),
        GodlikeTarget::Item("abc".to_owned())
    );
}

// ---------------------------------------------------------------------------
// XML helpers
// ---------------------------------------------------------------------------

const HELPER_DOC: &str = r#"<ModOps>
  <ModOp GUID="1" Type="Replace">
    <Asset>
      <Values>
        <Standard>
          <GUID>100</GUID>
          <Name>First</Name>
        </Standard>
        <Text>
          <LocaText>
            <English>
              <Text>Hello</Text>
              <Status>Exported</Status>
            </English>
          </LocaText>
        </Text>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="2" Type="Replace">
    <Asset>
      <Values>
        <Standard>
          <GUID>200</GUID>
          <Name>Second</Name>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#;

#[test]
fn xml_select_values_follows_the_legacy_array_semantics() {
    let doc = Document::parse(HELPER_DOC).expect("parse");
    // Leaf values across multiple nodes, in document order.
    assert_eq!(
        xml_select_values(&doc, "//Standard/GUID").expect("select"),
        Some(vec!["100".to_owned(), "200".to_owned()])
    );
    // A node without children yields one empty value.
    let empty = Document::parse("<Root><A/><B>x</B></Root>").expect("parse");
    assert_eq!(
        xml_select_values(&empty, "//A").expect("select"),
        Some(vec![String::new()])
    );
    // Direct text/CDATA children are each added; child elements are skipped
    // (the MSXML node walk only descends one level).
    let non_leaf = Document::parse("<R><A>t1<B>x</B>t2</A></R>").expect("parse");
    assert_eq!(
        xml_select_values(&non_leaf, "//A").expect("select"),
        Some(vec!["t1".to_owned(), "t2".to_owned()])
    );
    // Unsupported XPath constructs are structured errors, not silent matches.
    assert!(xml_select_values(&doc, "//ModOp[position() mod 2 = 1]").is_err());
    assert_eq!(
        xml_select_values(&doc, "//DoesNotExist").expect("select"),
        None
    );
    assert_eq!(
        xml_select_value(&doc, "//Standard/Name").expect("select"),
        Some("First".to_owned())
    );
    // Predicates used by the research and world-map callers.
    assert_eq!(
        xml_select_value(
            &doc,
            "//ModOp[Asset/Values/Standard/GUID=\"200\"]/Asset/Values/Standard/Name"
        )
        .expect("select"),
        Some("Second".to_owned())
    );
    assert_eq!(
        xml_select_value(&doc, "//ModOp[@GUID=\"1\"]/Asset/Values/Standard/GUID").expect("select"),
        Some("100".to_owned())
    );
}

// ---------------------------------------------------------------------------
// Package import / export name
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Synthetic save/update/restore
// ---------------------------------------------------------------------------

fn synthetic_feature() -> String {
    xml(r#"
<?xml version="1.0"?>
<ModOps>
  <ModOp GUID="120244" Type="replace" Path="/">
    <Asset>
      <Template>ResearchFeature</Template>
      <Values>
        <Standard>
          <GUID>120244</GUID>
          <Name>ResearchFeature</Name>
        </Standard>
        <ResearchFeature>
          <ResearchPopulation>118745</ResearchPopulation>
          <ItemCraftingWorkforce>1010117</ItemCraftingWorkforce>
          <ItemCraftingConfig>
            <Common>
              <MinimumWorkforceAmount>1</MinimumWorkforceAmount>
              <MinimumWorkforceTime>1800000</MinimumWorkforceTime>
              <MaximumWorkforceAmount>10000</MaximumWorkforceAmount>
              <MaximumWorkforceTime>600000</MaximumWorkforceTime>
              <ResearchCostConfig>128475</ResearchCostConfig>
            </Common>
            <Uncommon>
              <MinimumWorkforceAmount>100</MinimumWorkforceAmount>
              <MinimumWorkforceTime>1800000</MinimumWorkforceTime>
              <MaximumWorkforceAmount>10000</MaximumWorkforceAmount>
              <MaximumWorkforceTime>600000</MaximumWorkforceTime>
              <ResearchCostConfig>128952</ResearchCostConfig>
            </Uncommon>
            <Rare>
              <MinimumWorkforceAmount>200</MinimumWorkforceAmount>
              <MinimumWorkforceTime>1800000</MinimumWorkforceTime>
              <MaximumWorkforceAmount>10000</MaximumWorkforceAmount>
              <MaximumWorkforceTime>600000</MaximumWorkforceTime>
              <ResearchCostConfig>128953</ResearchCostConfig>
            </Rare>
            <Epic>
              <MinimumWorkforceAmount>300</MinimumWorkforceAmount>
              <MinimumWorkforceTime>1800000</MinimumWorkforceTime>
              <MaximumWorkforceAmount>10000</MaximumWorkforceAmount>
              <MaximumWorkforceTime>600000</MaximumWorkforceTime>
              <ResearchCostConfig>128954</ResearchCostConfig>
            </Epic>
            <Legendary>
              <MinimumWorkforceAmount>400</MinimumWorkforceAmount>
              <MinimumWorkforceTime>1800000</MinimumWorkforceTime>
              <MaximumWorkforceAmount>10000</MaximumWorkforceAmount>
              <MaximumWorkforceTime>600000</MaximumWorkforceTime>
              <ResearchCostConfig>128955</ResearchCostConfig>
            </Legendary>
          </ItemCraftingConfig>
        </ResearchFeature>
      </Values>
    </Asset>
  </ModOp>
</ModOps>
"#)
}

fn synthetic_center(product: &str) -> String {
    format!(
        "<ModOps><ModOp GUID=\"118940\" Type=\"Replace\" Path=\"/\"><Asset><Template>ResearchCenter</Template><Values><Standard><GUID>118940</GUID></Standard><Maintenance><IncomeCategory>CultureBuildings</IncomeCategory><Maintenances><Item><Product>{product}</Product></Item></Maintenances><MaintenanceAmountFactor>1</MaintenanceAmountFactor></Maintenance><Cost><Costs><Item><Ingredient>1010017</Ingredient><Amount>120000</Amount></Item></Costs></Cost></Values></Asset></ModOp></ModOps>"
    )
}

fn synthetic_godlike(
    guid: &str,
    min: &str,
    min_time: &str,
    max: &str,
    max_time: &str,
    balance: &str,
) -> String {
    format!(
        "<ModOps><ModOp GUID=\"{guid}\" Type=\"Replace\" Path=\"/\"><Asset><Template>Godlike</Template><Values><Standard><GUID>{guid}</GUID><Name>G{guid}</Name></Standard><Godlike><CraftingConfig><MinimumWorkforceAmount>{min}</MinimumWorkforceAmount><MinimumWorkforceTime>{min_time}</MinimumWorkforceTime><MaximumWorkforceAmount>{max}</MaximumWorkforceAmount><MaximumWorkforceTime>{max_time}</MaximumWorkforceTime></CraftingConfig><CraftingCostBalancing>{balance}</CraftingCostBalancing></Godlike></Values></Asset></ModOp></ModOps>"
    )
}

fn synthetic_balance(guid: &str, limit: Option<&str>) -> String {
    let limit = limit
        .map(|value| format!("<AbsoluteLimit>{value}</AbsoluteLimit>"))
        .unwrap_or_default();
    format!(
        "<ModOps><ModOp GUID=\"{guid}\" Type=\"Replace\" Path=\"/\"><Asset><Template>ProgressBalancing</Template><Values><Standard><GUID>{guid}</GUID></Standard><ProgressBalancing><Progress><Item><Value>1</Value></Item></Progress>{limit}</ProgressBalancing></Values></Asset></ModOp></ModOps>"
    )
}

fn write_synthetic_layout(root: &Path) -> ResearchLayout {
    let app = root.join("ModTool");
    let layout = ResearchLayout::from_app_root(&app);
    fs::create_dir_all(layout.work_dir()).expect("work dir");
    fs::write(
        layout.work_dir().join("120244 [ResearchFeature].xml"),
        synthetic_feature(),
    )
    .expect("feature");
    fs::write(
        layout.work_dir().join("118940 [ResearchCenter].xml"),
        synthetic_center("1010117"),
    )
    .expect("center");
    for (index, guid) in GODLIKE_GUIDS.iter().enumerate() {
        let balance = if index == 0 {
            "1700009001"
        } else {
            "1700009099"
        };
        fs::write(
            layout.work_dir().join(format!("{guid} [Godlike].xml")),
            synthetic_godlike(guid, "100", "60000", "1000", "30000", balance),
        )
        .expect("godlike");
    }
    fs::write(
        layout.work_dir().join("1700009001 [Godlike].xml"),
        synthetic_balance("1700009001", Some("250000")),
    )
    .expect("balance 1");
    fs::write(
        layout.work_dir().join("1700009002 [Godlike].xml"),
        synthetic_balance("1700009002", Some("12345")),
    )
    .expect("balance 2");
    fs::write(
        layout.work_dir().join("128475 [Costs].xml"),
        synthetic_balance("128475", None),
    )
    .expect("balance 2");
    // Mirror the working XMLs into EditorFiles so restore/update tests can
    // exercise the real copy path without bundled data.
    let editor = app.join("EditorFiles");
    fs::create_dir_all(editor.join("Godlike")).expect("godlike source");
    fs::create_dir_all(editor.join("ProgressBalancing")).expect("balance source");
    fs::create_dir_all(editor.join("ResearchFeature/data/config/gui")).expect("feature source");
    fs::copy(
        layout.work_dir().join("118940 [ResearchCenter].xml"),
        editor.join("Godlike/118940 [ResearchCenter].xml"),
    )
    .expect("copy center source");
    // Restore copies the whole Godlike directory; put every Godlike item there
    // so a restored 124839 is the synthetic one as well.
    for guid in GODLIKE_GUIDS {
        let source = layout.work_dir().join(format!("{guid} [Godlike].xml"));
        if source.is_file() {
            fs::copy(
                &source,
                editor.join("Godlike").join(format!("{guid} [Godlike].xml")),
            )
            .expect("copy godlike item source");
        }
    }
    for name in [
        "1700009001 [Godlike].xml",
        "1700009002 [Godlike].xml",
        "128475 [Costs].xml",
    ] {
        fs::copy(
            layout.work_dir().join(name),
            editor.join("ProgressBalancing").join(name),
        )
        .expect("copy balance source");
    }
    fs::copy(
        layout.work_dir().join("120244 [ResearchFeature].xml"),
        editor.join("ResearchFeature/120244 [ResearchFeature].xml"),
    )
    .expect("copy feature source");
    fs::write(
        editor.join("ResearchFeature/data/config/gui/texts_german.xml"),
        "<ModOps/>",
    )
    .expect("copy data source");
    layout
}

#[test]
fn synthetic_update_save_and_limit_clearing() {
    let temp = tempfile::tempdir().expect("tempdir");
    let layout = write_synthetic_layout(temp.path());
    let mut data = ResearchData::default();
    let report = update_research_state(&layout, false, &mut data).expect("update");
    assert_eq!(report.loaded_godlikes.len(), 12);
    assert!(report.missing_godlikes.is_empty());
    assert_eq!(
        report.feature_file.file_name().unwrap(),
        "120244 [ResearchFeature].xml"
    );
    assert_eq!(data.research_population, "118745");
    assert_eq!(data.item_crafting_workforce, "1010117");
    let common = data.quality(Quality::Common);
    assert_eq!(common.min_workforce, "1");
    assert_eq!(common.min_time.millis(), 1_800_000);
    assert_eq!(common.min_time.text(), "30:00");
    assert_eq!(common.max_workforce, "10000");
    assert_eq!(common.max_time.millis(), 600_000);
    assert_eq!(common.balancing_guid, "128475");
    assert_eq!(common.max_points_cost, "");
    // The localized 118940 filename was still resolved by GUID prefix.
    assert!(report.center_file.is_some());
    assert_eq!(
        data.godlike("124839").expect("item").cost.balancing_guid,
        "1700009001"
    );
    assert_eq!(
        data.godlike("124839").expect("item").cost.max_points_cost,
        "250000"
    );
    assert_eq!(
        data.godlike("124840").expect("item").cost.balancing_guid,
        "1700009099"
    );

    // Adjust values, clear a previously set limit explicitly, and save.
    data.quality_mut(Quality::Common).min_workforce = "7".to_owned();
    data.quality_mut(Quality::Common).min_time = TimeValue::from_millis(1_234_567);
    data.godlike_mut("124839").expect("item").cost.max_workforce = "4242".to_owned();
    let saved = save_research_data(&layout, &mut data).expect("save");
    assert_eq!(saved.fields_written, 20);
    assert_eq!(saved.updated_godlike_files.len(), 12);
    // Only the clay row (1700009001) had a positive limit to write.
    assert_eq!(saved.updated_balance_files.len(), 1);

    let feature =
        read_document(&layout.work_dir().join("120244 [ResearchFeature].xml")).expect("feature");
    assert_eq!(
        select(
            &feature,
            "//ItemCraftingConfig/Common/MinimumWorkforceAmount"
        ),
        "7"
    );
    assert_eq!(
        select(&feature, "//ItemCraftingConfig/Common/MinimumWorkforceTime"),
        "1234567",
        "exact milliseconds survive a save when unchanged"
    );
    assert_eq!(
        select(&feature, "//ItemCraftingConfig/Common/ResearchCostConfig"),
        "128475"
    );
    let balance_one =
        read_document(&layout.work_dir().join("1700009001 [Godlike].xml")).expect("balance");
    assert_eq!(
        select(&balance_one, "//ProgressBalancing/AbsoluteLimit"),
        "250000"
    );
    let godlike = read_document(&layout.work_dir().join("124839 [Godlike].xml")).expect("godlike");
    assert_eq!(
        select(&godlike, "//Godlike/CraftingCostBalancing"),
        "1700009001"
    );
    assert_eq!(
        select(&godlike, "//CraftingConfig/MinimumWorkforceTime"),
        "60000"
    );
    assert_eq!(
        select(&godlike, "//CraftingConfig/MaximumWorkforceAmount"),
        "4242"
    );
    let center =
        read_document(&layout.work_dir().join("118940 [ResearchCenter].xml")).expect("center");
    assert_eq!(
        select(&center, "//Maintenance/Maintenances/Item/Product"),
        "1010117"
    );

    // Explicitly clearing the limit (SAVEONERESEARCH sets the cleared flag)
    // removes the AbsoluteLimit node.
    let mut form = data.godlike("124839").expect("item").cost.form();
    form.max_points_cost = "0".to_owned();
    let form_before = data.godlike("124839").expect("item").cost.form();
    let mut checks = GodlikeChecks::ALL;
    checks.min_workforce = false;
    checks.min_time = false;
    checks.max_workforce = false;
    checks.max_time = false;
    let saved_one = save_one_research(
        &mut data,
        &GodlikeTarget::Item("124839".to_owned()),
        &form,
        checks,
        true,
    )
    .expect("save one");
    assert_eq!(saved_one.form.max_points_cost, "0");
    assert_eq!(form_before.max_points_cost, "250000");
    assert!(
        data.godlike("124839")
            .expect("item")
            .cost
            .max_points_cost_cleared
    );
    let report = save_research_data(&layout, &mut data).expect("save clear");
    assert!(report.updated_balance_files.iter().any(|path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("1700009001"))
    }));
    let balance_one =
        read_document(&layout.work_dir().join("1700009001 [Godlike].xml")).expect("balance");
    assert_eq!(
        select(&balance_one, "//ProgressBalancing/AbsoluteLimit"),
        ""
    );
    assert!(
        xml_select_value(&balance_one, "//ProgressBalancing/AbsoluteLimit")
            .expect("select")
            .is_none()
    );

    // An untouched empty limit must not delete the forced balance file's own
    // AbsoluteLimit. 124840 is forced to 1700009002, whose own limit is 12345;
    // the empty in-memory limit was never explicitly cleared.
    let report = save_research_data(&layout, &mut data).expect("save untouched");
    assert!(
        !report.updated_balance_files.iter().any(|path| path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("1700009002"))),
        "an untouched empty limit must leave the balancing file alone"
    );
    let balance_two =
        read_document(&layout.work_dir().join("1700009002 [Godlike].xml")).expect("balance 2");
    assert_eq!(
        select(&balance_two, "//ProgressBalancing/AbsoluteLimit"),
        "12345"
    );
}

#[test]
fn godlike_1700009005_carries_permit_values() {
    let Some((_temp, layout)) = real_layout() else {
        return;
    };
    open_editor(&layout);
    let copy = read_document(&layout.work_dir().join("1700009005 [Godlike].xml"))
        .expect("working copy 1700009005");
    assert_eq!(
        select(&copy, "//ProgressBalancing/Progress/Item[1]/Value"),
        "250"
    );
    assert_eq!(
        select(&copy, "//ProgressBalancing/Progress/Item[2]/Value"),
        "1000"
    );
    assert_eq!(
        select(&copy, "//ProgressBalancing/Progress/Item[3]/Value"),
        "2000"
    );
    assert_eq!(select(&copy, "//ProgressBalancing/AbsoluteLimit"), "");
}

#[test]
fn godlike_limit_changes_only_its_own_copy() {
    let Some((_temp, layout)) = real_layout() else {
        return;
    };
    let mut editor = open_editor(&layout);
    let copies = |layout: &ResearchLayout| -> Vec<(String, String, String, String, String)> {
        let mut paths: Vec<PathBuf> = fs::read_dir(layout.work_dir())
            .expect("work dir")
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("17000090"))
            })
            .collect();
        paths.sort();
        paths
            .into_iter()
            .map(|path| {
                let doc = read_document(&path).expect("copy");
                (
                    path.file_name().unwrap().to_string_lossy().into_owned(),
                    select(&doc, "//ProgressBalancing/Progress/Item[1]/Value"),
                    select(&doc, "//ProgressBalancing/Progress/Item[2]/Value"),
                    select(&doc, "//ProgressBalancing/Progress/Item[3]/Value"),
                    select(&doc, "//ProgressBalancing/AbsoluteLimit"),
                )
            })
            .collect()
    };
    let before = copies(&layout);
    let balance_126888 = fs::read(
        layout
            .work_dir()
            .join("126888 [GodlikeResearchCostsBalancing].xml"),
    )
    .expect("126888");
    let balance_129525 = fs::read(
        layout
            .work_dir()
            .join("129525 [PermitCraftingCostsBalancing].xml"),
    )
    .expect("129525");
    editor
        .data
        .godlike_mut("125340")
        .expect("campus")
        .cost
        .max_points_cost = "777".to_owned();
    save_research_data(&layout, &mut editor.data).expect("save");
    let after = copies(&layout);
    let own = after
        .iter()
        .find(|entry| entry.0.starts_with("1700009005"))
        .expect("1700009005");
    assert_eq!(
        own.4, "777",
        "the limit is written into the object's own copy"
    );
    assert_eq!(own.1, "250");
    assert_eq!(own.2, "1000");
    assert_eq!(own.3, "2000");
    for (old, new) in before
        .iter()
        .zip(&after)
        .filter(|(old, _)| !old.0.starts_with("1700009005"))
    {
        assert_eq!(old, new, "other copies keep their values and limits");
    }
    assert_eq!(
        fs::read(
            layout
                .work_dir()
                .join("126888 [GodlikeResearchCostsBalancing].xml")
        )
        .expect("126888"),
        balance_126888,
        "126888 of the game stays untouched"
    );
    assert_eq!(
        fs::read(
            layout
                .work_dir()
                .join("129525 [PermitCraftingCostsBalancing].xml")
        )
        .expect("129525"),
        balance_129525,
        "129525 of the game stays untouched"
    );
}

#[test]
fn opened_mod_keeps_its_own_1700009005_values() {
    let Some((_temp, layout)) = real_layout() else {
        return;
    };
    restore_research(&layout, false, true).expect("restore");
    let path = layout.work_dir().join("1700009005 [Godlike].xml");
    let custom = r#"<ModOps><ModOp GUID="126888" Type="AddNextSibling"><Asset><Template>ProgressBalancing</Template><Values><Standard><GUID>1700009005</GUID><Name>GodlikeResearchCostsBalancing</Name></Standard><ProgressBalancing><Progress><Item><Value>111</Value></Item><Item><Threshold>1</Threshold><Value>222</Value></Item><Item><Threshold>2</Threshold><Value>333</Value></Item></Progress></ProgressBalancing></Values></Asset></ModOp></ModOps>"#;
    fs::write(&path, custom).expect("own mod values");
    restore_research(&layout, false, false).expect("open existing");
    assert_eq!(fs::read_to_string(&path).expect("copy"), custom);
    let copy = read_document(&path).expect("copy");
    assert_eq!(
        select(&copy, "//ProgressBalancing/Progress/Item[1]/Value"),
        "111"
    );
    assert_eq!(
        select(&copy, "//ProgressBalancing/Progress/Item[2]/Value"),
        "222"
    );
    assert_eq!(
        select(&copy, "//ProgressBalancing/Progress/Item[3]/Value"),
        "333"
    );
}

#[test]
fn synthetic_update_clears_missing_rows_and_reports_missing_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let layout = write_synthetic_layout(temp.path());
    let mut data = ResearchData::default();
    data.godlike_mut("124839").expect("item").cost.min_workforce = "999".to_owned();
    fs::remove_file(layout.work_dir().join("124839 [Godlike].xml")).expect("remove file");
    let report = update_research_state(&layout, false, &mut data).expect("update");
    assert!(!report.restored);
    assert_eq!(report.missing_godlikes, vec!["124839".to_owned()]);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("124839"))
    );
    let cleared = data.godlike("124839").expect("row");
    assert_eq!(
        cleared.cost.min_workforce, "",
        "a missing Godlike file must clear the stale row instead of keeping 999"
    );
    assert_eq!(cleared.cost.balancing_guid, GODLIKE_BALANCE_GUIDS[0]);
    assert_eq!(cleared.cost.max_points_cost, "");

    // Removing the feature file triggers RESTORERESEARCH (force), which copies
    // the EditorFiles sources back, including the missing 124839 item.
    fs::remove_file(layout.work_dir().join("120244 [ResearchFeature].xml"))
        .expect("remove feature");
    let report = update_research_state(&layout, false, &mut data).expect("update restore");
    assert!(report.restored);
    assert_eq!(
        report.feature_file.file_name().unwrap(),
        "120244 [ResearchFeature].xml"
    );
    assert_eq!(
        data.godlike("124839").expect("item").cost.min_workforce,
        "100"
    );
}

#[test]
fn restore_takes_the_institute_of_the_installed_game() {
    let temp = tempfile::tempdir().unwrap();
    let layout = write_synthetic_layout(temp.path());
    for (folder, name, text) in [
        ("Godlike", "118940 [Forschungsinstitut].xml", "<Shipped/>"),
        ("_tAll", "118940 [Research Institute].xml", "<Installed/>"),
    ] {
        let folder = layout.editor_files().join(folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(name), text).unwrap();
    }
    restore_research(&layout, false, true).unwrap();
    let center = layout
        .work_dir()
        .join(modtool_features::research::RESEARCH_CENTER_FILE);
    assert_eq!(fs::read_to_string(&center).unwrap(), "<Installed/>");
    fs::write(&center, "<Mine/>").unwrap();
    restore_research(&layout, false, false).unwrap();
    assert_eq!(fs::read_to_string(&center).unwrap(), "<Mine/>");
}

#[test]
fn restore_research_force_false_keeps_existing_files_and_merges_data() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app = temp.path().join("ModTool");
    let layout = ResearchLayout::from_app_root(&app);
    let editor = app.join("EditorFiles");
    fs::create_dir_all(editor.join("Godlike")).expect("godlike dir");
    fs::create_dir_all(editor.join("ProgressBalancing")).expect("balance dir");
    fs::create_dir_all(editor.join("ResearchFeature/data/config/gui")).expect("feature data");
    fs::write(
        editor.join("Godlike/118940 [Forschungsinstitut].xml"),
        "<ModOps/>",
    )
    .expect("center src");
    fs::write(
        editor.join("Godlike/124839 [Lehmvorkommen].xml"),
        "<ModOps/>",
    )
    .expect("item src");
    fs::write(
        editor.join("ProgressBalancing/1700009001 [Godlike].xml"),
        "<ModOps/>",
    )
    .expect("balance src");
    fs::write(
        editor.join("ResearchFeature/120244 [ResearchFeature].xml"),
        "<ModOps/>",
    )
    .expect("feature src");
    fs::write(
        editor.join("ResearchFeature/data/config/gui/texts_german.xml"),
        "<ModOps/>",
    )
    .expect("data src");
    assert_eq!(
        get_research_source_file(&layout, false),
        editor.join("Godlike")
    );
    assert_eq!(
        get_research_source_file(&layout, true),
        editor.join("GodlikeBonus")
    );
    assert_eq!(
        resolve_research_file(layout.work_dir(), "120244").expect("resolve"),
        None
    );

    let report = restore_research(&layout, false, true).expect("restore");
    assert!(
        report
            .copied_files
            .iter()
            .any(|path| path.ends_with("124839 [Lehmvorkommen].xml"))
    );
    assert!(
        report
            .copied_files
            .iter()
            .any(|path| path.ends_with("120244 [ResearchFeature].xml"))
    );
    let data_file = layout.work_dir().join("data/config/gui/texts_german.xml");
    assert!(data_file.is_file());

    // Modify an XML file and the data tree, then restore with force = false:
    // XML files are preserved (legacy FileCopy overwrite=0), data is merged.
    fs::write(
        layout.work_dir().join("124839 [Lehmvorkommen].xml"),
        "<Changed/>",
    )
    .expect("modify");
    fs::write(&data_file, "<ChangedData/>").expect("modify data");
    let report = restore_research(&layout, false, false).expect("restore no force");
    assert_eq!(
        fs::read_to_string(layout.work_dir().join("124839 [Lehmvorkommen].xml")).unwrap(),
        "<Changed/>"
    );
    assert!(
        report
            .skipped_existing
            .iter()
            .any(|path| path.ends_with("124839 [Lehmvorkommen].xml"))
    );
    assert_eq!(
        fs::read_to_string(&data_file).unwrap(),
        "<ModOps/>",
        "DirCopy(..., 1) always overwrites nested data files"
    );

    // Force removes the working directory first.
    fs::write(layout.work_dir().join("stale.xml"), "<Stale/>").expect("stale");
    restore_research(&layout, false, true).expect("force restore");
    assert!(!layout.work_dir().join("stale.xml").exists());
    assert_eq!(
        fs::read_to_string(layout.work_dir().join("124839 [Lehmvorkommen].xml")).unwrap(),
        "<ModOps/>"
    );
}

#[test]
fn update_one_research_default_trigger_state_matches_restore() {
    let state = default_research_trigger_state();
    assert_eq!(
        state.mode,
        modtool_features::triggers::TriggerMode::Population
    );
    assert_eq!(
        state.unlock_population.guid,
        Some(modtool_mods::Guid::new(114_330))
    );
    assert_eq!(state.unlock_population.amount, Some(300));
    assert_eq!(
        state.unhide_population.guid,
        Some(modtool_mods::Guid::new(114_330))
    );
    assert_eq!(state.unhide_population.amount, Some(200));
    let data = ResearchData::default();
    assert_eq!(data.trigger_state, state);
}

// ---------------------------------------------------------------------------
// Real bundled data
// ---------------------------------------------------------------------------

#[test]
fn real_bundled_research_files_load_and_round_trip() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping real research test: ModTool_5.5/ModTool/EditorFiles not present");
        return;
    };
    let mut editor = open_editor(&layout);
    let report = editor.reload().expect("update report");
    assert!(
        !report.restored,
        "ResearchEditor::open runs RESTORERESEARCH(0) first, so UPDATERESEARCH \
         finds the feature asset already in place"
    );
    assert_eq!(
        report.missing_godlikes,
        vec!["2000006004".to_owned()],
        "the bonus-only Godlike asset is absent from the non-bonus source set"
    );
    assert_eq!(
        report.loaded_godlikes.len(),
        11,
        "bonus Godlike 2000006004 is not in Godlike"
    );
    assert_eq!(editor.data.research_population, "118745");
    assert_eq!(editor.data.item_crafting_workforce, "1010117");

    let common = editor.data.quality(Quality::Common);
    assert_eq!(common.min_workforce, "1");
    assert_eq!(common.min_time.text(), "30:00");
    assert_eq!(common.min_time.millis(), 1_800_000);
    assert_eq!(common.max_workforce, "10000");
    assert_eq!(common.max_time.text(), "10:00");
    assert_eq!(common.balancing_guid, "128475");
    assert_eq!(common.max_points_cost, "");

    let clay = editor.data.godlike("124839").expect("124839");
    assert_eq!(clay.cost.min_workforce, "1000");
    assert_eq!(clay.cost.min_time.text(), "90:00");
    assert_eq!(clay.cost.min_time.millis(), 5_400_000);
    assert_eq!(clay.cost.max_workforce, "10000");
    assert_eq!(clay.cost.max_time.text(), "10:00");
    assert_eq!(clay.cost.balancing_guid, "126888");
    assert_eq!(clay.cost.max_points_cost, "250000");

    let campus = editor.data.godlike("125340").expect("125340");
    assert_eq!(campus.cost.balancing_guid, "129525");
    assert_eq!(campus.cost.max_points_cost, "");

    // 2000006004 is absent without the bonus mod and its row is cleared.
    assert!(editor.data.godlike("2000006004").is_some());
    assert_eq!(
        editor
            .data
            .godlike("2000006004")
            .expect("row")
            .cost
            .min_workforce,
        ""
    );

    // Bonus mod adds 2000006004 and the extra trigger file.
    let bonus = editor.toggle_bonus_mods(true).expect("bonus on");
    assert!(!bonus.copied_files.is_empty());
    assert!(
        editor
            .layout
            .work_dir()
            .join("2000006004 [Schokoladenproduktion in der alten Welt].xml")
            .is_file()
    );
    assert!(
        editor
            .reload()
            .expect("reload bonus")
            .missing_godlikes
            .is_empty()
    );
    let chocolate = editor.data.godlike("2000006004").expect("bonus item");
    assert_eq!(chocolate.cost.min_workforce, "1000");
    assert_eq!(chocolate.cost.balancing_guid, "1700009011");
    assert_eq!(chocolate.cost.max_points_cost, "250000");

    // Save the bonus state and check the round trip.
    let save = editor.save_research().expect("save");
    assert_eq!(save.fields_written, 20);
    assert_eq!(save.updated_godlike_files.len(), 12);
    let feature =
        read_document(&layout.work_dir().join("120244 [ResearchFeature].xml")).expect("feature");
    assert_eq!(
        select(&feature, "//ItemCraftingConfig/Common/MinimumWorkforceTime"),
        "1800000"
    );
    let clay_doc = read_document(
        &layout
            .work_dir()
            .join("124839 [Lehmvorkommen verschieben].xml"),
    )
    .expect("clay");
    assert_eq!(
        select(&clay_doc, "//Godlike/CraftingCostBalancing"),
        "1700009001",
        "SAVERESEARCH forces GODLIKEBALANCEGUIDS[$Q]"
    );
    let center =
        read_document(&layout.work_dir().join("118940 [Forschungsinstitut].xml")).expect("center");
    assert_eq!(
        select(&center, "//Maintenance/Maintenances/Item/Product"),
        "1010117"
    );
    // Re-load after save: the records point at their own 17000090xx copy;
    // 1700009005 carries the values of 129525 (including no own limit).
    let mut reloaded = ResearchData::default();
    let report = update_research_state(&layout, true, &mut reloaded).expect("reload");
    assert!(report.missing_godlikes.is_empty());
    assert_eq!(
        reloaded
            .godlike("124839")
            .expect("clay")
            .cost
            .balancing_guid,
        "1700009001"
    );
    assert_eq!(
        reloaded
            .godlike("124839")
            .expect("clay")
            .cost
            .max_points_cost,
        "250000"
    );
    let campus = reloaded.godlike("125340").expect("campus");
    assert_eq!(campus.cost.balancing_guid, "1700009005");
    assert_eq!(
        campus.cost.max_points_cost, "",
        "1700009005 carries the 129525 values without AbsoluteLimit"
    );

    // Replace the feature file with a non-German name: prefix resolution still
    // finds it and save/update target it (fix for hard-coded file names).
    let localized = layout
        .work_dir()
        .join("120244 [ResearchFeature Localized].xml");
    fs::rename(
        layout.work_dir().join("120244 [ResearchFeature].xml"),
        &localized,
    )
    .expect("rename");
    assert_eq!(
        find_research_feature_file(&layout).expect("find"),
        Some(localized.clone())
    );
    let mut state = ResearchData::default();
    update_research_state(&layout, true, &mut state).expect("update localized");
    state.quality_mut(Quality::Common).min_workforce = "5".to_owned();
    save_research_data(&layout, &mut state).expect("save localized");
    let doc = read_document(&localized).expect("localized feature");
    assert_eq!(
        select(&doc, "//ItemCraftingConfig/Common/MinimumWorkforceAmount"),
        "5"
    );
    assert!(
        !layout
            .work_dir()
            .join("120244 [ResearchFeature].xml")
            .exists(),
        "save must not recreate the hard-coded German name"
    );

    // Center asset localized too.
    let center_original = layout.work_dir().join("118940 [Forschungsinstitut].xml");
    let center_localized = layout.work_dir().join("118940 [ResearchCenter].xml");
    fs::rename(&center_original, &center_localized).expect("rename center");
    assert_eq!(
        find_research_center_file(&layout).expect("find center"),
        Some(center_localized.clone())
    );
    let mut state = ResearchData::default();
    update_research_state(&layout, true, &mut state).expect("update center localized");
    state.item_crafting_workforce = "999".to_owned();
    save_research_data(&layout, &mut state).expect("save center localized");
    let doc = read_document(&center_localized).expect("center");
    assert_eq!(
        select(&doc, "//Maintenance/Maintenances/Item/Product"),
        "999"
    );
}

fn open_editor(layout: &ResearchLayout) -> ResearchEditor {
    let mut editor = ResearchEditor::new(layout.clone(), NameTable::new(), false);
    editor.open().expect("open");
    editor
}

#[test]
fn values_populations_and_mods_survive_saving() {
    let Some((temp, layout)) = real_layout() else {
        eprintln!("skipping real research editor test: fixture absent");
        return;
    };
    let mut editor = open_editor(&layout);
    let object = GodlikeTarget::Item("124839".to_owned());
    assert_eq!(editor.select(&object).unwrap().form.min_time, "90:00");
    editor.form.min_workforce = "1500".to_owned();
    editor
        .save_selected(std::slice::from_ref(&object), false)
        .unwrap();
    assert!(editor.set_research_population("114330").unwrap());
    assert!(editor.set_crafting_population("1010117").unwrap());
    assert!(!editor.set_research_population("").unwrap());

    let package = temp.path().join("new_mods/res_mine");
    editor.export_mod(&package).unwrap();
    assert!(
        package
            .join("data/config/export/main/asset/assets.xml")
            .is_file()
    );
    editor.restore().unwrap();
    assert_ne!(editor.select(&object).unwrap().form.min_workforce, "1500");
    editor.import_mod(&package).unwrap();
    assert_eq!(editor.select(&object).unwrap().form.min_workforce, "1500");
    assert_eq!(editor.data.item_crafting_workforce, "1010117");

    // A broken mod leaves the work alone.
    fs::write(
        package.join("data/config/export/main/asset/assets.xml"),
        "<ModOps/>",
    )
    .unwrap();
    assert!(editor.import_mod(&package).is_err());
    editor.reload().unwrap();
    assert_eq!(editor.select(&object).unwrap().form.min_workforce, "1500");
}

#[test]
fn saving_again_uses_the_same_trigger_guids() {
    let Some((_temp, layout)) = real_layout() else {
        return;
    };
    let mut editor = open_editor(&layout);
    let file = layout.work_dir().join("ResearchInstituteTrigger.xml");
    editor.save_research().unwrap();
    let first = fs::read(&file).unwrap();
    editor.save_research().unwrap();
    assert_eq!(fs::read(&file).unwrap(), first);
}

#[test]
fn restore_brings_back_the_default_trigger() {
    let Some((_temp, layout)) = real_layout() else {
        return;
    };
    let mut editor = open_editor(&layout);
    editor.data.trigger_state.unlock_population.amount = Some(1234);
    editor.save_research().unwrap();
    editor.reload().unwrap();
    assert_eq!(
        editor.data.trigger_state.unlock_population.amount,
        Some(1234)
    );
    editor.restore().unwrap();
    assert_eq!(editor.data.trigger_state, default_research_trigger_state());
}
#[test]
fn real_restore_bonus_uses_godlike_bonus_sources() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping bonus restore test: fixture absent");
        return;
    };
    let report = restore_research(&layout, true, true).expect("bonus restore");
    assert!(
        report
            .copied_files
            .iter()
            .any(|path| path.ends_with("2000006004 [Schokoladenproduktion in der alten Welt].xml"))
    );
    assert!(
        layout
            .work_dir()
            .join("2000006004 [Schokoladenproduktion in der alten Welt].xml")
            .is_file()
    );
    let report = restore_research(&layout, false, true).expect("normal restore");
    assert!(
        !report
            .copied_files
            .iter()
            .any(|path| path.ends_with("2000006004 [Schokoladenproduktion in der alten Welt].xml"))
    );
    assert!(
        !layout
            .work_dir()
            .join("2000006004 [Schokoladenproduktion in der alten Welt].xml")
            .exists()
    );
}

#[test]
fn save_research_with_trigger_persistence_writes_trigger_file_and_cache() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping trigger persistence test: fixture absent");
        return;
    };
    // Trigger persistence is enabled by default on ResearchEditor::new/open.
    let mut editor = open_editor(&layout);
    let report = editor.save_research().expect("save with trigger");
    let trigger_path = report.trigger_file.clone().expect("trigger file generated");
    assert_eq!(
        trigger_path,
        layout.work_dir().join("ResearchInstituteTrigger.xml")
    );
    assert!(trigger_path.is_file());
    let trigger_text = fs::read_to_string(&trigger_path).expect("trigger text");
    assert!(
        trigger_text.contains("Type=\"addNextSibling\""),
        "{trigger_text}"
    );
    assert!(
        !trigger_text.contains("Type=\"addnextsibling\""),
        "{trigger_text}"
    );
    let trigger = read_document(&trigger_path).expect("trigger XML");
    assert_eq!(
        select(&trigger, "//TriggerCondition/Template"),
        "ConditionPlayerCounter"
    );
    assert_eq!(
        select(&trigger, "//ConditionPlayerCounter/PlayerCounter"),
        "PopulationByLevel"
    );
    assert_eq!(
        select(&trigger, "//ConditionPlayerCounter/Context"),
        "114330"
    );
    // The default population state generates the unhide (200) and unlock (300)
    // trigger pair; both use population 114330.
    let mut amounts = modtool_features::research::xml_select_values(
        &trigger,
        "//ConditionPlayerCounter/CounterAmount",
    )
    .expect("amounts")
    .expect("some");
    amounts.sort();
    assert_eq!(amounts, vec!["200".to_owned(), "300".to_owned()]);
    assert_eq!(
        modtool_features::research::xml_select_values(&trigger, "//ConditionPlayerCounter/Context")
            .expect("contexts")
            .expect("some"),
        vec!["114330".to_owned(), "114330".to_owned()]
    );
    let cache_path = layout.editor_files().join("_tTriggers/118940.xml");
    assert!(cache_path.is_file());
    let cache_lines = fs::read_to_string(&cache_path).expect("cache text");
    assert_eq!(
        cache_lines.lines().count(),
        12,
        "SAVETRIGGERS writes 12 lines"
    );
    assert!(
        report
            .warnings
            .iter()
            .all(|warning| !warning.contains("could not generate research trigger")),
        "unexpected trigger warnings: {:?}",
        report.warnings
    );
    // Re-opening picks the generated trigger file up via MODTRIGGERFROMFILE-
    // equivalent parsing (population mode and targets).
    let reopened = open_editor(&layout);
    assert_eq!(
        reopened.data.trigger_state.mode,
        modtool_features::triggers::TriggerMode::Population
    );
    assert_eq!(
        reopened.data.trigger_state.unlock_population.amount,
        Some(300)
    );
}

/// "Restore all" without the shipped files keeps the working files. The
/// original empties the folder first (69929).
#[test]
fn restore_without_shipped_files_keeps_the_work() {
    let temp = tempfile::tempdir().unwrap();
    let layout = write_synthetic_layout(temp.path());
    let _ = fs::remove_dir_all(layout.editor_files().join("Godlike"));
    let mine = layout.work_dir().join("120244 [ResearchFeature].xml");
    assert!(mine.is_file());
    assert!(restore_research(&layout, false, true).is_err());
    assert!(mine.is_file());
}

#[test]
fn bonus_toggle_lists_files_in_windows_folder_order() {
    let temp = tempfile::tempdir().unwrap();
    let layout = write_synthetic_layout(temp.path());
    let bonus_dir = layout.editor_files().join("GodlikeBonus");
    fs::create_dir_all(&bonus_dir).unwrap();
    let names =
        ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"].map(|name| format!("2000006 {name}.xml"));
    for name in &names {
        fs::write(bonus_dir.join(name), "<ModOps/>").unwrap();
    }
    let mut editor = ResearchEditor::new(layout, NameTable::new(), false);
    let report = editor.toggle_bonus_mods(true).expect("bonus on");
    let copied: Vec<String> = report
        .copied_files
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(copied, names);
    let report = editor.toggle_bonus_mods(false).expect("bonus off");
    let removed: Vec<String> = report
        .removed_files
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    let mut expected = names.to_vec();
    expected.push("2000006004 [Godlike].xml".to_owned());
    assert_eq!(removed, expected);
}
