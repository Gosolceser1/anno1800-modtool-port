use super::*;

// ---------------------------------------------------------------------------
// Session names, layouts, flags, alien sessions
// ---------------------------------------------------------------------------

#[test]
fn new_session_fill_lists_layouts_in_windows_order() {
    let temp = tempfile::tempdir().expect("tempdir");
    let layout = WorldMapLayout::new(temp.path().join("game"), temp.path());
    let dir = layout
        .res_sessions_dir()
        .join(SessionRegion::Moderate.dir_name());
    fs::create_dir_all(&dir).unwrap();
    for name in ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"] {
        fs::write(dir.join(format!("{name}.a7tinfo")), b"").unwrap();
    }
    fs::write(dir.join("Moderate.a7tinfo"), b"").unwrap();
    assert_eq!(
        new_session_fill(&layout, SessionRegion::Moderate).expect("layouts"),
        ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"]
    );
}

#[test]
fn session_names_layouts_and_dialog_follow_getsessionname() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping session-name test: bundled res/Sessions not present");
        return;
    };
    assert_eq!(
        new_session_fill(&layout, SessionRegion::Moderate).expect("moderate"),
        vec![
            "Bermudas".to_owned(),
            "Caligula".to_owned(),
            "Lucious Glory".to_owned(),
            "Pogo's Paradise".to_owned(),
            "Trelawny Reloaded".to_owned()
        ]
    );
    assert_eq!(
        new_session_fill(&layout, SessionRegion::Arctic).expect("arctic"),
        vec![
            "Cap Nord".to_owned(),
            "Coldtown".to_owned(),
            "Drönland".to_owned(),
            "Packeis".to_owned()
        ]
    );
    assert_eq!(
        new_session_fill(&layout, SessionRegion::Colony01).expect("colony"),
        vec![
            "Cuba Libre".to_owned(),
            "Esperanzo".to_owned(),
            "Guacamola".to_owned(),
            "Jara".to_owned(),
            "Naxico".to_owned()
        ]
    );
    assert_eq!(
        new_session_fill(&layout, SessionRegion::Africa).expect("africa"),
        vec![
            "Aghuna".to_owned(),
            "Am-Kadena".to_owned(),
            "Moroh".to_owned(),
            "Simbaka".to_owned(),
            "Sorajo".to_owned()
        ]
    );
    // A missing region directory yields an empty list.
    let empty_app = tempfile::tempdir().expect("tempdir");
    let empty_layout = WorldMapLayout::new(empty_app.path().join("game"), empty_app.path());
    assert!(
        new_session_fill(&empty_layout, SessionRegion::Moderate)
            .expect("empty")
            .is_empty()
    );

    let default_preview =
        layout_preview(&layout, SessionRegion::Moderate, None).expect("default preview");
    assert!(default_preview.a7t.ends_with("Moderate/Moderate.a7t"));
    assert!(default_preview.a7te.ends_with("Moderate/Moderate.a7te"));
    assert!(
        default_preview
            .a7tinfo
            .ends_with("Moderate/Moderate.a7tinfo")
    );
    assert!(default_preview.png.ends_with("Moderate/Moderate.png"));
    assert!(default_preview.a7t.is_file());
    let bermudas =
        layout_preview(&layout, SessionRegion::Moderate, Some("Bermudas")).expect("bermudas");
    assert!(bermudas.a7t.ends_with("Moderate/Bermudas.a7t"));
    assert!(bermudas.a7tinfo.is_file());
    assert!(matches!(
        layout_preview(&layout, SessionRegion::Moderate, Some("../Moderate")),
        Err(WorldMapError::Invalid(_))
    ));

    let catalog = SessionNameCatalog::load(&layout);
    assert_eq!(
        catalog.names.first().map(String::as_str),
        Some("Pogobuckel's Paradise")
    );
    assert!(
        catalog.names.len() > 200,
        "names.txt supplies the random-name pool"
    );
    assert!(catalog.names.contains(&"Mumbo Jimbo".to_owned()));
    // random_session_name avoids existing names and is deterministic.
    let chosen = random_session_name(&["A".to_owned(), "B".to_owned()], &["A".to_owned()], 77);
    assert_eq!(chosen, "B");
    assert_eq!(
        random_session_name(&["A".to_owned()], &["A".to_owned()], 1),
        ""
    );
    let first = random_session_name(&catalog.names, &[], 42);
    let second = random_session_name(&catalog.names, &[], 42);
    assert_eq!(first, second);
    assert!(!first.is_empty());
    // Excluding every name but one forces that name (tiny pool for determinism).
    assert_eq!(
        random_session_name(
            &["Alpha".to_owned(), "Beta".to_owned(), "Gamma".to_owned()],
            &["Alpha".to_owned(), "Gamma".to_owned()],
            9
        ),
        "Beta"
    );

    let existing_names = vec!["Old World".to_owned()];
    let mut dialog = NewSessionDialog::new(
        &layout,
        &catalog,
        "New session name:",
        "",
        SessionRegion::Moderate,
        &existing_names,
        1234,
    )
    .expect("dialog");
    assert!(!dialog.name.is_empty());
    assert_eq!(dialog.keyboard_shortcut, "Keypad 7");
    assert_eq!(dialog.traders, [false; 6]);
    assert_eq!(dialog.layouts.len(), 5);
    let preview = dialog
        .choose_layout(&layout, "Bermudas")
        .expect("choose layout");
    assert_eq!(dialog.name, "Bermudas");
    assert_eq!(dialog.selected_layout.as_deref(), Some("Bermudas"));
    assert!(preview.a7t.ends_with("Moderate/Bermudas.a7t"));
    assert!(matches!(
        dialog.choose_layout(&layout, "moderate"),
        Err(WorldMapError::Invalid(_))
    ));
    dialog
        .set_region(&layout, SessionRegion::Arctic)
        .expect("region");
    assert_eq!(dialog.layouts.len(), 4);
    assert!(dialog.selected_layout.is_none());
    dialog.traders[0] = true;
    dialog.traders[5] = true;
    dialog.keyboard_shortcut = "Keypad 9".to_owned();
    let selection = dialog.selection();
    assert_eq!(selection.region, SessionRegion::Arctic);
    assert_eq!(selection.traders, [true, false, false, false, false, true]);
    assert_eq!(selection.keyboard_shortcut, "Keypad 9");
    assert_eq!(selection.layout, None);
    dialog.randomize(&catalog, &[dialog.name.clone()], 5);
    assert_ne!(dialog.name, "");
    assert!(dialog.validate_name().is_ok());

    // SessionRegion mapping (including the Enbesa template fix).
    assert_eq!(SessionRegion::Moderate.template_name(), "SessionModerate");
    assert_eq!(
        SessionRegion::Colony01.template_name(),
        "SessionSouthAmerica"
    );
    assert_eq!(SessionRegion::Arctic.template_name(), "SessionArctic");
    assert_eq!(
        SessionRegion::Africa.template_name(),
        "SessionSouthAmerica",
        "retail Enbesa session 112132 uses SessionSouthAmerica, not SessionModerate"
    );
    assert_eq!(SessionRegion::Africa.region_asset_guid(), Some("114327"));
    assert_eq!(SessionRegion::Arctic.region_asset_guid(), Some("160001"));
    assert_eq!(SessionRegion::Moderate.region_asset_guid(), None);
    assert_eq!(
        SessionRegion::Africa.world_map_asset(),
        "data/graphics/ui/3d_objects/world_map/clickable_africa_01.cfg"
    );
    assert_eq!(
        SessionRegion::parse("Colony01"),
        Some(SessionRegion::Colony01)
    );
    assert_eq!(SessionRegion::parse("nonsense"), None);
    assert_eq!(SessionRegion::from_index(3), Some(SessionRegion::Africa));
    assert_eq!(SessionRegion::from_index(4), None);
    assert_eq!(SessionRegion::ALL.len(), 4);
    // Trader table used for FixedPreplacedParticipants.
    assert_eq!(SESSION_TRADERS.len(), 6);
    assert_eq!(SESSION_TRADERS[0].id, "Third_party_02_Blake");
    assert_eq!(SESSION_TRADERS[2].id, "Third_party_08_Kahina");
}

