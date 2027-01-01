use super::*;

// ---------------------------------------------------------------------------
// Real retail assets
// ---------------------------------------------------------------------------

fn read_shipped_region_docs(app: &Path) -> ([Document; 4], Document) {
    let dir = app.join("EditorFiles").join("Fertility");
    let mut by_prefix = BTreeMap::new();
    for entry in fs::read_dir(&dir).expect("read Fertility dir") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name().to_string_lossy().into_owned();
        let prefix = name.split(' ').next().unwrap_or("").to_owned();
        by_prefix.insert(prefix, entry.path());
    }
    let load = |prefix: &str| -> Document {
        let path = by_prefix.get(prefix).unwrap_or_else(|| {
            panic!(
                "missing shipped fertility file {prefix} in {}",
                dir.display()
            )
        });
        Document::parse_bytes(&fs::read(path).expect("read fertility file"))
            .expect("parse fertility")
    };
    let docs = [
        load("5000000"),
        load("5000001"),
        load("160001"),
        load("114327"),
    ];
    let farm_fix = load("000000");
    (docs, farm_fix)
}

#[test]
fn real_shipped_fertility_sources_update_save_and_restore() {
    let Some(app) = real_app_dir() else {
        eprintln!("skipping shipped fertility test: ModTool_5.5/ModTool not present");
        return;
    };
    let dir = app.join("EditorFiles").join("Fertility");
    let (mut docs, shipped_fix) = read_shipped_region_docs(&app);
    let ordered: Vec<_> = docs.iter().map(list_after_save).collect();

    let names = real_names();
    let checks = fert_update(&docs, Some(&shipped_fix)).expect("fert_update shipped");
    // Expected masks derived independently from EditorFiles/Fertility:
    // Moderate: 1010569,1010571,1010572,1010570,1010581,120017,120013
    for row in [0usize, 1, 2, 3, 9, 22, 27] {
        assert_eq!(
            checks.get(0, row),
            FertilityCheck::Checked,
            "moderate row {row}"
        );
    }
    assert_eq!(checks.get(0, 14), FertilityCheck::Unchecked);
    // Colony01: 1010573..1010577,120038,120039,120040,120018 (6250/6251 ignored)
    for row in [4usize, 5, 6, 7, 8, 23, 24, 25, 26] {
        assert_eq!(
            checks.get(1, row),
            FertilityCheck::Checked,
            "colony row {row}"
        );
    }
    // Arctic: 1010581,112858,112859,112860,114236,115264
    for row in [9usize, 10, 11, 12, 13, 20] {
        assert_eq!(
            checks.get(2, row),
            FertilityCheck::Checked,
            "arctic row {row}"
        );
    }
    // Africa: six field fertilities are irrigation (shipped FarmFix has 1/1),
    // 118727 (row 21) has no farm field and is plain Checked.
    for row in [14usize, 15, 16, 17, 18, 19] {
        assert_eq!(
            checks.get(3, row),
            FertilityCheck::Irrigation,
            "africa row {row}"
        );
    }
    assert_eq!(checks.get(3, 21), FertilityCheck::Checked);
    let counts: [usize; 4] = std::array::from_fn(|tab| {
        (0..28)
            .filter(|row| checks.get(tab, *row) != FertilityCheck::Unchecked)
            .count()
    });
    assert_eq!(counts, [7, 9, 6, 7]);

    let outcome = fert_save(&checks, &mut docs, &names).expect("fert_save shipped");
    assert_eq!(outcome.patched_regions, 4);
    for (doc, ordered) in docs.iter().zip(&ordered) {
        assert_eq!(&allowed_list(doc), ordered);
    }
    // Region strings for the 21 editable farm fields match the shipped
    // FarmFix exactly.
    let expected_regions = [
        "Moderate",
        "Moderate",
        "Moderate",
        "Moderate",
        "Colony01",
        "Colony01",
        "Colony01",
        "Colony01",
        "Colony01",
        "Moderate;Arctic",
        "Arctic",
        "Arctic",
        "Arctic",
        "Arctic",
        "Africa",
        "Africa",
        "Africa",
        "Africa",
        "Africa",
        "Africa",
        "Arctic",
        "Africa",
        "Moderate",
        "Colony01",
        "Colony01",
        "Colony01",
        "Colony01",
        "Moderate",
    ];
    for (row, region) in expected_regions.iter().enumerate() {
        assert_eq!(&outcome.region_strings[row], region, "row {row}");
    }
    assert!(outcome.irrigation[14]);
    assert!(outcome.irrigation[19]);
    assert!(outcome.irrigation[15]);
    assert!(!outcome.irrigation[0]);
    assert!(!outcome.irrigation[21]);
    // Farm-fix ModOps are semantically identical to the shipped file
    // (comments added by 58099 are ignored by the signature).
    let generated_fix = farm_fix_signature(&parse(&outcome.farm_fix));
    assert!(
        generated_fix
            .iter()
            .filter(|entry| entry.1 == "replace")
            .all(|entry| {
                entry.3
                    == vec![(
                        "AssociatedRegions".to_owned(),
                        "Moderate;Colony01;Africa;Arctic".to_owned(),
                    )]
            })
    );
    assert_eq!(
        normalize_farm_fix_regions(generated_fix),
        normalize_farm_fix_regions(farm_fix_signature(&shipped_fix)),
        "generated farm-fix must match shipped 000000 [FarmFix].xml apart from the \
         current-code AssociatedRegions constant"
    );
    let fix_text = &outcome.farm_fix;
    assert!(fix_text.contains("<!-- Linen Field -->"));
    assert!(fix_text.contains("<BoostedByIrrigation>1</BoostedByIrrigation>"));

    // Modified selection on fresh copies: edits reach the right regions.
    let (mut docs, _) = read_shipped_region_docs(&app);
    let mut changed_checks = checks.clone();
    changed_checks.set(0, 0, FertilityCheck::Unchecked); // potato off in Moderate
    changed_checks.set(0, 14, FertilityCheck::Checked); // flax on in Moderate
    changed_checks.set(3, 14, FertilityCheck::Checked); // flax plain in Africa
    changed_checks.set(3, 21, FertilityCheck::Unchecked); // seafood off in Africa
    let outcome = fert_save(&changed_checks, &mut docs, &names).expect("fert_save changed");
    let moderate: Vec<String> = allowed_list(&docs[0]);
    assert_eq!(
        moderate,
        vec![
            "1010570", "1010571", "1010572", "1010581", "114343", "120013", "120017"
        ]
    );
    assert_eq!(
        allowed_list(&docs[1]),
        vec![
            "1010573", "1010574", "1010575", "1010576", "1010577", "120018", "120038", "120039",
            "120040",
        ],
        "Colony01 (shipped EditorFiles copy has no 6250/6251)"
    );
    assert_eq!(
        allowed_list(&docs[2]),
        vec!["1010581", "112858", "112859", "112860", "114236", "115264"]
    );
    assert_eq!(
        allowed_list(&docs[3]),
        vec!["114343", "114345", "114347", "114348", "114349", "114352"]
    );
    // 1010273 loses its region string (no region allows potato anymore) and
    // is omitted from the farm-fix; 114490 stays (Moderate;Africa) with 0/0.
    assert_eq!(outcome.region_strings[0], "");
    assert_eq!(outcome.region_strings[14], "Moderate;Africa");
    assert!(!outcome.irrigation[14]);
    let signature = farm_fix_signature(&parse(&outcome.farm_fix));
    assert!(!signature.iter().any(|entry| entry.0 == "1010273"));
    let flax_index = signature
        .iter()
        .position(|entry| entry.0 == "114490")
        .unwrap();
    assert_eq!(
        signature[flax_index + 3].3,
        vec![
            ("BoostedByIrrigation".to_owned(), "0".to_owned()),
            ("RequiresIrrigation".to_owned(), "0".to_owned()),
        ]
    );
    assert_eq!(
        signature
            .iter()
            .filter(|entry| entry.1 == "replace")
            .count(),
        20,
        "one field no longer has any region"
    );

    // FERTRESTORE: copy the pristine directory, mutate, restore.
    let temp = tempfile::TempDir::new().unwrap();
    let work = temp.path().join("Fertility");
    fert_restore(&dir, &work, Path::new("")).expect("fert_restore");
    for entry in fs::read_dir(&dir).unwrap() {
        let entry = entry.unwrap();
        let target = work.join(entry.file_name());
        assert_eq!(fs::read(entry.path()).unwrap(), fs::read(&target).unwrap());
    }
    let victim = fs::read_dir(&work)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("5000000")
        })
        .expect("region file copied");
    fs::write(&victim, b"corrupted").unwrap();
    fert_restore(&dir, &work, Path::new("")).expect("fert_restore again");
    for entry in fs::read_dir(&dir).unwrap() {
        let entry = entry.unwrap();
        assert_eq!(
            fs::read(entry.path()).unwrap(),
            fs::read(work.join(entry.file_name())).unwrap()
        );
    }
}

