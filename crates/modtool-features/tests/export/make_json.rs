use super::*;

// ---------------------------------------------------------------------------
// MAKEJSON
// ---------------------------------------------------------------------------

#[test]
fn make_json_writes_valid_escaped_metadata() {
    let assets = r#"<ModOps>
  <ModOp GUID="114341" Type="addNextSibling">
    <Asset>
      <Template>PublicBuilding</Template>
      <Values>
        <Standard>
          <GUID>1400000401</GUID>
          <Name>Quoted "Name" \ slash</Name>
          <InfoDescription>1400000402</InfoDescription>
        </Standard>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="500029" Type="addNextSibling">
    <Asset>
      <Template>ProductionChain</Template>
      <Values>
        <Standard><GUID>1400000403</GUID><Name>chain</Name></Standard>
      </Values>
    </Asset>
  </ModOp>
  <ModOp GUID="130248" Type="addnextSibling">
    <Asset>
      <Template>Trigger</Template>
      <Values>
        <Standard><GUID>1400000404</GUID><Name>Register</Name></Standard>
      </Values>
    </Asset>
  </ModOp>
</ModOps>"#;
    let dictionary = dictionary(&[
        ("1400000401", "Quoted \"Name\" \\ slash\nsecond line"),
        ("1400000403", "Chain \"text\""),
    ]);
    let info = make_json(assets, "my \"mod\"", "Author \"A\"", &dictionary).unwrap();
    assert_eq!(info.version, "1");
    // Trigger GUID 1400000404 is not localized -> only 0401 and 0403.
    assert_eq!(info.mod_id, "modtool_my_mod_1400000401_1400000403");
    let expected_description = "Quoted \"Name\" \\ slash\nsecond line,Chain \"text\"";
    assert_eq!(
        info.category.english.as_deref(),
        Some("PublicBuilding,ProductionChain,Trigger")
    );
    assert_eq!(info.mod_name.english, "my \"mod\"");
    assert_eq!(
        info.description.english.as_deref(),
        Some(expected_description)
    );
    assert_eq!(info.creator_name, "Author \"A\"");
    assert!(info.incompatible_ids.is_empty());
    assert!(info.mod_dependencies.is_none());
    assert!(info.known_issues.is_none());
    assert!(info.dlc_dependencies.is_none());
    assert!(info.creator_contact.is_none());
    assert!(info.image.is_none());
    // All eleven language keys carry the same values, in the original order.
    for (language, category) in info.category.entries() {
        assert_eq!(
            category.as_deref(),
            Some("PublicBuilding,ProductionChain,Trigger"),
            "{language}"
        );
    }
    for (language, name) in info.mod_name.entries() {
        assert_eq!(name, "my \"mod\"", "{language}");
    }
    for (language, description) in info.description.entries() {
        assert_eq!(
            description.as_deref(),
            Some(expected_description),
            "{language}"
        );
    }

    // Fix: the original string concatenation produced invalid JSON for quotes,
    // backslashes and newlines.  The serde output must parse and round-trip.
    let json = info.to_json().unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
    assert_eq!(value["Version"], "1");
    assert_eq!(value["ModID"], "modtool_my_mod_1400000401_1400000403");
    assert_eq!(
        value["Category"]["English"],
        "PublicBuilding,ProductionChain,Trigger"
    );
    assert_eq!(value["ModName"]["Chinese"], "my \"mod\"");
    assert_eq!(value["Description"]["Taiwanese"], expected_description);
    assert_eq!(value["IncompatibleIds"], serde_json::json!([]));
    assert_eq!(value["Anno"], 7);
    assert_eq!(value["ModDependencies"], serde_json::Value::Null);
    assert_eq!(value["KnownIssues"], serde_json::Value::Null);
    assert_eq!(value["DLCDependencies"], serde_json::Value::Null);
    assert_eq!(value["CreatorContact"], serde_json::Value::Null);
    assert_eq!(value["Image"], serde_json::Value::Null);
    assert_eq!(value["CreatorName"], "Author \"A\"");
    // Field order follows the AutoIt writer (Version, ModID, ... Image).
    let version_at = json.find("\"Version\"").unwrap();
    let modid_at = json.find("\"ModID\"").unwrap();
    let image_at = json.find("\"Image\"").unwrap();
    assert!(version_at < modid_at && modid_at < image_at);
    let roundtrip = ModInfo::from_json(&json).unwrap();
    assert_eq!(roundtrip, info);
}

