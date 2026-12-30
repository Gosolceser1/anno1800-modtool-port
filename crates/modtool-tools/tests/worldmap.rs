//! Tests for the shared world-map helpers (AssetFix `-w/-d/-l/-n/-s`).

mod support;

use std::fs;

use modtool_core::asset_xml::Document;
use modtool_tools::common::{ToolsError, csharp_inner_text};
use modtool_tools::worldmap::{
    delete_world_map, fix_world_map, parse_splines_text, replace_splines_in_document,
};
use modtool_tools::xpath::select_nodes;
use support::{WORLD_MAP_XML, Workspace};

fn world_map_workspace() -> (Workspace, std::path::PathBuf) {
    let workspace = Workspace::new();
    let path = workspace.write("world_map_01.xml", WORLD_MAP_XML);
    (workspace, path)
}

fn values(document: &Document, expression: &str) -> Vec<String> {
    let root = document.root_element().unwrap();
    select_nodes(document, root, expression)
        .unwrap()
        .into_iter()
        .map(|node| csharp_inner_text(document, node))
        .collect()
}

#[test]
fn fix_world_map_clones_splines_reverse_pairs_groups_and_updates_ids() {
    let (_workspace, path) = world_map_workspace();
    let report = fix_world_map(&path, "777", "12.5", "-3.25").unwrap();
    assert_eq!(report.previous_id_counter, 100);
    assert_eq!(report.new_id_counter, 106);
    assert_eq!(report.spline_clones_appended, 2);
    assert_eq!(report.k_clones_appended, 2);
    assert_eq!(report.reverse_pairs_added, 2);
    assert_eq!(report.groups_appended, 1);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);

    let document = Document::parse_bytes(&fs::read(&path).unwrap()).unwrap();
    // IdCounter now holds the last assigned id.
    assert_eq!(values(&document, "//IdCounter"), vec!["106".to_owned()]);
    // Original splines are kept; new k/v pairs were appended after them.
    let k_values = values(&document, "//SplineData/k");
    assert_eq!(
        k_values,
        vec![
            "180023_180025",
            "110934_103943",
            "103943_110934",
            "180025_180023",
            "180023_777",
            "777_180023",
            "777_180025",
            "180025_777",
        ]
    );
    let v_names = values(&document, "//SplineData/v/Name");
    assert_eq!(
        v_names,
        vec![
            "180023_180025",
            "110934_103943",
            "103943_110934",
            "180025_180023",
            "180023_777",
            "777_180023",
            "777_180025",
            "180025_777",
        ]
    );
    let v_ids = values(&document, "//SplineData/v/Id");
    // C# appends reverse-pair v records (ids 102, 103) before the normal
    // cloned v record (id 101), so the document order is 102, 103, 101.
    assert_eq!(
        v_ids,
        vec!["50", "51", "52", "53", "102", "103", "101", "104"]
    );
    // New spline clones strip all <i> descendants (legacy behaviour preserved);
    // originals keep their points.
    assert_eq!(
        values(
            &document,
            "//SplineData/v[Name='180023_180025']/ControlPoints/i/x"
        ),
        vec!["1.000000", "3.000000"]
    );
    assert!(
        values(
            &document,
            "//SplineData/v[Name='777_180025']/ControlPoints/i"
        )
        .is_empty()
    );
    assert!(
        values(
            &document,
            "//SplineData/v[Name='777_180025']/ApproximationPoints/i"
        )
        .is_empty()
    );
    // Groups: original 180023 and 180025 remain, new group appended.
    let group_names = values(&document, "//DummyRoot/Groups/i/Name");
    assert_eq!(group_names, vec!["180023", "180025", "777"]);
    let group_ids = values(&document, "//DummyRoot/Groups/i/Id");
    assert_eq!(group_ids, vec!["95", "92", "105"]);
    // The cloned group's first Position and every Name/Id descendant are adjusted.
    assert_eq!(
        values(&document, "//DummyRoot/Groups/i[Name='777']/Position/x"),
        vec!["12.5"]
    );
    assert_eq!(
        values(&document, "//DummyRoot/Groups/i[Name='777']/Position/z"),
        vec!["-3.25"]
    );
    assert_eq!(
        values(&document, "//DummyRoot/Groups/i[Name='777']/Dummies/i/Name"),
        vec!["777_0"]
    );
    assert_eq!(
        values(&document, "//DummyRoot/Groups/i[Name='777']/Dummies/i/Id"),
        vec!["106"]
    );
    // Original group data is untouched.
    assert_eq!(
        values(&document, "//DummyRoot/Groups/i[Name='180023']/Position/x"),
        vec!["1.000000"]
    );
    assert_eq!(
        values(
            &document,
            "//DummyRoot/Groups/i[Name='180023']/Dummies/i/Id"
        ),
        vec!["96"]
    );
}