/// The files that ModTool brings along are older than herbs and orchids.
#[test]
fn restored_fertilities_know_the_last_dlc() {
    let (Some(app), Some(assets)) = (real_app_dir(), find_retail_assets()) else {
        eprintln!("skipping: no game data");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let work = work.path().join("Fertility");
    fert_restore(&app.join("EditorFiles/Fertility"), &work, &assets).unwrap();
    let text = fs::read_to_string(work.join("5000001 [Die Neue Welt].xml")).unwrap();
    for fertility in ["120040", "6250", "6251"] {
        assert!(text.contains(&format!("<Fertility>{fertility}<")), "{text}");
    }
}

#[test]
fn real_retail_region_assets_feed_fertility_matrix() {
    let Some(corpus) = retail() else {
        eprintln!("skipping retail region test: no retail assets.xml under target/");
        return;
    };
    let Some(app) = real_app_dir() else {
        eprintln!("skipping retail region test: no ModTool_5.5/ModTool data");
        return;
    };
    let mut docs = Vec::new();
    for guid in ["5000000", "5000001", "160001", "114327"] {
        let (template, xml) = block_with_guid(corpus, guid)
            .unwrap_or_else(|| panic!("region asset {guid} missing from retail corpus"));
        assert_eq!(template, "Region");
        let doc = Document::parse(xml).unwrap();
        assert_eq!(doc.to_string(), xml);
        docs.push(doc);
    }
    let ordered: Vec<_> = docs.iter().map(list_after_save).collect();
    let (_, shipped_fix) = read_shipped_region_docs(&app);
    let checks = fert_update(&docs, Some(&shipped_fix)).expect("update from live Region assets");
    let counts: [usize; 4] = std::array::from_fn(|tab| {
        (0..FERTILITY_ROWS)
            .filter(|row| checks.get(tab, *row) != FertilityCheck::Unchecked)
            .count()
    });
    assert_eq!(counts, [7, 11, 6, 7]);
    assert_eq!(checks.get(3, 14), FertilityCheck::Irrigation);
    let names = real_names();
    let outcome = fert_save(&checks, &mut docs, &names).expect("save live Region assets");
    for (doc, ordered) in docs.iter().zip(&ordered) {
        assert_eq!(&allowed_list(doc), ordered);
    }
    // The shipped files are older than herbs and orchids.
    let (newer, known): (Vec<_>, Vec<_>) =
        normalize_farm_fix_regions(farm_fix_signature(&parse(&outcome.farm_fix)))
            .into_iter()
            .partition(|modop| ["5464", "5815"].contains(&modop.0.as_str()));
    assert_eq!(newer.len(), 8);
    assert_eq!(
        known,
        normalize_farm_fix_regions(farm_fix_signature(&shipped_fix)),
        "live Region assets produce the same farm-fix as shipped fertility files"
    );
}

#[test]
fn real_farm_field_clone_and_asset_insert_from_retail() {
    let Some(corpus) = retail() else {
        eprintln!("skipping retail farm-field clone test: no retail assets.xml under target/");
        return;
    };
    let (template, xml) = block_with_guid(corpus, "1010273").expect("1010273 field present");
    assert_eq!(template, "Farmfield");
    let wrapper = format!(
        "<ModOps><ModOp GUID=\"1010273\" Type=\"replace\" Path=\"/\">{xml}</ModOp></ModOps>"
    );
    let regions = RegionSet {
        moderate: true,
        ..RegionSet::new()
    };
    let clone = clone_farm_field_wrapper(
        wrapper.as_bytes(),
        "1400000600",
        "Potato Clone Field",
        regions,
    )
    .expect("clone retail farm field");
    assert_eq!(clone.old_guid, "1010273");
    assert_eq!(clone.new_guid, "1400000600");
    assert_eq!(clone.mod_folder, "field_potato_clone_field");
    let doc = Document::parse_bytes(&clone.xml).unwrap();
    assert!(doc.is_well_formed());
    let root = doc.root_element().unwrap();
    assert_eq!(doc.name(root), Some("ModOps"));
    let modop = doc.child(root, "ModOp").unwrap();
    assert_eq!(attr(&doc, modop, "Type").as_deref(), Some("addNextSibling"));
    assert_eq!(attr(&doc, modop, "GUID").as_deref(), Some("130248"));
    assert_eq!(attr(&doc, modop, "Path"), None);
    let asset = first_asset(&doc).unwrap();
    assert_eq!(
        path_text(&doc, asset, &["Values", "Standard", "GUID"]).as_deref(),
        Some("1400000600")
    );
    assert!(
        doc.find_path(asset, &["Values", "Standard", "ID"])
            .is_none()
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Locked", "DefaultLockedState"]).as_deref(),
        Some("0")
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate;Colony01;Africa;Arctic")
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "ModuleIrrigation", "RequiresIrrigation"]
        )
        .as_deref(),
        Some("0")
    );
    // Retail fields survive: six cost items, ten model variations, ... .
    assert_eq!(
        doc.find_path(asset, &["Values", "Cost", "Costs"])
            .map(|costs| item_children(&doc, costs, "Item").len()),
        Some(6)
    );
    assert_eq!(
        doc.find_path(asset, &["Values", "Object", "Variations"])
            .map(|variations| item_children(&doc, variations, "Item").len()),
        Some(10)
    );
    assert_eq!(
        path_text(
            &doc,
            asset,
            &["Values", "AmbientMoodProvider", "AmbientMood"]
        )
        .as_deref(),
        Some("PotatoField")
    );

    // Africa current region: the RequiresIrrigation patch is skipped.
    let clone_africa = clone_farm_field_wrapper(
        wrapper.as_bytes(),
        "1400000601",
        "Potato Africa",
        RegionSet {
            africa: true,
            ..RegionSet::new()
        },
    )
    .expect("clone africa");
    let doc = Document::parse_bytes(&clone_africa.xml).unwrap();
    let asset = first_asset(&doc).unwrap();
    assert!(
        doc.find_path(asset, &["Values", "ModuleIrrigation", "RequiresIrrigation"])
            .is_none()
    );
    assert_eq!(
        path_text(&doc, asset, &["Values", "Building", "AssociatedRegions"]).as_deref(),
        Some("Moderate;Colony01;Africa;Arctic")
    );
}