#[test]
fn flags_and_regions_of_sessions() {
    assert_eq!(flag_icon_for_region("Moderate"), "flag_moderate.bmp");
    assert_eq!(flag_icon_for_region("olony"), "flag.bmp");
    assert_eq!(flag_icon_for_session("180023", None), "flag_moderate.bmp");
    assert_eq!(flag_icon_for_session("110934", None), "flag_moderate.bmp");
    assert_eq!(flag_icon_for_session("180045", None), "flag_arctic.bmp");
    assert_eq!(flag_icon_for_session("180025", None), "flag_colony01.bmp");
    assert_eq!(flag_icon_for_session("112132", None), "flag_africa.bmp");
    assert_eq!(flag_icon_for_session("1999807000", None), "flag.bmp");
    // A region from GETSESSIONREGION wins over the base-session fallback.
    assert_eq!(
        flag_icon_for_session("180023", Some("Arctic")),
        "flag_arctic.bmp"
    );
    assert_eq!(
        flag_icon_for_session("1999807000", Some("Moderate")),
        "flag_moderate.bmp"
    );
    assert_eq!(BASE_SESSION_REGIONS.len(), 5);

    // GETSESSIONREGION on a synthetic asset: session -> MapTemplate -> region.
    let asset = Document::parse(
        r#"<ModOps>
          <ModOp Type="addNextSibling" GUID="180014"><Asset><Template>SessionModerate</Template><Values>
            <Standard><GUID>1999807000</GUID></Standard>
            <Session><MapTemplate>1999807001</MapTemplate></Session>
          </Values></Asset></ModOp>
          <ModOp Type="addNextSibling" GUID="110933"><Asset><Template>MapTemplate</Template><Values>
            <Standard><GUID>1999807001</GUID></Standard>
            <MapTemplate><TemplateRegion>Arctic</TemplateRegion></MapTemplate>
          </Values></Asset></ModOp>
        </ModOps>"#,
    )
    .expect("asset");
    assert_eq!(
        get_session_region(&asset, "1999807000").expect("region"),
        Some("Arctic".to_owned())
    );
    assert_eq!(get_session_region(&asset, "180023").expect("base"), None);
    assert!(matches!(
        get_session_region(&asset, "not-a-guid"),
        Err(WorldMapError::Invalid(_))
    ));
}