#[test]
fn fix_world_map_handles_missing_parts_without_crashing() {
    // Missing IdCounter: structured error; file not modified.
    let workspace = Workspace::new();
    let path = workspace.write("map.xml", "<DummyRoot><Groups></Groups></DummyRoot>");
    let before = workspace.read("map.xml");
    let error = fix_world_map(&path, "777", "1", "2").unwrap_err();
    assert!(
        matches!(error, ToolsError::MissingElement { .. }),
        "{error:?}"
    );
    assert_eq!(workspace.read("map.xml"), before);

    // Invalid IdCounter.
    let path = workspace.write(
        "map.xml",
        "<DummyRoot><IdCounter>abc</IdCounter><Groups></Groups></DummyRoot>",
    );
    let error = fix_world_map(&path, "777", "1", "2").unwrap_err();
    assert!(matches!(error, ToolsError::Data { .. }), "{error:?}");

    // No SplineData but a matching group: group is cloned and IdCounter updated;
    // a warning records the missing spline section (C# threw NullReference).
    let path = workspace.write(
        "map.xml",
        "<DummyRoot><IdCounter>10</IdCounter><Groups><i><Name>180023</Name><Id>3</Id><Position><x>9</x><z>8</z></Position></i></Groups></DummyRoot>",
    );
    let report = fix_world_map(&path, "555", "1.25", "2.5").unwrap();
    assert_eq!(report.spline_clones_appended, 0);
    assert_eq!(report.groups_appended, 1);
    assert_eq!(report.new_id_counter, 11);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("SplineData"))
    );
    let document = Document::parse_bytes(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(values(&document, "//Groups/i/Name"), vec!["180023", "555"]);
    assert_eq!(values(&document, "//Groups/i/Id"), vec!["3", "11"]);
    assert_eq!(values(&document, "//IdCounter"), vec!["11"]);

    // Matching v without a previous sibling: warning, not a crash.
    let path = workspace.write(
        "map.xml",
        "<DummyRoot><IdCounter>10</IdCounter><SplineData><v><Name>180023_x</Name><Id>1</Id></v></SplineData></DummyRoot>",
    );
    let report = fix_world_map(&path, "555", "1", "2").unwrap();
    assert_eq!(report.spline_clones_appended, 0);
    assert_eq!(report.new_id_counter, 10);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("previous sibling"))
    );

    // Matching v preceded by k but missing Id: skipped with a warning.
    let path = workspace.write(
        "map.xml",
        "<DummyRoot><IdCounter>10</IdCounter><SplineData><k>180023_x</k><v><Name>180023_x</Name></v></SplineData></DummyRoot>",
    );
    let report = fix_world_map(&path, "555", "1", "2").unwrap();
    assert_eq!(report.spline_clones_appended, 0);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("no Id"))
    );

    // Previous sibling is not k: C# `continue`s, no warning needed.
    let path = workspace.write(
        "map.xml",
        "<DummyRoot><IdCounter>10</IdCounter><SplineData><other>180023</other><v><Name>180023_x</Name><Id>1</Id></v></SplineData></DummyRoot>",
    );
    let report = fix_world_map(&path, "555", "1", "2").unwrap();
    assert_eq!(report.spline_clones_appended, 0);
    assert_eq!(report.new_id_counter, 10);

    // No Groups element: warning instead of NullReference.
    let path = workspace.write(
        "map.xml",
        "<DummyRoot><IdCounter>10</IdCounter><SplineData></SplineData></DummyRoot>",
    );
    let report = fix_world_map(&path, "555", "1", "2").unwrap();
    assert_eq!(report.groups_appended, 0);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("Groups"))
    );
}

