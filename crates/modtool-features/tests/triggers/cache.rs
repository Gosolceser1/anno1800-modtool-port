use super::*;

// ---------------------------------------------------------------------------
// SAVETRIGGERS cache bytes and FINDTRIGGERS cache restore
// ---------------------------------------------------------------------------

#[test]
fn save_state_writes_exact_legacy_cache_bytes() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    let store = TriggerCacheStore::new(&root);

    // Same values as the real EditorFiles/_tTriggers/100441.xml cache written
    // by AutoIt: CRLF, 12 lines, empty object fields.
    let mut state = TriggerState::new(TriggerMode::Population);
    state.unhide_population = target(Some(15_000_002), Some(750));
    state.unlock_population = target(Some(15_000_002), Some(750));
    let saved = store
        .save_state(g(1_400_000_001), &state, false)
        .expect("save state");
    let path = saved.saved_path().expect("saved path").to_path_buf();
    assert_eq!(path, root.join("_tTriggers").join("1400000001.xml"));
    let expected = b"1\r\n5\r\n750\r\n15000002\r\n1\r\n4\r\n750\r\n15000002\r\n\r\n\r\n\r\n\r\n";
    assert_eq!(fs::read(&path).expect("cache bytes"), expected);

    // Object fields are written as amount, GUID on lines 9-12.
    let mut objects = TriggerState::new(TriggerMode::Objects);
    objects.unhide_population = target(Some(15_000_002), Some(1));
    objects.unlock_population = target(Some(15_000_002), Some(1));
    objects.unhide_object = target(Some(100_780), Some(1));
    objects.unlock_object = target(Some(100_780), Some(1));
    let saved = store
        .save_state(g(1_800_000_306), &objects, false)
        .expect("save objects");
    let expected_objects =
        b"2\r\n5\r\n1\r\n15000002\r\n2\r\n4\r\n1\r\n15000002\r\n1\r\n100780\r\n1\r\n100780\r\n";
    assert_eq!(
        fs::read(saved.saved_path().expect("path")).expect("bytes"),
        expected_objects
    );

    // $GUID < $G_BASEGUID with FORCE = 0 is skipped; FORCE = 1 writes.
    let skipped = store
        .save_state(g(118_940), &state, false)
        .expect("skip retail");
    assert!(matches!(skipped, TriggerCacheSave::SkippedRetail));
    assert!(!root.join("_tTriggers").join("118940.xml").exists());
    let forced = store
        .save_state(g(118_940), &state, true)
        .expect("force retail");
    assert!(forced.saved_path().is_some_and(|path| path.is_file()));

    // $G_BASEGUID is configurable.
    let custom = TriggerCacheStore::new(&root).with_base_guid(100);
    assert!(matches!(
        custom
            .save_state(g(50), &state, false)
            .expect("custom skip"),
        TriggerCacheSave::SkippedRetail
    ));
    assert!(
        custom
            .save_state(g(150), &state, false)
            .expect("custom save")
            .saved_path()
            .is_some()
    );
}

