use super::*;

// ---------------------------------------------------------------------------
// SPLITASSETS
// ---------------------------------------------------------------------------

fn split_fixture(temp: &tempfile::TempDir, assets_xml: &str) -> LocalSource {
    let source = temp.path().join("source");
    write_file(&source.join("assets.xml"), assets_xml);
    write_file(&source.join("templates.xml"), SPLIT_TEMPLATES);
    write_file(&source.join("properties.xml"), SPLIT_PROPERTIES);
    write_file(&source.join("texts_english.xml"), SPLIT_TEXTS);
    LocalSource {
        assets: source.join("assets.xml"),
        templates: source.join("templates.xml"),
        properties: source.join("properties.xml"),
        texts: Some(source.join("texts_english.xml")),
    }
}

const SPLIT_TEMPLATES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Templates>
  <Group>
    <Name>TestTemplates</Name>
    <Template>
      <Name>Guildhouse</Name>
      <Properties>
        <Standard>
          <Comments />
          <InfoDescription>0</InfoDescription>
          <Version>main</Version>
        </Standard>
        <Building>
          <AssociatedRegions>Colony01</AssociatedRegions>
        </Building>
      </Properties>
    </Template>
    <Template>
      <Name>Product</Name>
      <Properties>
        <Standard>
          <Version>main</Version>
        </Standard>
        <Product>
          <Name />
        </Product>
      </Properties>
    </Template>
  </Group>
</Templates>
"#;

const SPLIT_PROPERTIES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Properties>
  <Groups>
    <Group>
      <DefaultValues>
        <Standard>
          <Comments />
          <InfoDescription>0</InfoDescription>
          <Version>main</Version>
        </Standard>
        <TextPool>
          <Text>0</Text>
        </TextPool>
      </DefaultValues>
      <Name>Default</Name>
    </Group>
  </Groups>
</Properties>
"#;

const SPLIT_TEXTS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TextExport>
  <Texts>
    <Text><GUID>1001</GUID><Text>Guildhouse Name</Text></Text>
    <Text><GUID>1003</GUID><Text>Product Name</Text></Text>
  </Texts>
</TextExport>
"#;

const SPLIT_ASSETS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Assets>
  <Asset>
    <Template>Guildhouse</Template>
    <Values>
      <Standard>
        <GUID>1001</GUID>
        <Name>guild_origin</Name>
        <InfoDescription>1002</InfoDescription>
        <Version>custom</Version>
      </Standard>
      <Building>
        <AssociatedRegions>Colony01</AssociatedRegions>
      </Building>
    </Values>
  </Asset>
  <Asset>
    <Template>Product</Template>
    <Values>
      <Standard>
        <GUID>1003</GUID>
        <Name>product_origin</Name>
        <InfoDescription>1004</InfoDescription>
        <Version>custom</Version>
      </Standard>
      <Product>
        <Name>1005</Name>
      </Product>
    </Values>
  </Asset>
</Assets>
"#;