#[test]
fn alien_session_detection_and_disable_rename_only_mods_with_session_maps() {
    let temp = tempfile::tempdir().expect("tempdir");
    let game = temp.path().join("game");
    let app = temp.path().join("app");
    fs::create_dir_all(app.join("res/Sessions")).expect("app dirs");
    let layout = WorldMapLayout::new(&game, &app);
    let mods = layout.mods_dir();
    fs::create_dir_all(&mods).expect("mods");
    let fc_rel = Path::new("data/graphics/ui/3d_objects/world_map/world_map_01.fc");
    for name in [
        "[Sessions] ModTool",
        "OtherSession",
        "NoMaps",
        "-Disabled",
        ".hidden",
    ] {
        let dir = mods.join(name);
        fs::create_dir_all(dir.join("data/graphics/ui/3d_objects/world_map")).expect("fc dir");
        fs::write(dir.join(fc_rel), b"<DummyRoot></DummyRoot>").expect("fc");
    }
    fs::write(mods.join("ordinary.txt"), b"not a folder").expect("file");
    fs::create_dir_all(mods.join("OtherSession/data/sessions/maps/other")).expect("maps");
    fs::write(
        mods.join("OtherSession/data/sessions/maps/other/other.a7t"),
        b"a7t",
    )
    .expect("a7t");
    fs::create_dir_all(mods.join("NoMaps/data/sessions/maps/empty")).expect("empty maps");

    let found = find_alien_sessions(&layout).expect("find");
    assert_eq!(found, vec!["NoMaps".to_owned(), "OtherSession".to_owned()]);

    // Existing target makes the disabler pick the next free `-name.NNNN`.
    fs::create_dir_all(mods.join("-OtherSession")).expect("existing disabled");
    let report = disable_alien_sessions(&layout, &found).expect("disable");
    assert_eq!(
        report.moved,
        vec![("OtherSession".to_owned(), "-OtherSession.0001".to_owned())]
    );
    assert_eq!(
        report.skipped_without_session_maps,
        vec!["NoMaps".to_owned()]
    );
    assert!(mods.join("-OtherSession.0001").is_dir());
    assert!(!mods.join("OtherSession").exists());
    // NoMaps still present because it has no session maps.
    assert!(mods.join("NoMaps").is_dir());
    // The sessions mod itself, disabled/hidden folders and plain files are
    // never listed.
    // NoMaps stays enabled because it has no session maps to disable.
    assert_eq!(
        find_alien_sessions(&layout).expect("find again"),
        vec!["NoMaps".to_owned()]
    );
    assert!(matches!(
        disable_alien_sessions(&layout, &["../OtherSession".to_owned()]),
        Err(WorldMapError::Invalid(_))
    ));
    // A missing mods directory is harmless.
    let missing = WorldMapLayout::new(temp.path().join("no-game"), &app);
    assert!(find_alien_sessions(&missing).expect("missing").is_empty());
}