#[test]
fn make_json_category_null_empty_and_no_guid_errors() {
    let assets = r#"<ModOps><ModOp GUID='114341' Type="addNextSibling"><Asset><Values><Standard><GUID>1400000500</GUID></Standard></Values></Asset></ModOp></ModOps>"#;
    let info = make_json(assets, "NoTemplates", "Author", &dictionary(&[])).unwrap();
    assert!(info.category.english.is_none());
    assert!(info.description.english.is_none());
    assert_eq!(info.mod_id, "modtool_notemplates");
    // All eleven entries are null.
    for (language, category) in info.category.entries() {
        assert!(category.is_none(), "{language}");
    }
    // The original returned 0 and wrote nothing when no GUID existed; the port
    // surfaces a structured error.
    let error = make_json("<ModOps/>", "X", "Y", &GameTextDictionary::new()).unwrap_err();
    assert!(matches!(error, ExportError::InvalidInput(_)));
    let error = make_json("<NotModOps/>", "X", "Y", &GameTextDictionary::new()).unwrap_err();
    assert!(matches!(error, ExportError::InvalidInput(_)));
}

#[test]
fn generated_mod_id_is_unique_per_mod() {
    let assets = r#"<ModOps><ModOp GUID="114341" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000401</GUID></Standard></Values></Asset></ModOp></ModOps>"#;
    let dict = dictionary(&[("1400000401", "Widget")]);
    let info_a = make_json(assets, "Mod A", "Author", &dict).unwrap();
    let info_b = make_json(assets, "Mod B", "Author", &dict).unwrap();
    assert_ne!(
        info_a.mod_id, info_b.mod_id,
        "two mods must not share a ModID: {}",
        info_a.mod_id
    );
    assert_eq!(info_a.mod_id, "modtool_mod_a_1400000401");
    assert_eq!(info_b.mod_id, "modtool_mod_b_1400000401");
}

#[test]
fn mod_id_of_name_without_ascii_letters_uses_stable_hash() {
    let assets = r#"<ModOps><ModOp GUID="114341" Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000401</GUID></Standard></Values></Asset></ModOp></ModOps>"#;
    let empty = GameTextDictionary::new();
    let bakery = make_json(assets, "面包店", "Author", &empty).unwrap();
    let mill = make_json(assets, "磨坊", "Author", &empty).unwrap();
    let again = make_json(assets, "面包店", "Author", &empty).unwrap();
    assert_ne!(bakery.mod_id, mill.mod_id, "{}", bakery.mod_id);
    assert_eq!(bakery.mod_id, "modtool_xb428353b");
    assert_eq!(mill.mod_id, "modtool_xe04400a7");
    assert_eq!(bakery.mod_id, again.mod_id);
}

#[test]
fn export_modinfo_accepts_documented_minimal_json() {
    let json = r#"{"Anno":7,"Version":"1.0.0","ModID":"first-mod-jakob","Category":{"English":"Gameplay"},"ModName":{"English":"First Mod"}}"#;
    let info = ModInfo::from_json(json).expect("documented minimal 1800 modinfo parses");
    assert_eq!(info.version, "1.0.0");
    assert_eq!(info.mod_id, "first-mod-jakob");
    assert_eq!(info.category.english.as_deref(), Some("Gameplay"));
    assert_eq!(info.mod_name.english, "First Mod");
    let json = info.to_json().unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["Anno"], 7);
    assert_eq!(value["ModName"]["English"], "First Mod");
    assert_eq!(value["Category"]["English"], "Gameplay");
}