#[test]
fn delete_world_map_removes_named_splines_preceding_k_and_groups() {
    let (_workspace, path) = world_map_workspace();
    let report = delete_world_map(&path, "180023").unwrap();
    assert_eq!(report.splines_removed, 2);
    assert_eq!(report.k_records_removed, 2);
    assert_eq!(report.groups_removed, 1);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);

    let document = Document::parse_bytes(&fs::read(&path).unwrap()).unwrap();
    // Both matching v records (not just their Name children) and both
    // preceding k labels were removed (orphan-v fix).
    assert_eq!(
        values(&document, "//SplineData/k"),
        vec!["110934_103943", "103943_110934"]
    );
    assert_eq!(
        values(&document, "//SplineData/v/Name"),
        vec!["110934_103943", "103943_110934"]
    );
    let root = document.root_element().unwrap();
    assert_eq!(
        select_nodes(&document, root, "//SplineData/v")
            .unwrap()
            .len(),
        2
    );
    // The matching group was removed; 180025 stays; IdCounter unchanged.
    assert_eq!(
        values(&document, "//DummyRoot/Groups/i/Name"),
        vec!["180025"]
    );
    assert_eq!(values(&document, "//IdCounter"), vec!["100"]);

    // Deleting a GUID that is not referenced changes nothing semantically.
    let (_workspace2, path2) = world_map_workspace();
    let report = delete_world_map(&path2, "999999").unwrap();
    assert_eq!(report.splines_removed, 0);
    assert_eq!(report.k_records_removed, 0);
    assert_eq!(report.groups_removed, 0);
    assert_eq!(
        values(
            &Document::parse_bytes(&fs::read(&path2).unwrap()).unwrap(),
            "//DummyRoot/Groups/i/Name"
        ),
        vec!["180023", "180025"]
    );

    // Both matching v records are removed. The first is preceded by a k that
    // contains the GUID, so that k is removed too; the second's previous
    // sibling is the first v (not a k), so nothing else is removed.
    let workspace = Workspace::new();
    let path = workspace.write(
        "map.xml",
        "<DummyRoot><Groups></Groups><SplineData><k>abc_x</k><v><Name>_abc</Name><Id>1</Id></v><v><Name>abc_</Name><Id>2</Id></v></SplineData></DummyRoot>",
    );
    let report = delete_world_map(&path, "abc").unwrap();
    assert_eq!(report.splines_removed, 2);
    assert_eq!(report.k_records_removed, 1);
    let document = Document::parse_bytes(&fs::read(&path).unwrap()).unwrap();
    let root = document.root_element().unwrap();
    assert!(values(&document, "//SplineData/v/Name").is_empty());
    assert!(
        select_nodes(&document, root, "//SplineData/v")
            .unwrap()
            .is_empty()
    );

    // The matching v is removed even if the preceding k does not contain the
    // GUID; only the v is removed in that case (the k label is left alone).
    let path = workspace.write(
        "map3.xml",
        "<DummyRoot><Groups></Groups><SplineData><k>other</k><v><Name>_abc</Name><Id>1</Id></v></SplineData></DummyRoot>",
    );
    let report = delete_world_map(&path, "abc").unwrap();
    assert_eq!(report.splines_removed, 1);
    assert_eq!(report.k_records_removed, 0);
    let document = Document::parse_bytes(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(values(&document, "//SplineData/k"), vec!["other"]);
    let root = document.root_element().unwrap();
    assert!(
        select_nodes(&document, root, "//SplineData/v")
            .unwrap()
            .is_empty()
    );

    // Missing Groups/SplineData: warnings, not crashes.
    let path = workspace.write("map2.xml", "<DummyRoot></DummyRoot>");
    let report = delete_world_map(&path, "abc").unwrap();
    assert_eq!(report.splines_removed, 0);
    assert_eq!(report.groups_removed, 0);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("SplineData"))
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("Groups"))
    );
    assert_eq!(workspace.read("map2.xml"), "<DummyRoot />");
}

fn point_x_values(document: &Document, spline_name: &str, section: &str) -> Vec<String> {
    values(
        document,
        &format!("//SplineData/v[Name='{spline_name}']/{section}/i/x"),
    )
}