// ---------------------------------------------------------------------------
// Canonical ModOp Type spelling and old-spelling readers
// ---------------------------------------------------------------------------

fn assert_canonical_type_spelling(label: &str, xml: &str) {
    for quote in ['"', '\''] {
        let needle = format!("Type={quote}");
        let mut rest = xml;
        let mut found = 0;
        while let Some(start) = rest.find(&needle) {
            rest = &rest[start + needle.len()..];
            let Some(end) = rest.find(quote) else { break };
            let value = &rest[..end];
            rest = &rest[end + quote.len_utf8()..];
            found += 1;
            assert!(
                modtool_core::modop_type::ALL.contains(&value),
                "{label}: non-canonical Type={quote}{value}{quote} in: {xml}"
            );
        }
        assert!(
            found > 0 || quote == '\'',
            "{label}: no Type found in: {xml}"
        );
    }
}

#[test]
fn world_map_export_emits_only_canonical_types() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping worldmap canonical test: bundled data not present");
        return;
    };
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open");
    editor
        .set_replace_trelawney(true)
        .expect("enable trelawney");
    assert_canonical_type_spelling(
        "worldmap trelawney",
        &fs::read_to_string(layout.asset_path()).expect("assets.xml"),
    );

    let mut registry = GuidRegistry::new();
    let selection = NewSessionSelection {
        name: "Spelling Session".to_owned(),
        region: SessionRegion::Colony01,
        traders: [false; 6],
        keyboard_shortcut: "Keypad 7".to_owned(),
        layout: Some("Cuba Libre".to_owned()),
    };
    editor
        .add_session(&mut registry, MapPixel::new(500, 400), &selection)
        .expect("add session");
    assert_canonical_type_spelling(
        "worldmap session assets",
        &fs::read_to_string(layout.asset_path()).expect("assets.xml"),
    );
    let gui = layout.session_mod_dir().join("data/config/gui");
    for entry in fs::read_dir(&gui).expect("gui texts") {
        let path = entry.expect("entry").path();
        if path.extension().is_some_and(|ext| ext == "xml") {
            assert_canonical_type_spelling(
                "worldmap texts",
                &fs::read_to_string(&path).expect("text file"),
            );
        }
    }
}

#[test]
fn world_map_texts_reuse_an_old_spelling_anchor() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping worldmap old anchor test: bundled data not present");
        return;
    };
    let gui = layout.session_mod_dir().join("data/config/gui");
    fs::create_dir_all(&gui).expect("gui dir");
    fs::write(
        gui.join("texts_german.xml"),
        "<ModOps><ModOp Type=\"Add\" Path=\"/TextExport/Texts\"><Text><GUID>1</GUID><Text>alt</Text></Text></ModOp></ModOps>",
    )
    .expect("write old texts");

    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open");
    let mut registry = GuidRegistry::new();
    let selection = NewSessionSelection {
        name: "Old Anchor".to_owned(),
        region: SessionRegion::Colony01,
        traders: [false; 6],
        keyboard_shortcut: "Keypad 7".to_owned(),
        layout: Some("Cuba Libre".to_owned()),
    };
    editor
        .add_session(&mut registry, MapPixel::new(500, 400), &selection)
        .expect("add session");
    let texts = read_xml(&gui.join("texts_german.xml"));
    let anchors =
        modtool_tools::xpath::select_nodes(&texts, texts.root_element().expect("root"), "//ModOp")
            .expect("xpath");
    assert_eq!(
        anchors.len(),
        1,
        "old anchor Type=\"Add\" must be reused, got: {}",
        texts
    );
    assert!(texts.to_string().contains("Type=\"Add\""));
    assert!(texts.to_string().contains("Old Anchor"));
}