#[test]
fn split_assets_uses_gui_filter_file_not_used_templates() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    // The splitter GUI edits bin/assetsplit.txt; the old code read
    // bin/used_templates.txt because SPLITASSETS passed only `-u`.
    write_file(&app.join("bin/assetsplit.txt"), "Guildhouse\n");
    write_file(&app.join("bin/used_templates.txt"), "Product\n");
    let source = split_fixture(&temp, SPLIT_ASSETS);
    let target = temp.path().join("user-target");

    let options = SplitAssetsOptions::new(app.clone(), target.clone(), source.clone());
    let report = split_assets(&options).unwrap();
    assert_eq!(report.assets_dir, target.join("Assets"));
    assert_eq!(report.template_count, 1);
    assert_eq!(
        report.template_list_file,
        Some(app.join("bin/assetsplit.txt"))
    );
    assert_eq!(report.summary.assets_scanned, 2);
    // Only Guildhouse (GUID 1001) is extracted; Product is in the other list.
    assert_eq!(report.summary.assets_matched, 1);
    assert_eq!(report.summary.extracted_top_level, 1);
    // The splitter creates BaseAssetGUID unconditionally and SPLITASSETS
    // deletes it afterwards (68741), so it is gone after a successful run.
    assert!(report.base_asset_folder_removed);
    assert!(!target.join("Assets/BaseAssetGUID").exists());
    // -t sorts into template subfolders, -f/-c are active.
    let extracted = fs::read_dir(target.join("Assets/Guildhouse"))
        .expect("Guildhouse subfolder")
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    assert_eq!(extracted.len(), 1, "{extracted:?}");
    assert!(extracted[0].contains("1001"), "{extracted:?}");
    let wrapper = read_text(&target.join("Assets/Guildhouse").join(&extracted[0]));
    assert!(wrapper.contains("<Template>Guildhouse</Template>"));
    assert!(wrapper.contains("<AssociatedRegions>Colony01</AssociatedRegions>"));

    // Fallback: when assetsplit.txt is absent, used_templates.txt is used.
    fs::remove_file(app.join("bin/assetsplit.txt")).unwrap();
    let target2 = temp.path().join("user-target-2");
    let options2 = SplitAssetsOptions::new(&app, &target2, source.clone());
    let report2 = split_assets(&options2).unwrap();
    assert_eq!(
        report2.template_list_file,
        Some(app.join("bin/used_templates.txt"))
    );
    assert_eq!(report2.summary.assets_matched, 1);
    assert!(target2.join("Assets/Product").is_dir());
    assert!(!target2.join("Assets/Guildhouse").exists());

    // Explicit list file and other flag combinations.
    let filter = temp.path().join("filter.txt");
    write_file(&filter, "Product\n");
    let target3 = temp.path().join("user-target-3");
    let mut options3 = SplitAssetsOptions::new(&app, &target3, source.clone());
    options3.template_list = SplitTemplateList::File(filter);
    options3.subfolders = false;
    options3.fixes = false;
    options3.comments = false;
    let report3 = split_assets(&options3).unwrap();
    assert_eq!(report3.summary.extracted_top_level, 1);
    assert!(fs::read_dir(target3.join("Assets")).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("1003")
    }));
    // A missing explicit list is a structured error.
    let mut bad = SplitAssetsOptions::new(&app, temp.path().join("user-target-4"), source);
    bad.template_list = SplitTemplateList::File(temp.path().join("nope.txt"));
    assert!(matches!(split_assets(&bad), Err(ExportError::Split(_))));
}

#[test]
fn restore_standard_template_filter_handles_backup_spellings() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = temp.path().join("app");
    write_file(&app.join("bin/assetsplit.txt"), "Edited\n");
    write_file(&app.join("bin/assetsplit.Backup"), "Standard\n");
    let restored = restore_standard_template_filter(&app).unwrap();
    assert_eq!(restored, split_template_filter_path(&app));
    assert_eq!(read_text(&restored), "Standard\n");
    // Lower-case backup spelling also works.
    fs::remove_file(app.join("bin/assetsplit.Backup")).unwrap();
    write_file(&app.join("bin/assetsplit.backup"), "Standard2\n");
    restore_standard_template_filter(&app).unwrap();
    assert_eq!(read_text(&restored), "Standard2\n");
    // Missing backup is a structured error (GUI showed "Error restoring backup.").
    fs::remove_file(app.join("bin/assetsplit.backup")).unwrap();
    assert!(matches!(
        restore_standard_template_filter(&app),
        Err(ExportError::MissingInput(_))
    ));
}