#[test]
fn write_modinfo_file_and_safe_name() {
    let temp = tempfile::TempDir::new().unwrap();
    let assets = r#"<ModOps><ModOp GUID='114341' Type="addNextSibling"><Asset><Template>Product</Template><Values><Standard><GUID>1400000600</GUID></Standard></Values></Asset></ModOp></ModOps>"#;
    let info = make_json(
        assets,
        "Test",
        "Author",
        &dictionary(&[("1400000600", "Test")]),
    )
    .unwrap();
    let report = write_modinfo_file(temp.path(), &info, "modinfo.json").unwrap();
    assert_eq!(report.path, temp.path().join("modinfo.json"));
    assert!(report.bytes > 0);
    let parsed = ModInfo::from_json(&read_text(&report.path)).unwrap();
    assert_eq!(parsed, info);
    // A nested or traversal name is rejected.
    for bad in ["sub/modinfo.json", "../modinfo.json", "C:\\modinfo.json"] {
        let error = write_modinfo_file(temp.path(), &info, bad).unwrap_err();
        assert!(
            matches!(error, ExportError::UnsafePath { .. }),
            "{bad} -> {error}"
        );
    }
    // Empty name falls back to the original file name.
    let report = write_modinfo_file(temp.path(), &info, "").unwrap();
    assert_eq!(report.path, temp.path().join("modinfo.json"));
}

#[test]
fn modinfo_roundtrips_shipped_zzz_trigger_file() {
    let Some(app) = real_app_dir() else {
        return;
    };
    let shipped = app.join("res/zzzTrigger/modinfo.json");
    if !shipped.is_file() {
        return;
    }
    let text = read_text(&shipped);
    let parsed =
        ModInfo::from_json(&text).expect("shipped modinfo.json must parse with the port model");
    assert_eq!(parsed.version, "1");
    assert_eq!(parsed.mod_id, "modtool_1400000012");
    assert_eq!(parsed.mod_name.english, "salama_die_seherin");
    assert_eq!(
        parsed.description.english.as_deref(),
        Some("Salama die Seherin")
    );
    assert_eq!(
        parsed.category.english.as_deref(),
        Some("TownhallItem,Trigger,Trigger")
    );
    assert_eq!(parsed.creator_name, "Pogobuckel");
    assert_eq!(parsed.incompatible_ids, vec![None]);
}

#[test]
fn make_json_on_shipped_zzz_trigger_assets() {
    let Some(app) = real_app_dir() else {
        return;
    };
    let assets = app.join("res/zzzTrigger/data/config/export/main/asset/assets.xml");
    if !assets.is_file() {
        return;
    }
    let bytes = fs::read(&assets).unwrap();
    let document = Document::parse_bytes(&bytes).unwrap();
    // The shipped mod uses [ModOps] with two real Trigger assets (2100000001 and
    // 2100000002), each localized by the game's texts in the real catalog.
    let info = make_json(
        &read_text(&assets),
        "salama_die_seherin",
        "Pogobuckel",
        &dictionary(&[
            ("2100000001", "Register Trigger"),
            ("2100000002", "Emergency Unlock"),
        ]),
    )
    .unwrap();
    assert_eq!(
        info.mod_id,
        "modtool_salama_die_seherin_2100000001_2100000002"
    );
    assert_eq!(info.category.english.as_deref(), Some("Trigger,Trigger"));
    assert_eq!(
        info.description.english.as_deref(),
        Some("Register Trigger,Emergency Unlock")
    );
    assert_eq!(modops_of(&document).len(), 2);
    // The shipped modinfo.json format (same keys/null layout) parses and the
    // generated document has the same schema.
    let generated: serde_json::Value = serde_json::from_str(&info.to_json().unwrap()).unwrap();
    for key in [
        "Version",
        "ModID",
        "IncompatibleIds",
        "ModDependencies",
        "Category",
        "ModName",
        "Description",
        "KnownIssues",
        "DLCDependencies",
        "CreatorName",
        "CreatorContact",
        "Image",
    ] {
        assert!(generated.get(key).is_some(), "missing key {key}");
    }
    let languages = [
        "Chinese",
        "English",
        "French",
        "German",
        "Italian",
        "Japanese",
        "Korean",
        "Polish",
        "Russian",
        "Spanish",
        "Taiwanese",
    ];
    for map_key in ["Category", "ModName", "Description"] {
        for language in languages {
            assert!(
                generated[map_key].get(language).is_some(),
                "missing {map_key}/{language}"
            );
        }
    }
}