#[test]
fn region_dictionary_cache_translation_and_get_region_lookup() {
    // regions.cache parsing (44356–44365): GUID->REGIONS, first duplicate wins.
    let mut regions = RegionDictionary::from_cache_text(
        "1010017->Moderate;Colony01\n\
         bad line without arrow\n\
         1010017->Arctic\n\
         0->Moderate\n\
         \n",
    );
    assert_eq!(regions.len(), 2);
    assert_eq!(regions.get("1010017"), Some("Moderate;Colony01"));

    // DICTREPLACE / UPDATEREGIONSDICT: Int(id) > 0 inserts/replaces, otherwise removes.
    assert!(regions.set("1010343", "Moderate"));
    assert!(regions.set("1010343", "Arctic;Africa"));
    assert_eq!(regions.get("1010343"), Some("Arctic;Africa"));
    assert!(!regions.set("0", "Moderate"));
    assert!(!regions.contains("0"), "zero GUID removes existing entry");
    assert!(!regions.set("not-a-guid", "Moderate"));
    assert!(!regions.contains("not-a-guid"));
    assert_eq!(regions.remove("1010343"), Some("Arctic;Africa".to_owned()));
    assert_eq!(regions.len(), 1);

    // GETREGION_INTERNAL raw / translated (47290–47305).
    assert_eq!(
        get_region_internal(&regions, "1010017", false, None),
        "Moderate;Colony01"
    );
    assert_eq!(
        get_region_internal(&regions, "1010017", true, None),
        "Moderate, Colony01"
    );
    assert_eq!(get_region_internal(&regions, "missing", true, None), "");
    let temp = tempfile::TempDir::new().unwrap();
    let trans_path = temp.path().join("trans_ger.xml");
    fs::write(
        &trans_path,
        "<Translations>\
         <Item><gui>Moderate</gui><trans>Alte Welt</trans></Item>\
         <Item><gui>Colony01</gui><trans>Neue Welt</trans></Item>\
         <Item><gui>Arctic</gui><trans>Arktis</trans></Item>\
         <Item><gui>Africa</gui><trans>Enbesa</trans></Item>\
         </Translations>",
    )
    .unwrap();
    let gui = GuiTranslations::load(&trans_path).unwrap();
    assert_eq!(
        get_region_internal(&regions, "1010017", true, Some(&gui)),
        "Alte Welt, Neue Welt"
    );

    // GETREGION (47265–47273): resolves _tAll wrappers (FILENAMEWILD subset).
    let t_all = temp.path().join("EditorFiles/_tAll");
    fs::create_dir_all(&t_all).unwrap();
    let wrapper = t_all.join("1010017 [Kartoffel].xml");
    let mod_wrapper = t_all.join("1010017 [Kartoffel_MOD].xml");
    fs::write(&wrapper, "<ModOps/>").unwrap();
    fs::write(&mod_wrapper, "<ModOps/>").unwrap();
    assert_eq!(
        filename_wild(&format!("{}\\1010017", t_all.display()), &t_all, false),
        Some(wrapper.clone())
    );
    assert_eq!(
        filename_wild(&format!("{}\\1010017", t_all.display()), &t_all, true),
        Some(mod_wrapper.clone())
    );
    // Numeric GUID resolved through _tAll, dictionary keyed by GUID (the
    // legacy passed the path to the GUID-keyed dictionary and always missed).
    let mut by_guid = RegionDictionary::new();
    by_guid.set("1010017", "Moderate;Colony01");
    assert_eq!(
        get_region(&by_guid, "1010017", false, None, &t_all, false),
        "Moderate;Colony01"
    );
    assert_eq!(
        get_region(
            &by_guid,
            "1010017 [Kartoffel].xml",
            true,
            Some(&gui),
            &t_all,
            false
        ),
        "Alte Welt, Neue Welt"
    );
    // Path-keyed dictionary: prefer_mods switches to the _MOD wrapper.
    let mut cache = String::new();
    cache.push_str(&format!("{}->Moderate\n", wrapper.display()));
    cache.push_str(&format!("{}->Arktis\n", mod_wrapper.display()));
    let by_path = RegionDictionary::from_cache_text(&cache);
    assert_eq!(
        get_region(&by_path, "1010017", false, None, &t_all, false),
        "Moderate"
    );
    assert_eq!(
        get_region(&by_path, "1010017", false, None, &t_all, true),
        "Arktis"
    );
    // Non-numeric direct file path input resolves the file itself.
    assert_eq!(
        get_region(
            &by_path,
            wrapper.to_string_lossy().as_ref(),
            false,
            None,
            &t_all,
            false
        ),
        "Moderate"
    );
    // Missing wrapper still falls back to the GUID key; unknown id is "".
    let no_t_all = temp.path().join("missing_t_all");
    assert_eq!(
        get_region(&by_guid, "1010017", false, None, &no_t_all, false),
        "Moderate;Colony01"
    );
    assert_eq!(
        get_region(&by_guid, "999999", false, None, &t_all, false),
        ""
    );
    // A number is the whole number: 101001 is not the start of 1010017 (47268 looks for
    // `101001*` and took the potato's file).
    assert_eq!(
        get_region(&by_guid, "101001", false, None, &t_all, false),
        ""
    );
}

