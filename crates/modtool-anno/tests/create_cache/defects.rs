use super::*;

// ---------------------------------------------------------------------------
// Defect fixes over the original CreateCache.exe behaviour
// ---------------------------------------------------------------------------

/// The English file of the game has 1,013 entries like this one: a text never written.
#[test]
fn the_mark_for_a_text_never_written_is_not_stored() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write_str(
        root,
        "texts_english.xml",
        "<TextExport><Texts>\
         <Text><GUID>192423</GUID><Text>\u{c2}\u{a7}--192423--\u{c2}\u{a7}</Text></Text>\
         <Text><GUID>192424</GUID><Text>All Production Buildings</Text></Text>\
         </Texts></TextExport>",
    );
    let mut cache = EditorCache::new("english");
    let mut log = BuildLog::default();
    let unique = cache
        .integrate_anno_lang(&root.join("texts_english.xml"), &mut log)
        .unwrap();
    assert_eq!(unique, 1);
    assert_eq!(
        cache.text_original_cache,
        ["192424->All Production Buildings"]
    );
    assert_eq!(cache.translate("192423"), "");
}

#[test]
fn text_cache_deduplicates_keys_and_mod_texts_override_game_texts() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write_str(
        root,
        "texts_english.xml",
        r#"<TextExport><Texts>
  <Text><GUID>11</GUID><Text>Old Eleven</Text></Text>
  <Text><GUID>11</GUID><Text>New Eleven</Text></Text>
  <Text><GUID>500</GUID><Text>Game Five Hundred</Text></Text>
  <Text><GUID>20</GUID><Text>Game Twenty</Text></Text>
</Texts></TextExport>"#,
    );
    write_str(
        root,
        "mod_texts.xml",
        r#"<ModOps><ModOp>
  <Text><GUID>500</GUID><Text>Mod Five Hundred First</Text></Text>
  <Text><GUID>500</GUID><Text>Mod Five Hundred</Text></Text>
  <Text><GUID>600</GUID><Text>Mod Six Hundred</Text></Text>
</ModOp></ModOps>"#,
    );
    let mut cache = EditorCache::new("english");
    let mut log = BuildLog::default();

    // Duplicate game GUIDs keep one line (last value wins, first position).
    let unique = cache
        .integrate_anno_lang(&root.join("texts_english.xml"), &mut log)
        .unwrap();
    assert_eq!(unique, 3);
    assert_eq!(
        cache.text_original_cache,
        [
            "11->New Eleven",
            "500->Game Five Hundred",
            "20->Game Twenty",
        ]
    );
    assert_eq!(cache.translate("11"), "New Eleven");

    // Duplicate mod GUIDs replace the earlier mod line (last mod wins).
    cache.integrate_language(&root.join("mod_texts.xml"), &mut log);
    assert_eq!(
        cache.text_cache,
        ["500->Mod Five Hundred", "600->Mod Six Hundred"]
    );
    assert_eq!(cache.translate("500"), "Mod Five Hundred");

    // cleanLanguage keeps the original 500 line in texts_original.cache but
    // does not duplicate or override the mod text in texts_<lang>.cache.
    let collection = Document::parse("<ModOps></ModOps>").unwrap();
    let include = ["11".to_owned(), "500".to_owned(), "20".to_owned()];
    let clean = cache.clean_language(&collection, &include, &mut log);
    assert_eq!(clean.kept_texts, 3);
    assert_eq!(clean.dropped_texts, 0);
    assert_eq!(
        cache.text_original_cache,
        [
            "11->New Eleven",
            "500->Game Five Hundred",
            "20->Game Twenty",
        ]
    );
    assert_eq!(
        cache.text_cache,
        [
            "500->Mod Five Hundred",
            "600->Mod Six Hundred",
            "11->New Eleven",
            "20->Game Twenty",
        ]
    );

    // Running cleanLanguage again neither duplicates textCache lines nor
    // changes the filtered original cache.
    let clean_again = cache.clean_language(&collection, &include, &mut log);
    assert_eq!(clean_again.kept_texts, 3);
    assert_eq!(
        cache.text_cache,
        [
            "500->Mod Five Hundred",
            "600->Mod Six Hundred",
            "11->New Eleven",
            "20->Game Twenty",
        ]
    );
}