#[test]
fn load_state_restores_all_fields_and_reports_corruption() {
    let temp = editor_files();
    let root = temp.path().join("EditorFiles");
    let store = TriggerCacheStore::new(&root);
    for mode in [
        TriggerMode::Objects,
        TriggerMode::Unlock,
        TriggerMode::Population,
    ] {
        let mut state = TriggerState::new(mode);
        state.unhide_object = target(Some(1_010_052), Some(2));
        state.unlock_object = target(Some(1_010_115), Some(3));
        state.unhide_population = target(Some(15_000_002), Some(50));
        state.unlock_population = target(Some(15_000_002), Some(750));
        let guid = g(1_500_000_000 + mode.cache_type().parse::<u32>().unwrap());
        store.save_state(guid, &state, false).expect("save");
        let restore = store.load_state(guid).expect("load").expect("some");
        // Only the values of the chosen type come back.
        let mut shown = TriggerState::new(mode);
        if mode == TriggerMode::Population {
            shown.unhide_population = state.unhide_population;
            shown.unlock_population = state.unlock_population;
        } else {
            shown.unhide_object = state.unhide_object;
            shown.unlock_object = state.unlock_object;
        }
        assert_eq!(restore.state, shown, "{mode:?}");
        assert!(
            restore.warnings.is_empty(),
            "warnings: {:?}",
            restore.warnings
        );
    }

    // Missing cache -> None; zero-byte cache -> warning + AlwaysTrue.
    assert!(
        store
            .load_state(g(1_500_000_099))
            .expect("missing")
            .is_none()
    );
    fs::write(store.cache_path(g(1_500_000_098)), b"").expect("write empty cache");
    let restore = store
        .load_state(g(1_500_000_098))
        .expect("empty")
        .expect("some");
    assert_eq!(restore.state.mode, TriggerMode::AlwaysTrue);
    assert!(!restore.warnings.is_empty());

    // The real cache 1800000306.xml: type 0 (always true) hides the values.
    fs::write(
        store.cache_path(g(1_800_000_306)),
        b"0\r\n5\r\n1\r\n15000002\r\n0\r\n4\r\n1\r\n15000002\r\n1\r\n100780\r\n1\r\n100780\r\n",
    )
    .expect("write always-true cache");
    let restore = store
        .load_state(g(1_800_000_306))
        .expect("load")
        .expect("some");
    assert!(restore.warnings.is_empty(), "{:?}", restore.warnings);
    assert_eq!(restore.state, TriggerState::default());

    // Corrupt fields produce warnings and fall back to empty/AlwaysTrue.
    fs::write(
        store.cache_path(g(1_500_000_097)),
        b"bogus\r\n9\r\nabc\r\nxyz\r\n7\r\n4\r\n1\r\n15000002\r\n0\r\n0\r\n0\r\n0\r\n",
    )
    .expect("write corrupt cache");
    let restore = store
        .load_state(g(1_500_000_097))
        .expect("load corrupt")
        .expect("some");
    assert_eq!(restore.state.mode, TriggerMode::AlwaysTrue);
    assert!(restore.state.unhide_population.guid.is_none());
    assert!(restore.state.unhide_population.amount.is_none());
    assert!(restore.warnings.len() >= 4, "{:?}", restore.warnings);

    // Without an unlock target the mode is always true; the unhide side is
    // shown on its own, and gets the unlock values when it has none.
    let path = store.cache_path(g(1_500_000_096));
    let object = target(Some(100_780), Some(2));
    fs::write(&path, "2\n5\n\n\n2\n4\n\n\n2\n100780\n\n\n").expect("write");
    let state = store.load_state(g(1_500_000_096)).unwrap().unwrap().state;
    assert_eq!(
        (state.mode, state.unhide_object),
        (TriggerMode::AlwaysTrue, object)
    );
    fs::write(&path, "0\n5\n\n\n2\n4\n\n\n\n\n2\n100780\n").expect("write");
    let state = store.load_state(g(1_500_000_096)).unwrap().unwrap().state;
    assert_eq!(state.unhide_object, object);
    assert_eq!(state.unlock_object, object);
}