#[test]
fn get_region_num_returns_the_highest_checked_region() {
    let set = |moderate, colony01, arctic, africa| RegionSet {
        moderate,
        colony01,
        arctic,
        africa,
    };
    assert_eq!(get_region_num(RegionSet::new()), 0);
    let cases = [
        (set(true, false, false, false), 1),
        (set(false, true, false, false), 2),
        // Legacy overwrote $REGION, so the highest checked index wins.
        (set(true, true, false, false), 2),
        (set(false, false, true, false), 3),
        (set(true, false, true, false), 3),
        (set(false, false, false, true), 4),
        (set(true, true, true, false), 3),
        (set(true, true, true, true), 4),
    ];
    for (regions, number) in cases {
        assert_eq!(get_region_num(regions), number, "{regions:?}");
    }
}

#[test]
fn get_max_res_reads_population_files_and_rejects_traversal() {
    let temp = tempfile::TempDir::new().unwrap();
    let population = temp.path().join("Population");
    fs::create_dir_all(&population).unwrap();
    fs::write(
        population.join(RESIDENT_POPULATION_FILES[0]),
        "<ModOps><ModOp GUID=\"1\" Type=\"replace\" Path=\"/\">\
         <ResidentMax>250</ResidentMax></ModOp></ModOps>",
    )
    .unwrap();
    fs::write(
        population.join(RESIDENT_POPULATION_FILES[12]),
        "<ModOps><ModOp><ResidentMax>300</ResidentMax></ModOp></ModOps>",
    )
    .unwrap();
    fs::write(
        temp.path().join("outside.xml"),
        "<ModOp><ResidentMax>999</ResidentMax></ModOp>",
    )
    .unwrap();

    assert_eq!(get_max_res_for_population(&population, 0), 250);
    assert_eq!(get_max_res_for_population(&population, 12), 300);
    assert_eq!(get_max_res_for_population(&population, 1), 0); // missing file
    assert_eq!(get_max_res_for_population(&population, 99), 0); // out of range
    assert_eq!(get_max_res(&population, "../../outside.xml"), 0);
    assert_eq!(get_max_res(&population, "sub/file.xml"), 0);
    assert_eq!(get_max_res(&population, ""), 0);
    assert_eq!(get_max_res(&population, "  "), 0);
    assert_eq!(
        get_max_res_xml("<ModOps><ModOp><ResidentMax> 42 </ResidentMax></ModOp></ModOps>"),
        42
    );
    assert_eq!(
        get_max_res_xml(
            "<ModOps><ModOp><ResidentMax>7</ResidentMax></ModOp>\
             <ModOp><ResidentMax>9</ResidentMax></ModOp></ModOps>"
        ),
        7
    );
    assert_eq!(
        get_max_res_xml("<ModOp><ResidentMax>5</ResidentMax></ModOp>"),
        5
    );
    assert_eq!(
        get_max_res_xml("<ModOps><ModOp><Other>1</Other></ModOp></ModOps>"),
        0
    );
    assert_eq!(
        get_max_res_xml("<ModOps><ModOp><ResidentMax>abc</ResidentMax></ModOp></ModOps>"),
        0
    );
    assert_eq!(get_max_res_xml("not xml at all"), 0);
    assert_eq!(get_max_res_xml(""), 0);
}