#[test]
fn integrate_fixes_io_filters_empty_fields_and_override_replacement() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut cache = EditorCache::new("english");
    for (key, value) in [
        ("100", "Hundred"),
        ("20", "Twenty"),
        ("2", "Two"),
        ("30", "Thirty"),
        ("10", "Ten"),
        ("40", "Forty"),
        ("200", "Two Hundred"),
        ("50", "Fifty"),
        ("60", "Sixty"),
    ] {
        cache.global_lang.insert(key.to_owned(), value.to_owned());
    }
    cache.unsupported = vec!["102".to_owned(), "900".to_owned()];
    let doc = Document::parse(
        r#"<ModOps>
<ModOp GUID="100"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>100</GUID><IconFilename>data/ui/factory.png</IconFilename></Standard>
  <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
  <FactoryBase>
    <FactoryInputs>
      <Item><Product>20</Product></Item>
      <Item><Product>2</Product></Item>
      <Item><Product>900</Product></Item>
      <Item><Product>30</Product></Item>
      <Item><Product>20</Product></Item>
    </FactoryInputs>
    <FactoryOutputs>
      <Item><Product>40</Product></Item>
      <Item><Product>900</Product></Item>
      <Item><Product>40</Product></Item>
    </FactoryOutputs>
  </FactoryBase>
</Values></Asset></ModOp>
<ModOp GUID="10"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>10</GUID></Standard>
  <FactoryBase><FactoryOutputs><Item><Product>40</Product></Item></FactoryOutputs></FactoryBase>
</Values></Asset></ModOp>
<ModOp GUID="102"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>102</GUID></Standard>
  <FactoryBase><FactoryInputs><Item><Product>20</Product></Item></FactoryInputs><FactoryOutputs><Item><Product>40</Product></Item></FactoryOutputs></FactoryBase>
</Values></Asset></ModOp>
<ModOp GUID="200"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>200</GUID><IconFilename></IconFilename></Standard>
  <Product><AssociatedRegion/></Product>
  <Skin><SkinName/><SkinDescription/></Skin>
  <FactoryBase>
    <FactoryInputs><Item><Product>2</Product></Item></FactoryInputs>
    <FactoryOutputs><Item><Product>50</Product></Item></FactoryOutputs>
  </FactoryBase>
</Values><ModTool><ModToolProductionChain/></ModTool></Asset></ModOp>
<ModOp GUID="300"><Asset><Values><Standard><GUID>300</GUID></Standard></Values></Asset></ModOp>
<ModOp GUID="301"><Asset><Template>Product</Template><Values><Standard><GUID> </GUID></Standard></Values></Asset></ModOp>
</ModOps>"#,
    )
    .unwrap();
    let context = IntegrateContext {
        is_mod_tool: false,
        author: "",
        layout: &CacheLayout::from_app_root(root),
    };
    let mut log = BuildLog::default();
    let report = cache.integrate(&doc, &context, &mut log);
    assert_eq!(report.assets_seen, 6);
    assert_eq!(report.assets_integrated, 4);
    assert_eq!(report.assets_without_guid, 1);
    assert_eq!(report.assets_without_template, 1);

    // The template-less asset 300 is not in guids.cache; the empty-GUID asset
    // 301 was skipped.
    assert_eq!(cache.guids_cache, ["100", "10", "102", "200"]);

    let root_prefix = icon_prefix(root);
    assert_eq!(cache.icon_cache.len(), 4);
    assert_eq!(
        cache.icon_cache[0],
        format!("100->{root_prefix}\\modgraphics\\data\\ui\\factory.png")
    );
    // Empty IconFilename -> noicon (not the bare modgraphics directory); the
    // empty ModToolProductionChain adds no icon alias.
    assert_eq!(
        cache.icon_cache[3],
        format!("200->{root_prefix}\\res\\noicon.png")
    );
    assert!(cache.icon_cache.iter().all(|line| !line.starts_with("->")));

    // Empty region and skin values are skipped.
    assert_eq!(cache.regions_cache, ["100->Moderate"]);
    assert!(cache.text_cache.is_empty());

    // All inputs/outputs are read; unsupported 900/102 are filtered; "2" is
    // kept next to "20"; duplicates are removed by exact token.
    assert_eq!(
        cache.in_cache_dict.entries(),
        &[
            ("100".to_owned(), "20;2;30".to_owned()),
            ("200".to_owned(), "2".to_owned()),
        ]
    );
    assert_eq!(
        cache.out_cache_dict.entries(),
        &[
            ("40".to_owned(), "100;10".to_owned()),
            ("50".to_owned(), "200".to_owned()),
        ]
    );
    cache.prepare_save_lines();
    assert_eq!(
        cache.in_cache,
        [
            "100->20;2;30",
            "Hundred braucht Twenty; Two; Thirty",
            "200->2",
            "Two Hundred braucht Two",
        ]
    );
    assert_eq!(
        cache.out_cache,
        [
            "40->100;10",
            "Forty wird produziert von Hundred; Ten",
            "50->200",
            "Fifty wird produziert von Two Hundred",
        ]
    );

    // Re-integrating assets 100, 200 and unsupported 102 replaces the old
    // caches instead of accumulating stale entries.
    let override_doc = Document::parse(
        r#"<ModOps>
<ModOp GUID="100"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>100</GUID><IconFilename>data/ui/new.png</IconFilename></Standard>
  <FactoryBase>
    <FactoryInputs><Item><Product>30</Product></Item></FactoryInputs>
    <FactoryOutputs><Item><Product>60</Product></Item></FactoryOutputs>
  </FactoryBase>
</Values></Asset></ModOp>
<ModOp GUID="200"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>200</GUID></Standard>
  <FactoryBase><FactoryInputs><Item><Product>2</Product></Item></FactoryInputs></FactoryBase>
</Values></Asset></ModOp>
<ModOp GUID="102"><Asset><Template>FactoryBuilding7</Template><Values>
  <Standard><GUID>102</GUID></Standard>
  <FactoryBase><FactoryInputs><Item><Product>20</Product></Item></FactoryInputs><FactoryOutputs><Item><Product>40</Product></Item></FactoryOutputs></FactoryBase>
</Values></Asset></ModOp>
</ModOps>"#,
    )
    .unwrap();
    cache.integrate(&override_doc, &context, &mut log);
    assert_eq!(cache.guids_cache, ["100", "10", "102", "200"]);
    assert_eq!(cache.icon_cache.len(), 4);
    assert_eq!(
        cache.icon_cache[0],
        format!("100->{root_prefix}\\modgraphics\\data\\ui\\new.png")
    );
    assert!(cache.regions_cache.is_empty());
    assert_eq!(
        cache.in_cache_dict.entries(),
        &[
            ("100".to_owned(), "30".to_owned()),
            ("200".to_owned(), "2".to_owned()),
        ]
    );
    // 100 is no longer a producer of 40; 200 no longer produces 50; the new
    // product 60 is appended.
    assert_eq!(
        cache.out_cache_dict.entries(),
        &[
            ("40".to_owned(), "10".to_owned()),
            ("60".to_owned(), "100".to_owned()),
        ]
    );
    cache.prepare_save_lines();
    let expected_in = [
        "100->30",
        "Hundred braucht Thirty",
        "200->2",
        "Two Hundred braucht Two",
    ];
    let expected_out = [
        "40->10",
        "Forty wird produziert von Ten",
        "60->100",
        "Sixty wird produziert von Hundred",
    ];
    assert_eq!(cache.in_cache, expected_in);
    assert_eq!(cache.out_cache, expected_out);
    // prepare_save_lines rebuilds instead of appending duplicate lines.
    cache.prepare_save_lines();
    assert_eq!(cache.in_cache, expected_in);
    assert_eq!(cache.out_cache, expected_out);
    assert_eq!(cache.in_cache.len(), 4);
    assert_eq!(cache.out_cache.len(), 4);
}
