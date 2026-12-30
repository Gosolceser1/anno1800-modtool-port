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
    ResearchLayout, TimeValue, autoit_int, create_xml_file, default_research_trigger_state,
    find_research_center_file, find_research_feature_file, get_research_source_file,
    import_research_package, list_research_packages, lv_get_sel_index, lv_get_sel_text,
    millis_to_minutes_text, min_to_sec, normalize_time_input, refresh_godlikes,
    research_export_name, resolve_research_file, restore_research, save_one_research,
    save_research_data, sec_to_min, update_one_research, update_research_state, xml_comment_text,
    xml_create_child, xml_create_child_file, xml_create_comment, xml_create_comment_file,
    xml_delete_nodes, xml_delete_nodes_file, xml_get_value_file, xml_get_values_file,
    xml_replace_child, xml_replace_child_file, xml_select_value, xml_select_values,
};
use modtool_tools::common::{read_document, write_atomic};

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
fn time_helpers_match_the_legacy_contract_and_keep_milliseconds() {
    // MINTOSEC: colon or delimiter separated minutes/seconds; no colon means
    // minutes; non-positive/malformed becomes 0 instead of "" * 1000.
    assert_eq!(min_to_sec("5"), 300);
    assert_eq!(min_to_sec("5:30"), 330);
    assert_eq!(min_to_sec("0:45"), 45);
    assert_eq!(min_to_sec("30:00"), 1800);
    assert_eq!(min_to_sec("1:02:03"), 62); // the legacy split only reads two tokens
    assert_eq!(min_to_sec(""), 0);
    assert_eq!(min_to_sec("abc"), 0);
    assert_eq!(min_to_sec("-2:00"), 0);

    // SECTOMIN: format seconds, non-positive becomes empty.
    assert_eq!(sec_to_min(1800), "30:00");
    assert_eq!(sec_to_min(59), "0:59");
    assert_eq!(sec_to_min(0), "");
    assert_eq!(sec_to_min(-1), "");
    assert_eq!(millis_to_minutes_text(1_800_500), "30:00");

    // SAVEONERESEARCH's `$UPDATE = 1` normalization.
    assert_eq!(normalize_time_input("5"), "5:00");
    assert_eq!(normalize_time_input("5:30"), "5:30");
    assert_eq!(normalize_time_input("abc"), "0:00");
    assert_eq!(normalize_time_input("-2"), "-2:00");

    // TimeValue keeps exact milliseconds and only reparses changed text.
    let mut value = TimeValue::from_millis(1_800_500);
    assert_eq!(value.millis(), 1_800_500);
    assert_eq!(value.text(), "30:00");
    value.apply_text("30:00");
    assert_eq!(
        value.millis(),
        1_800_500,
        "unchanged display text must not truncate sub-second milliseconds"
    );
    value.apply_text("5");
    assert_eq!(value.millis(), 300_000);
    assert_eq!(value.text(), "5:00");

    assert_eq!(autoit_int("  -42abc"), -42);
    assert_eq!(autoit_int("abc"), 0);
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
    let quality = update_one_research(
        &data,
        &GodlikeTarget::Quality(Quality::Uncommon),
        &names,
        &icons,
    )
    .expect("quality selection");
    assert_eq!(quality.label, "Uncommon");
    assert_eq!(quality.icon, "icon_item.png");
    assert_eq!(quality.backdrop, "back_uncommon.bmp");
    assert_eq!(quality.quality, Some(Quality::Uncommon));

    let item = update_one_research(
        &data,
        &GodlikeTarget::Item("124839".to_owned()),
        &names,
        &icons,
    )
    .expect("item selection");
    assert_eq!(item.label, "Move Clay Deposit");
    assert_eq!(item.icon, "data/ui/icons/clay.png");
    assert_eq!(item.backdrop, "back_common.bmp");
    assert_eq!(item.quality, None);
    assert_eq!(item.form.max_workforce, "2");
    assert_eq!(item.balancing_guid, GODLIKE_BALANCE_GUIDS[0]);

    // Unknown targets are structured errors, not a stale previous form.
    assert!(matches!(
        update_one_research(
            &data,
            &GodlikeTarget::Item("999999".to_owned()),
            &names,
            &icons,
        ),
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

#[test]
fn xml_create_delete_comment_and_replace_helpers_edit_dom() {
    let mut doc = Document::parse(HELPER_DOC).expect("parse");
    assert_eq!(
        xml_create_child(&mut doc, "//Standard", "IconFilename", "data/icon.png").expect("child"),
        2
    );
    assert_eq!(
        xml_select_values(&doc, "//Standard/IconFilename").expect("select"),
        Some(vec!["data/icon.png".to_owned(), "data/icon.png".to_owned()])
    );
    assert!(matches!(
        xml_create_child(&mut doc, "//NoSuchParent", "X", "1"),
        Err(ResearchError::NoMatch { .. })
    ));

    // Comments are inserted as the first child and sanitized so `--`, a
    // trailing `-`, control characters and line breaks cannot produce
    // malformed XML.
    xml_create_comment(&mut doc, "//Values", "bad -- comment").expect("comment");
    let rendered = doc.to_string();
    assert!(rendered.contains("<!--bad - comment-->"));
    assert!(!rendered.contains("-- comment"));
    assert_eq!(xml_comment_text("a--b"), "a-b");
    assert_eq!(xml_comment_text("trail-"), "trail");
    assert_eq!(xml_comment_text("x\u{0}\ny"), "x y");

    // Delete nodes; no match is a successful no-op.
    assert_eq!(
        xml_delete_nodes(&mut doc, "//Standard/IconFilename").expect("delete"),
        2
    );
    assert_eq!(
        xml_delete_nodes(&mut doc, "//DoesNotExist").expect("delete"),
        0
    );
    assert_eq!(
        xml_select_value(
            &doc,
            "//ModOp[@GUID=\"2\"]/Asset/Values/Standard/IconFilename"
        )
        .expect("select"),
        None
    );

    // Replace child keeps attributes and moves children.
    let mut replace_doc = Document::parse(HELPER_DOC).expect("parse");
    let replaced = xml_replace_child(
        &mut replace_doc,
        "//ModOp[@GUID=\"1\"]/Asset/Values/Text",
        "Renamed",
    )
    .expect("replace");
    assert_eq!(replaced, 1);
    assert!(
        xml_select_value(&replace_doc, "//Renamed/LocaText/English/Text")
            .expect("select")
            .is_some()
    );
    assert!(matches!(
        xml_replace_child(&mut replace_doc, "//NoSuch", "X"),
        Err(ResearchError::NoMatch { .. })
    ));
}

#[test]
fn xml_file_helpers_round_trip_and_report_errors() {
    let temp = tempfile::tempdir().expect("tempdir");
    let path = temp.path().join("asset.xml");
    create_xml_file(&path, "ModOps", false).expect("create");
    let created = fs::read_to_string(&path).expect("read");
    assert!(created.starts_with("<?xml version=\"1.0\"?>"));
    assert!(created.contains("<ModOps />"));
    assert!(matches!(
        create_xml_file(&path, "ModOps", false),
        Err(ResearchError::AlreadyExists(_))
    ));

    // Populate through the file helpers.
    xml_create_child_file(&path, "//ModOps", "First", "one").expect("child");
    xml_create_child_file(&path, "//ModOps", "Second", "two").expect("child");
    assert_eq!(
        xml_get_values_file(&path, "//ModOps/*").expect("values"),
        Some(vec!["one".to_owned(), "two".to_owned()])
    );
    assert_eq!(
        xml_get_value_file(&path, "//ModOps/First").expect("value"),
        Some("one".to_owned())
    );
    assert_eq!(
        xml_get_value_file(&path, "//ModOps/Missing").expect("value"),
        None
    );
    xml_create_comment_file(&path, "//ModOps", "header -- x").expect("comment");
    let doc = read_document(&path).expect("reload");
    assert!(doc.to_string().contains("<!--header - x-->"));
    assert_eq!(
        xml_delete_nodes_file(&path, "//ModOps/First").expect("delete"),
        1
    );
    assert_eq!(
        xml_get_value_file(&path, "//ModOps/First").expect("value"),
        None
    );
    xml_replace_child_file(&path, "//ModOps/Second", "Third").expect("replace");
    assert_eq!(
        xml_get_value_file(&path, "//ModOps/Third").expect("value"),
        Some("two".to_owned())
    );

    // Missing file / parent errors are surfaced instead of -1.
    let missing = temp.path().join("missing.xml");
    assert!(matches!(
        xml_get_value_file(&missing, "//X"),
        Err(ResearchError::MissingFile(_))
    ));
    assert!(matches!(
        xml_create_child_file(&path, "//NoSuchParent", "X", "1"),
        Err(ResearchError::NoMatch { .. })
    ));

    // create_xml_file with overwrite keeps the legacy `.old` backup.
    create_xml_file(&path, "ModOps", true).expect("overwrite");
    assert!(temp.path().join("asset.xml.old").is_file());
}

#[test]
fn listview_helpers_return_first_selection_or_empty() {
    let row = vec!["Name".to_owned(), "GUID".to_owned()];
    assert_eq!(lv_get_sel_text(Some(&row), 0), "Name");
    assert_eq!(lv_get_sel_text(Some(&row), 1), "GUID");
    assert_eq!(lv_get_sel_text(Some(&row), 5), "");
    assert_eq!(lv_get_sel_text(None, 0), "");
    assert_eq!(lv_get_sel_index(Some(3)), Some(3));
    assert_eq!(lv_get_sel_index(None), None);
}

// ---------------------------------------------------------------------------
// Package import / export name
// ---------------------------------------------------------------------------

#[test]
fn research_package_import_validates_before_replacing_work_dir() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app = temp.path().join("ModTool");
    let layout = ResearchLayout::from_app_root(&app);
    fs::create_dir_all(layout.work_dir()).expect("work dir");
    let sentinel = layout.work_dir().join("keep-me.xml");
    fs::write(&sentinel, "<Keep/>").expect("sentinel");

    // Missing new_mods directory: no packages, no changes.
    assert_eq!(
        list_research_packages(&layout).expect("list"),
        Vec::<String>::new()
    );
    let err = import_research_package(&layout, "nope").expect_err("missing package");
    assert!(matches!(err, ResearchError::MissingFile(_)));
    assert!(
        sentinel.is_file(),
        "invalid import must not wipe the work dir"
    );

    // Build a package the way PACKMOD does.
    let package_dir = layout.new_mods_dir().join("_res_TestPackage");
    let asset_dir = package_dir.join("data/config/export/main/asset");
    fs::create_dir_all(&asset_dir).expect("package dirs");
    fs::create_dir_all(package_dir.join("data/modgraphics")).expect("package data");
    fs::write(package_dir.join("data/modgraphics/Icon.png"), b"png").expect("resource");
    let packaged = [
        "<?xml version=\"1.0\"?>",
        "<ModOps>",
        "<!-- START 120244 [ResearchFeature].xml -->",
        "<ModOp GUID=\"120244\" Type=\"replace\" Path=\"/\">",
        "<Asset><Template>ResearchFeature</Template></Asset>",
        "</ModOp>",
        "<!-- END 120244 [ResearchFeature].xml -->",
        "<!-- START 118940 [Forschungsinstitut].xml -->",
        "<ModOp GUID=\"118940\" Type=\"Replace\" Path=\"/\">",
        "<Asset><Template>ResearchCenter</Template></Asset>",
        "</ModOp>",
        "<!-- END 118940 [Forschungsinstitut].xml -->",
        "</ModOps>",
    ]
    .join("\r\n");
    fs::write(asset_dir.join("assets.xml"), packaged).expect("packaged assets");
    assert_eq!(
        list_research_packages(&layout).expect("list"),
        vec!["TestPackage".to_owned()]
    );

    let report = import_research_package(&layout, "TestPackage").expect("import");
    assert_eq!(report.extracted_files.len(), 2);
    assert!(
        layout
            .work_dir()
            .join("120244 [ResearchFeature].xml")
            .is_file()
    );
    assert!(
        layout
            .work_dir()
            .join("118940 [Forschungsinstitut].xml")
            .is_file()
    );
    assert!(!sentinel.exists(), "a valid import replaces the work dir");
    assert!(
        layout
            .work_dir()
            .join("data/modgraphics/Icon.png")
            .is_file()
    );
    assert!(
        !layout
            .work_dir()
            .join("data/config/export/main/asset/assets.xml")
            .exists()
    );
    let feature = read_document(&layout.work_dir().join("120244 [ResearchFeature].xml"))
        .expect("extracted XML parses");
    assert_eq!(
        select(&feature, "//ModOp/Asset/Template"),
        "ResearchFeature"
    );

    // Malformed marker names are rejected without touching the work dir.
    let bad_asset = [
        "<?xml version=\"1.0\"?>",
        "<ModOps>",
        "<!-- START ../escape.xml -->",
        "<ModOp/>",
        "<!-- END ../escape.xml -->",
        "</ModOps>",
    ]
    .join("\r\n");
    let bad_package = layout.new_mods_dir().join("_res_BadPackage");
    fs::create_dir_all(bad_package.join("data/config/export/main/asset")).expect("bad dirs");
    fs::write(
        bad_package.join("data/config/export/main/asset/assets.xml"),
        bad_asset,
    )
    .expect("bad assets");
    fs::write(layout.work_dir().join("sentinel.xml"), "<Keep/>").expect("sentinel 2");
    let err = import_research_package(&layout, "BadPackage").expect_err("bad marker");
    assert!(matches!(err, ResearchError::Invalid(_)));
    assert!(layout.work_dir().join("sentinel.xml").is_file());

    // Invalid package names are rejected outright.
    assert!(matches!(
        import_research_package(&layout, "../TestPackage"),
        Err(ResearchError::Invalid(_))
    ));
}

#[test]
fn research_export_name_cleans_and_prefixes_like_the_button_handler() {
    assert_eq!(
        research_export_name("My Research!"),
        Some("res_my_research_".to_owned())
    );
    assert_eq!(
        research_export_name("res_already"),
        Some("res_already".to_owned())
    );
    // CLEANSTRING maps spaces to underscores, so whitespace is not "empty" to
    // the legacy handler; only an empty input returns None.
    assert_eq!(research_export_name("  "), Some("res___".to_owned()));
    assert_eq!(research_export_name(""), None);
    assert_eq!(research_export_name("!!!"), Some("res____".to_owned()));
}

#[test]
fn research_package_import_decodes_legacy_ansi_assets() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app = temp.path().join("ModTool");
    let layout = ResearchLayout::from_app_root(&app);
    let package = layout.new_mods_dir().join("_res_Legacy");
    fs::create_dir_all(package.join("data/config/export/main/asset")).expect("package dirs");
    // `[Ölquelle]` encoded in Windows-1252 (0xD6), as AutoIt's FileWriteLine
    // would have produced.
    let mut bytes = b"<?xml version=\"1.0\"?>\r\n<ModOps>\r\n<!-- START 124839 [".to_vec();
    bytes.push(0xD6);
    bytes.extend_from_slice(
        b"lquelle].xml -->\r\n<ModOp GUID=\"124839\"><Asset><Template>Godlike</Template></Asset></ModOp>\r\n<!-- END 124839 [",
    );
    bytes.push(0xD6);
    bytes.extend_from_slice(b"lquelle].xml -->\r\n</ModOps>\r\n");
    fs::write(
        package.join("data/config/export/main/asset/assets.xml"),
        bytes,
    )
    .expect("legacy assets");
    let report = import_research_package(&layout, "Legacy").expect("legacy import");
    assert_eq!(report.extracted_files.len(), 1);
    assert!(report.extracted_files[0].contains("lquelle"));
    let extracted = layout.work_dir().join(&report.extracted_files[0]);
    assert!(extracted.is_file(), "{}", extracted.display());
    let doc = read_document(&extracted).expect("extracted XML");
    assert_eq!(select(&doc, "//ModOp/Asset/Template"), "Godlike");
}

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
    // AbsoluteLimit (the real 125340 and 2000006004 rows behave this way).
    // 124840 is forced to 1700009002, whose own limit is 12345; the empty
    // in-memory limit was never explicitly cleared.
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
    let names = NameTable::new();
    let mut editor = ResearchEditor::open(layout.clone(), names, false)
        .expect("open")
        .without_trigger_persistence();
    let report = editor.last_update.clone().expect("update report");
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
    // Re-load after save: items whose original balance asset had no limit now
    // point at the forced balance asset, whose built-in 250000 is preserved
    // because the model's empty limit was not explicitly cleared.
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
        campus.cost.max_points_cost, "250000",
        "untouched empty limit must not delete the forced asset's limit"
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

#[test]
fn real_research_editor_load_mod_and_restore_handlers_work() {
    let Some((temp, layout)) = real_layout() else {
        eprintln!("skipping real research editor handler test: fixture absent");
        return;
    };
    let names = NameTable::new();
    let mut editor = ResearchEditor::open(layout.clone(), names, false)
        .expect("open")
        .without_trigger_persistence();
    assert!(!editor.refresh_godlikes().is_empty());
    assert_eq!(
        editor
            .refresh_godlikes()
            .iter()
            .filter(|row| row.is_item())
            .count(),
        11
    );

    // Select/save/clear handlers.
    let selection = editor
        .select(&GodlikeTarget::Item("124839".to_owned()))
        .expect("select");
    assert_eq!(selection.form.min_time, "90:00");
    editor.form.min_workforce = "1500".to_owned();
    let saved = editor
        .save_selected(&[GodlikeTarget::Item("124839".to_owned())], false)
        .expect("save selected");
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].form.min_workforce, "1500");
    assert_eq!(
        editor
            .data
            .godlike("124839")
            .expect("item")
            .cost
            .min_workforce,
        "1500"
    );
    let reselected = editor
        .save_and_select(&GodlikeTarget::Item("124839".to_owned()), true)
        .expect("save and select");
    assert_eq!(reselected.label, "124839"); // empty dictionary falls back to GUID

    // Population handlers write through to the feature file.
    assert!(
        editor
            .set_research_population("114330")
            .expect("population")
    );
    assert!(editor.set_crafting_population("1010117").expect("crafting"));
    let feature =
        read_document(&layout.work_dir().join("120244 [ResearchFeature].xml")).expect("feature");
    assert_eq!(
        select(&feature, "//ResearchFeature/ResearchPopulation"),
        "114330"
    );
    assert_eq!(
        select(&feature, "//ResearchFeature/ItemCraftingWorkforce"),
        "1010117"
    );
    // Empty selection is a no-op, as in the original `If $RES <> ""` guard.
    assert!(
        !editor
            .set_research_population("")
            .expect("empty population")
    );

    // Autosave close handler performs SAVERESEARCH.
    editor.autosave = true;
    let report = editor.close().expect("close").expect("saved");
    assert_eq!(report.fields_written, 20);
    assert!(
        layout
            .work_dir()
            .join("120244 [ResearchFeature].xml")
            .is_file()
    );
    editor.autosave = false;
    assert!(editor.close().expect("close without autosave").is_none());

    // A second editor can load a packaged research mod by name.
    let package_dir = layout.new_mods_dir().join("_res_MyResearch");
    fs::create_dir_all(package_dir.join("data/config/export/main/asset")).expect("pkg dirs");
    fs::create_dir_all(package_dir.join("data/config/gui")).expect("pkg gui");
    fs::write(
        package_dir.join("data/config/gui/texts_german.xml"),
        "<ModOps><ModOp Type=\"add\" Path=\"/TextExport/Texts\"><Text><GUID>124839</GUID><Text>From Package</Text></Text></ModOp></ModOps>",
    )
    .expect("pkg text");
    let feature_bytes =
        fs::read(layout.work_dir().join("120244 [ResearchFeature].xml")).expect("feature bytes");
    let feature_text = String::from_utf8_lossy(&feature_bytes);
    let inner: String = feature_text
        .lines()
        .filter(|line| {
            !line.contains("<ModOps>") && !line.contains("</ModOps>") && !line.contains("<?xml ")
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(
        package_dir.join("data/config/export/main/asset/assets.xml"),
        format!(
            "<?xml version=\"1.0\"?>\n<ModOps>\n<!-- START 120244 [ResearchFeature].xml -->\n{inner}\n<!-- END 120244 [ResearchFeature].xml -->\n</ModOps>\n"
        ),
    )
    .expect("pkg assets");

    let mut second = ResearchEditor::open(layout.clone(), NameTable::new(), false)
        .expect("second open")
        .without_trigger_persistence();
    let (import, update) = second.load_mod("MyResearch").expect("load mod");
    assert_eq!(
        import.extracted_files,
        vec!["120244 [ResearchFeature].xml".to_owned()]
    );
    assert!(!update.restored);
    assert_eq!(second.data.quality(Quality::Common).min_workforce, "1");

    // Restore resets to the bundled working set.
    let (restore, _) = second.restore().expect("restore");
    assert!(restore.force);
    assert!(
        restore
            .copied_files
            .iter()
            .any(|path| path.ends_with("124839 [Lehmvorkommen verschieben].xml"))
    );
    let _ = temp;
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
    let mut editor = ResearchEditor::open(layout.clone(), NameTable::new(), false).expect("open");
    let report = editor.save_research().expect("save with trigger");
    let trigger_path = report.trigger_file.clone().expect("trigger file generated");
    assert_eq!(
        trigger_path,
        layout.work_dir().join("ResearchInstituteTrigger.xml")
    );
    assert!(trigger_path.is_file());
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
    let cache_path = report
        .trigger_cache_file
        .clone()
        .expect("trigger cache written");
    assert!(cache_path.is_file());
    assert!(cache_path.ends_with("_tTriggers/118940.xml"));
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
    let reopened = ResearchEditor::open(layout.clone(), NameTable::new(), false)
        .expect("reopen")
        .without_trigger_persistence();
    assert_eq!(
        reopened.data.trigger_state.mode,
        modtool_features::triggers::TriggerMode::Population
    );
    assert_eq!(
        reopened.data.trigger_state.unlock_population.amount,
        Some(300)
    );
}

#[test]
fn write_atomic_is_available_to_tests() {
    // Keeps the helper import exercised and documents that all file writes are
    // atomic through modtool-tools.
    let temp = tempfile::tempdir().expect("tempdir");
    let path = temp.path().join("atomic.txt");
    write_atomic(&path, b"ok").expect("atomic write");
    assert_eq!(fs::read_to_string(&path).unwrap(), "ok");
}