#[test]
fn max_res_keeps_file_and_xml_errors_apart() {
    let temp = tempfile::TempDir::new().unwrap();
    let population = temp.path().join("Population");
    fs::create_dir_all(&population).unwrap();
    let write = |name: &str, text: &str| fs::write(population.join(name), text).unwrap();
    write(
        "1 [Good].xml",
        "<ModOps><ModOp><ResidentMax>12</ResidentMax></ModOp></ModOps>",
    );
    write("2 [Broken].xml", "not xml");
    write(
        "3 [NoMax].xml",
        "<ModOps><ModOp><Other>1</Other></ModOp></ModOps>",
    );
    write(
        "4 [Word].xml",
        "<ModOps><ModOp><ResidentMax>abc</ResidentMax></ModOp></ModOps>",
    );
    assert_eq!(try_get_max_res(&population, "1 [Good].xml"), Ok(12));
    // A non-numeric value counts as AutoIt Int() 0, not as a missing value.
    assert_eq!(try_get_max_res(&population, "4 [Word].xml"), Ok(0));

    let missing = try_get_max_res(&population, "5 [Missing].xml").unwrap_err();
    assert!(
        matches!(&missing, MaxResError::File { path, .. } if path.ends_with("5 [Missing].xml"))
    );
    assert!(missing.notice().starts_with("File error\n"));
    assert!(missing.notice().contains("5 [Missing].xml"));

    let broken = try_get_max_res(&population, "2 [Broken].xml").unwrap_err();
    assert!(matches!(&broken, MaxResError::Xml { path, .. } if path.ends_with("2 [Broken].xml")));
    assert!(broken.notice().starts_with("XML File error\n"));
    assert!(broken.notice().contains("2 [Broken].xml"));

    let no_max = try_get_max_res(&population, "3 [NoMax].xml").unwrap_err();
    assert!(matches!(&no_max, MaxResError::Xml { .. }));
    assert!(no_max.notice().contains("ResidentMax"));

    assert_eq!(get_max_res(&population, "5 [Missing].xml"), 0);
    assert_eq!(get_max_res(&population, "2 [Broken].xml"), 0);
    assert_eq!(get_max_res(&population, "3 [NoMax].xml"), 0);
    assert_eq!(get_max_res(&population, "../outside.xml"), 0);
    let traversal = try_get_max_res(&population, "../outside.xml").unwrap_err();
    assert!(matches!(traversal, MaxResError::File { .. }));
}
