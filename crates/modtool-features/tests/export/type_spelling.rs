use super::*;

fn assert_xml_file_types_canonical(label: &str, path: &Path) {
    let xml = fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("{label}: read {}: {error}", path.display()));
    let mut found = 0usize;
    for quote in ['"', '\''] {
        let needle = format!("Type={quote}");
        let mut rest = xml.as_str();
        while let Some(start) = rest.find(&needle) {
            rest = &rest[start + needle.len()..];
            let Some(end) = rest.find(quote) else {
                break;
            };
            let value = &rest[..end];
            rest = &rest[end + quote.len_utf8()..];
            found += 1;
            assert!(
                modtool_core::modop_type::ALL.contains(&value),
                "{label}: {} has non-canonical Type={quote}{value}{quote}: {xml}",
                path.display()
            );
        }
    }
    assert!(found > 0, "{label}: no Type found in {}", path.display());
}

fn assert_all_xml_in_dir_canonical(label: &str, dir: &Path) {
    fn walk(label: &str, dir: &Path, seen: &mut usize) {
        for entry in
            fs::read_dir(dir).unwrap_or_else(|e| panic!("{label}: read {}: {e}", dir.display()))
        {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                walk(label, &path, seen);
            } else if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
            {
                assert_xml_file_types_canonical(label, &path);
                *seen += 1;
            }
        }
    }
    let mut seen = 0;
    walk(label, dir, &mut seen);
    assert!(
        seen > 0,
        "{label}: no XML files written under {}",
        dir.display()
    );
}

/// Every existing export fixture: all six editors, the factory fixture with
/// its chain, pool lists, build menu, triggers, reset trigger and language
/// files, plus the templates copied from `res`.
#[test]
fn every_editor_export_emits_only_canonical_types() {
    // Rich Factory export fixture (chain trace, build menu, pools, triggers,
    // reset trigger, language files, ModTool block).
    let temp = tempfile::TempDir::new().unwrap();
    let request = factory_request(&temp);
    let result = build_mod(&request).unwrap();
    assert_all_xml_in_dir_canonical("factory export", &result.mod_dir);

    // All six editor kinds through build_mod with the shared save wrapper.
    for (editor, template) in [
        (LegacyEditor::Farm, "FarmBuilding"),
        (LegacyEditor::Factory, "FactoryBuilding7"),
        (LegacyEditor::Public, "PublicBuilding"),
        (LegacyEditor::Item, "GuildhouseItem"),
        (LegacyEditor::Vehicle, "Ship"),
        (LegacyEditor::Product, "Product"),
    ] {
        let temp = tempfile::TempDir::new().unwrap();
        let app = test_app(&temp);
        let layout = layout_for(&app, &temp.path().join("new_mods"));
        let guid = "1400001700";
        let save = save_with_asset(guid, &asset_body(guid, template, "Spelling", "0"));
        let mut request =
            ExportRequest::new(layout.clone(), editor, "Spelling", guid).with_save_xml(save);
        request.languages = Some(LanguagesRequest::new(dictionary(&[(guid, "Spelling")])));
        let result = build_mod(&request).unwrap();
        assert_all_xml_in_dir_canonical(&format!("{editor:?} export"), &result.mod_dir);
    }

    // Templates in res that production reaches (ModToolLogo, chains, zzz).
    let local = workspace_root().map(|root| root.join("ModTool_5.5/ModTool/res"));
    let Some(res) = local.filter(|dir| dir.is_dir()).or_else(|| {
        std::env::var_os("MODTOOL_DIR")
            .map(PathBuf::from)
            .map(|dir| dir.join("res"))
            .filter(|dir| dir.is_dir())
    }) else {
        eprintln!("SKIP templates: no res folder");
        return;
    };
    for relative in [
        "chain_add.xml",
        "chain_replace.xml",
        "ModToolLogo/data/config/export/main/asset/assets.xml",
        "zzzTrigger/data/config/export/main/asset/assets.xml",
    ] {
        assert_xml_file_types_canonical(relative, &res.join(relative));
    }
}