#[test]
fn real_legacy_trigger_caches_parse_as_written_by_autoi() {
    let cache_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("ModTool_5.5/ModTool/EditorFiles");
    if !cache_dir.join("_tTriggers").is_dir() {
        eprintln!(
            "skipping real legacy trigger caches: {} not present",
            cache_dir.display()
        );
        return;
    }
    let store = TriggerCacheStore::new(&cache_dir);

    // 100441: population 750 at 15000002 for both halves.
    let restore = store
        .load_state(g(100_441))
        .expect("read 100441")
        .expect("cache exists");
    assert!(restore.warnings.is_empty(), "{:?}", restore.warnings);
    assert_eq!(restore.state.mode, TriggerMode::Population);
    assert_eq!(
        restore.state.unhide_population,
        TriggerTarget::with_amount(g(15_000_002), 750)
    );
    assert_eq!(
        restore.state.unlock_population,
        TriggerTarget::with_amount(g(15_000_002), 750)
    );
    assert_eq!(
        store
            .load_state(g(100_441))
            .expect("load")
            .expect("some")
            .state
            .unhide_object,
        TriggerTarget::EMPTY
    );

    // 100415: population level 1.
    let restore = store
        .load_state(g(100_415))
        .expect("read 100415")
        .expect("cache exists");
    assert_eq!(restore.state.mode, TriggerMode::Population);
    assert_eq!(
        restore.state.unhide_population,
        TriggerTarget::with_amount(g(15_000_002), 1)
    );

    // 100514: always true with empty targets.
    let restore = store
        .load_state(g(100_514))
        .expect("read 100514")
        .expect("cache exists");
    assert_eq!(restore.state.mode, TriggerMode::AlwaysTrue);
    assert_eq!(restore.state, TriggerState::new(TriggerMode::AlwaysTrue));

    // Byte parity: saving the restored 100441 state for a mod GUID produces
    // exactly the AutoIt cache bytes.
    let original = fs::read(cache_dir.join("_tTriggers/100441.xml")).expect("read original bytes");
    let temp = editor_files();
    let fresh = TriggerCacheStore::new(temp.path().join("EditorFiles"));
    let saved = fresh
        .save_state(g(1_400_000_777), &restore_state_100441(), false)
        .expect("save");
    assert_eq!(
        fs::read(saved.saved_path().expect("path")).expect("bytes"),
        original
    );
}

fn restore_state_100441() -> TriggerState {
    let mut state = TriggerState::new(TriggerMode::Population);
    state.unhide_population = TriggerTarget::with_amount(g(15_000_002), 750);
    state.unlock_population = TriggerTarget::with_amount(g(15_000_002), 750);
    state
}

#[test]
fn modtool_trigger_string_round_trips_and_validates() {
    let mut state = TriggerState::new(TriggerMode::Objects);
    state.unhide_object = target(Some(1_010_052), Some(2));
    state.unlock_object = target(Some(1_010_115), Some(3));
    state.unhide_population = target(Some(15_000_000), Some(50));
    state.unlock_population = target(Some(15_000_001), Some(750));
    let value = modtool_trigger_string(&state);
    assert_eq!(value, "1;1010052;2;1010115;3;15000000;50;15000001;750");
    assert_eq!(parse_modtool_trigger_string(&value).expect("parse"), state);

    // Legacy radio "0" and "3" both mean always true.
    let legacy = parse_modtool_trigger_string("0;1010052;2;1010115;3;15000000;50;15000001;750")
        .expect("legacy mode 0");
    assert_eq!(legacy.mode, TriggerMode::AlwaysTrue);
    assert_eq!(legacy.unhide_object, target(Some(1_010_052), Some(2)));
    assert_eq!(
        parse_modtool_trigger_string("3;;;;;;;")
            .expect("mode 3")
            .mode,
        TriggerMode::AlwaysTrue
    );
    assert!(matches!(
        parse_modtool_trigger_string("9;"),
        Err(TriggerError::InvalidValue { .. })
    ));
    assert!(matches!(
        parse_modtool_trigger_string("1;abc;;;;;;;;"),
        Err(TriggerError::InvalidValue { .. })
    ));
    // Missing trailing fields become empty, like the legacy StringSplit load.
    // Fields 1-4 are the object pairs; fields 5-6 are the unhide population.
    let short = parse_modtool_trigger_string("2;;;;;15000000;50").expect("short");
    assert_eq!(short.mode, TriggerMode::Population);
    assert_eq!(short.unhide_population, target(Some(15_000_000), Some(50)));
    assert_eq!(short.unlock_population, TriggerTarget::EMPTY);
}