#[test]
fn split_assets_real_retail_guildhouse_item_subset() {
    let Some(retail) = retail_live() else {
        return;
    };
    let assets_xml = retail.join("data/config/export/main/asset/assets.xml");
    let Some(subset) = extract_real_assets(&assets_xml, "GuildhouseItem", 3) else {
        return;
    };
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    let source_dir = temp.path().join("source");
    write_file(&source_dir.join("assets.xml"), subset);
    // Real templates/properties/texts are used read-only.
    let source = LocalSource {
        assets: source_dir.join("assets.xml"),
        templates: retail.join("data/config/export/main/asset/templates.xml"),
        properties: retail.join("data/config/export/main/asset/properties.xml"),
        texts: Some(retail.join("data/config/gui/texts_english.xml")),
    };
    write_file(&app.join("bin/assetsplit.txt"), "GuildhouseItem\n");
    let target = temp.path().join("split-target");
    let options = SplitAssetsOptions::new(&app, &target, source);
    let report = split_assets(&options).unwrap();
    assert_eq!(report.summary.assets_scanned, 3);
    assert_eq!(report.summary.assets_matched, 3);
    assert_eq!(report.summary.extracted_top_level, 3);
    assert!(
        report.summary.warnings.is_empty(),
        "{:?}",
        report.summary.warnings
    );
    let folder = target.join("Assets/GuildhouseItem");
    let mut files: Vec<_> = fs::read_dir(&folder)
        .expect("GuildhouseItem output folder")
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    assert_eq!(files.len(), 3);
    let first = parse_file(&files[0]);
    let root = first.root_element().unwrap();
    assert_eq!(first.name(root), Some("ModOps"));
    // Real translated names from texts_english.xml appear in the file names.
    assert!(
        files
            .iter()
            .any(|file| file.to_string_lossy().contains("Angler")),
        "{files:?}"
    );
    // Real comments from -c mention localized text (e.g. the item name).
    let text = read_text(&files[0]);
    assert!(
        text.contains("<!--"),
        "expected translated comments in {}",
        files[0].display()
    );
}

/// 68709 `DirRemove($TARGETDIR, 1)`: the original deletes `<target>\Assets` with everything
/// in it, whatever it is, and the target it offers is the desktop. A folder that the Asset
/// Splitter did not write is left alone until the user has said so.
#[test]
fn split_assets_never_deletes_a_folder_it_did_not_write() {
    let temp = tempfile::TempDir::new().unwrap();
    let app = test_app(&temp);
    write_file(&app.join("bin/assetsplit.txt"), "Guildhouse\n");
    let source = split_fixture(&temp, SPLIT_ASSETS);
    let target = temp.path().join("desktop");
    let assets = target.join("Assets");
    let mine = assets.join("my game/level.unity");
    write_file(&mine, "mine");

    let mut options = SplitAssetsOptions::new(app.clone(), target.clone(), source.clone());
    assert_eq!(foreign_output(&target), Some(assets.clone()));
    let refused = split_assets(&options);
    assert!(
        matches!(&refused, Err(ExportError::ForeignFolder(folder)) if *folder == assets),
        "{refused:?}"
    );
    assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");

    // A run that fails before it writes leaves the folder as it is, and nobody's.
    let mut broken = options.clone();
    broken.replace_foreign = true;
    broken.source.assets = temp.path().join("no such file.xml");
    assert!(split_assets(&broken).is_err());
    assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");
    assert_eq!(foreign_output(&target), Some(assets.clone()));

    // The user has said so: it is replaced, and from now on it is the Asset Splitter's own.
    options.replace_foreign = true;
    split_assets(&options).unwrap();
    assert!(!mine.exists());
    assert!(assets.join(SPLIT_MARK_FILE).is_file());
    assert_eq!(foreign_output(&target), None);
    options.replace_foreign = false;
    write_file(&assets.join("old.xml"), "old");
    split_assets(&options).unwrap();
    assert!(!assets.join("old.xml").exists(), "its own is written anew");
    assert!(assets.join(SPLIT_MARK_FILE).is_file());

    // An empty folder and a missing one are nobody's.
    let fresh = temp.path().join("fresh");
    fs::create_dir_all(fresh.join("Assets")).unwrap();
    assert_eq!(foreign_output(&fresh), None);
    assert_eq!(foreign_output(&temp.path().join("nowhere")), None);
    let mut options = SplitAssetsOptions::new(app, fresh.clone(), source);
    options.replace_output = false;
    split_assets(&options).unwrap();
    assert!(fresh.join("Assets").join(SPLIT_MARK_FILE).is_file());
}
