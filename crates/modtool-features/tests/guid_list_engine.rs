//! The game's loader splits a ModOp GUID list at commas without trimming; the
//! reader helpers say exactly which objects it names.

use std::fs;

use modtool_mods::{guid_list, names_guid};

const ASSETS: &str = "data/config/export/main/asset/assets.xml";
const GAME: &str = "<AssetList><Assets>\
<Asset><Template>Product</Template><Values><Standard><GUID>10</GUID><Name>Ten</Name></Standard></Values></Asset>\
<Asset><Template>Product</Template><Values><Standard><GUID>11</GUID><Name>Eleven</Name></Standard></Values></Asset>\
</Assets></AssetList>";

fn applied(list: &str) -> String {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = dir.path().join("list_test");
    let at = folder.join("data/config/export/main/asset");
    fs::create_dir_all(&at).unwrap();
    fs::write(
        folder.join("modinfo.json"),
        r#"{"ModID":"list_test","Version":"1.0.0"}"#,
    )
    .unwrap();
    fs::write(at.join("assets.xml"), list).unwrap();
    let installed = modtool_modloader::applied::installed_in(dir.path()).unwrap();
    let applied = installed.applied(ASSETS, GAME.as_bytes()).unwrap();
    String::from_utf8(applied.bytes).unwrap()
}

fn name(text: &str, guid: &str) -> String {
    let document = modtool_core::asset_xml::Document::parse(text).unwrap();
    let asset = document
        .descendants_named(document.root(), "Asset")
        .find(|asset| {
            document
                .path_text(*asset, &["Values", "Standard", "GUID"])
                .is_some_and(|value| value.trim() == guid)
        })
        .expect("asset");
    document
        .path_text(asset, &["Values", "Standard", "Name"])
        .unwrap_or_default()
        .trim()
        .to_owned()
}

#[test]
fn engine_no_trim_matches_guid_list_and_names_guid() {
    let list = r#"<ModOps><ModOp Type="replace" GUID="10, 11" Path="/Values/Standard/Name"><Name>Changed</Name></ModOp></ModOps>"#;
    let out = applied(list);
    assert_eq!(name(&out, "10"), "Changed", "{out}");
    assert_eq!(name(&out, "11"), "Eleven", "{out}");
    assert_eq!(guid_list("10, 11"), vec!["10", " 11"]);
    assert!(names_guid("10, 11", "10"));
    assert!(!names_guid("10, 11", "11"));

    // The canonical list hits both objects, as names_guid says.
    let list = r#"<ModOps><ModOp Type="replace" GUID="10,11" Path="/Values/Standard/Name"><Name>Changed</Name></ModOp></ModOps>"#;
    let out = applied(list);
    assert_eq!(name(&out, "10"), "Changed", "{out}");
    assert_eq!(name(&out, "11"), "Changed", "{out}");
    assert_eq!(guid_list("10,11"), vec!["10", "11"]);
    assert!(names_guid("10,11", "10"));
    assert!(names_guid("10,11", "11"));
}
