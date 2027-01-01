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

const TYPE_GAME: &str = "<AssetList><Groups><Group><Assets>\
<Asset><Template>T</Template><Values><Standard><GUID>10</GUID><Name>Ten</Name></Standard>\
<Flags>A;B</Flags><List><Item><Key>1</Key></Item><Item><Key>2</Key></Item></List></Values></Asset>\
<Asset><Values><Standard><GUID>11</GUID><Name>Eleven</Name></Standard><Flags>C</Flags></Values></Asset>\
</Assets></Group></Groups></AssetList>";

fn applied_type_mod(list: &str) -> String {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = dir.path().join("type_test");
    let at = folder.join("data/config/export/main/asset");
    fs::create_dir_all(&at).unwrap();
    fs::write(
        folder.join("modinfo.json"),
        r#"{"ModID":"type_test","Version":"1.0.0"}"#,
    )
    .unwrap();
    fs::write(at.join("assets.xml"), list).unwrap();
    let installed = modtool_modloader::applied::installed_in(dir.path()).unwrap();
    let applied = installed.applied(ASSETS, TYPE_GAME.as_bytes()).unwrap();
    String::from_utf8(applied.bytes).unwrap()
}

#[test]
fn old_spellings_of_all_six_types_match_canonical_spelling_in_engine() {
    let old = r#"<ModOps>
  <ModOp GUID="10" Type="Replace" Path="/Values/Standard/Name"><Name>Ten old</Name></ModOp>
  <ModOp GUID="11" Type="Add" Path="/Values/Extra"><X>1</X></ModOp>
  <ModOp GUID="10" Type="addprevsibling" Path="/Values/Flags"><Before/></ModOp>
  <ModOp GUID="10" Type="addnextsibling" Path="/Values/Flags"><AfterLower/></ModOp>
  <ModOp GUID="10" Type="addnextSibling" Path="/Values/Flags"><AfterMixed/></ModOp>
  <ModOp GUID="10" Type="AddNextSibling" Path="/Values/Flags"><AfterCamel/></ModOp>
  <ModOp GUID="11" Type="Remove" Path="/Values/Flags"/>
  <ModOp GUID="10" Type="Merge" Path="/Values/List"><List><Item><Key>3</Key></Item></List></ModOp>
</ModOps>"#;
    let new = r#"<ModOps>
  <ModOp GUID="10" Type="replace" Path="/Values/Standard/Name"><Name>Ten old</Name></ModOp>
  <ModOp GUID="11" Type="add" Path="/Values/Extra"><X>1</X></ModOp>
  <ModOp GUID="10" Type="addPrevSibling" Path="/Values/Flags"><Before/></ModOp>
  <ModOp GUID="10" Type="addNextSibling" Path="/Values/Flags"><AfterLower/></ModOp>
  <ModOp GUID="10" Type="addNextSibling" Path="/Values/Flags"><AfterMixed/></ModOp>
  <ModOp GUID="10" Type="addNextSibling" Path="/Values/Flags"><AfterCamel/></ModOp>
  <ModOp GUID="11" Type="remove" Path="/Values/Flags"/>
  <ModOp GUID="10" Type="merge" Path="/Values/List"><List><Item><Key>3</Key></Item></List></ModOp>
</ModOps>"#;
    let old_out = applied_type_mod(old);
    let new_out = applied_type_mod(new);
    assert_eq!(
        old_out, new_out,
        "old and new spellings must give the same game data"
    );
    assert_ne!(
        old_out, TYPE_GAME,
        "the operations must have changed the game data"
    );
    assert!(old_out.contains("Ten old"), "{old_out}");
    assert!(old_out.contains("<AfterLower"), "{old_out}");
    assert!(old_out.contains("<AfterMixed"), "{old_out}");
    assert!(old_out.contains("<AfterCamel"), "{old_out}");
    assert!(old_out.contains("<Before"), "{old_out}");
    assert!(old_out.contains("<Key>3</Key>"), "{old_out}");
}