fn replace(map: &str, splines: &str) -> Result<Document, ToolsError> {
    let mut document = Document::parse(map).unwrap();
    replace_splines_in_document(&mut document, splines, std::path::Path::new("map.xml"))?;
    Ok(document)
}

#[test]
fn replace_splines_turns_the_points_of_the_way_back() {
    let header = "110934;103943;1\n10;0.5;20\n11;0.5;21\n12;0.5;22\n";
    let document = replace(WORLD_MAP_XML, header).unwrap();
    assert_eq!(
        point_x_values(&document, "110934_103943", "ControlPoints"),
        vec!["10", "11", "12"]
    );
    assert_eq!(
        point_x_values(&document, "110934_103943", "ApproximationPoints"),
        vec!["10", "11", "12"]
    );
    assert_eq!(
        point_x_values(&document, "103943_110934", "ControlPoints"),
        vec!["12", "11", "10"]
    );
    assert_eq!(
        point_x_values(&document, "103943_110934", "ApproximationPoints"),
        vec!["12", "11", "10"]
    );
    // Values (including y) are written in the x/y/z order from the file.
    assert_eq!(
        values(
            &document,
            "//SplineData/v[Name='110934_103943']/ControlPoints/i/y"
        ),
        vec!["0.5", "0.5", "0.5"]
    );
    assert_eq!(
        values(
            &document,
            "//SplineData/v[Name='110934_103943']/ControlPoints/i/z"
        ),
        vec!["20", "21", "22"]
    );
    // Existing points were cleared (original x=5 is gone); unrelated spline kept.
    assert_eq!(
        point_x_values(&document, "110934_103943", "ControlPoints"),
        vec!["10", "11", "12"]
    );
    assert_eq!(
        point_x_values(&document, "180023_180025", "ControlPoints"),
        vec!["1.000000", "3.000000"]
    );
    assert_eq!(
        point_x_values(&document, "180023_180025", "ApproximationPoints"),
        vec!["1.000000"]
    );
}

#[test]
fn replace_splines_checks_the_points_and_the_map() {
    // Malformed header/rows are rejected by the parser.
    assert!(matches!(
        parse_splines_text("").unwrap_err(),
        ToolsError::Data { .. }
    ));
    assert!(matches!(
        parse_splines_text("only;two").unwrap_err(),
        ToolsError::Data { .. }
    ));
    assert!(matches!(
        parse_splines_text("a;b;0\n1;2").unwrap_err(),
        ToolsError::Data { .. }
    ));
    // Extra fields are ignored like C# Split(';')[0..2].
    let (name, name2, flag, points) = parse_splines_text("a;b;0;extra\n1;2;3;extra\n").unwrap();
    assert_eq!(
        (name.as_str(), name2.as_str(), flag.as_str()),
        ("a", "b", "0")
    );
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].x, "1");
    assert_eq!(points[0].z, "3");
    assert_eq!(parse_splines_text("a;b;1\r\n").unwrap().3.len(), 0);

    // Only a route without points may be missing in the map.
    let missing = |splines| {
        matches!(
            replace(WORLD_MAP_XML, splines),
            Err(ToolsError::MissingElement { .. })
        )
    };
    assert!(missing("no;such;0\n1;2;3\n"));
    assert!(missing("110934;missing;1\n1;2;3\n"));
    assert!(replace(WORLD_MAP_XML, "no;such;0\n").is_ok());
    // A route without <ControlPoints>.
    let map = "<DummyRoot><SplineData><v><Name>a_b</Name><ApproximationPoints /></v></SplineData></DummyRoot>";
    assert!(matches!(
        replace(map, "a;b;0\n1;2;3\n"),
        Err(ToolsError::MissingElement { .. })
    ));
}

#[test]
fn unit_helper_parse_splines_handles_bom_and_crlf() {
    let (name, name2, flag, points) =
        parse_splines_text("\u{feff}A;B;1\r\n1;2;3\r\n4;5;6\r\n").unwrap();
    assert_eq!(
        (name.as_str(), name2.as_str(), flag.as_str()),
        ("A", "B", "1")
    );
    assert_eq!(points.len(), 2);
    assert_eq!(points[1].y, "5");
}
