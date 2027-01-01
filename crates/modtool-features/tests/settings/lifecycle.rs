use super::*;

// ---------------------------------------------------------------------------
// GETUSERGUID
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// ASKAUTOINSTALL
// ---------------------------------------------------------------------------

#[test]
fn auto_install_decision_never_installs_after_a_declined_prompt() {
    let mut settings = Settings::default();
    assert!(settings.auto_install);
    let called = Cell::new(false);
    let decision = ask_auto_install(&settings, |question| {
        called.set(true);
        assert_eq!(question, AUTO_INSTALL_QUESTION);
        false
    });
    assert!(decision.install);
    assert!(!decision.prompted);
    assert_eq!(decision.install_flag, 1);
    assert!(!called.get(), "auto-install must not ask");

    settings.auto_install = false;
    let decision = ask_auto_install(&settings, |question| {
        called.set(true);
        assert_eq!(question, "Install MOD?");
        true
    });
    assert!(called.get());
    assert!(decision.install);
    assert!(decision.prompted);
    assert_eq!(decision.install_flag, 1);

    let declined = ask_auto_install(&settings, |_| false);
    assert!(!declined.install);
    assert!(declined.prompted);
    assert_eq!(declined.install_flag, 0, "decline clears a stale flag");

    // Two-phase helper: explicit answers match the closure flow.
    assert_eq!(
        resolve_auto_install(&Settings::default(), Some(false)),
        AutoInstallDecision {
            install: true,
            prompted: false,
            install_flag: 1
        }
    );
    assert_eq!(
        resolve_auto_install(&settings, Some(true)),
        AutoInstallDecision {
            install: true,
            prompted: true,
            install_flag: 1
        }
    );
    assert_eq!(
        resolve_auto_install(&settings, Some(false)),
        AutoInstallDecision {
            install: false,
            prompted: true,
            install_flag: 0
        }
    );
    assert_eq!(
        resolve_auto_install(&settings, None),
        AutoInstallDecision {
            install: false,
            prompted: true,
            install_flag: 0
        }
    );
    assert_eq!(AUTO_INSTALL_QUESTION, "Install MOD?");
}

// ---------------------------------------------------------------------------
// EXITAPP / RELOADAPP / app_running
// ---------------------------------------------------------------------------

#[test]
fn exit_and_restart_plans_save_config_remove_marker_and_honour_use_cache() {
    let temp = scratch();
    let app = temp.path().join("app");
    fs::create_dir_all(&app).unwrap();
    let mut settings = Settings::default();

    let marker = mark_app_running(&app).expect("mark running");
    assert_eq!(marker, app.join("Temp").join("app_running"));
    assert!(app_running_marker_present(&app));
    assert_eq!(fs::read(&marker).unwrap(), APP_RUNNING_CONTENT.as_bytes());
    // Observed original `Temp/app_running` is exactly 16 ASCII bytes.
    let observed = b"app is running\r\n";
    assert_eq!(observed.len(), 16);
    assert_eq!(fs::read(&marker).unwrap(), observed);

    settings.user_name = "Alice".to_owned();
    settings.users = vec![UserBaseGuid::new("Alice", settings.base_guid)];
    let plan = prepare_exit(&mut settings, &app).expect("prepare exit");
    assert!(plan.write_caches, "use_cache defaults to 1");
    assert!(plan.running_marker_removed);
    assert!(plan.gui_cleanup_required);
    assert_eq!(plan.settings_path, app.join("AssetEditor.ini"));
    assert!(!app_running_marker_present(&app));
    let load = Settings::load(&app).expect("load after exit");
    assert_eq!(load.settings.user_name, "Alice");

    // use_cache=0 must be honoured (the original hard-coded "1").
    settings.use_cache = false;
    mark_app_running(&app).unwrap();
    let plan = prepare_exit(&mut settings, &app).expect("prepare exit without cache");
    assert!(!plan.write_caches);
    assert!(plan.running_marker_removed);
    let load = Settings::load(&app).expect("load after exit");
    assert!(!load.settings.use_cache);

    // RELOADAPP: save + marker removal + cache request (the original skipped
    // CACHEFILES entirely and launched AssetEditor.exe).
    settings.use_cache = true;
    settings.base_guid = 1_400_001_000;
    settings.normalize_users();
    mark_app_running(&app).unwrap();
    let plan = prepare_restart(&mut settings, &app).expect("prepare restart");
    assert!(plan.write_caches);
    assert!(plan.running_marker_removed);
    assert_eq!(plan.settings_path, app.join("AssetEditor.ini"));
    assert!(!app_running_marker_present(&app));
    let load = Settings::load(&app).expect("load after restart");
    assert_eq!(load.settings.base_guid, 1_400_001_000);
    assert_eq!(
        load.settings.users,
        vec![UserBaseGuid::new("Alice", 1_400_001_000)]
    );

    // No crash marker present: nothing to remove, still successful.
    let plan = prepare_restart(&mut settings, &app).expect("prepare restart");
    assert!(!plan.running_marker_removed);
    assert!(!app_running_marker_present(&app));
}

// ---------------------------------------------------------------------------
// Intro mod: INSTALLINTRO / UNINSTALLINTRO
// ---------------------------------------------------------------------------

/// The first lines of the intro the original ships: it says `AddNextSibling`.
const SHIPPED_INTRO: &str = "<?xml version=\"1.0\"?>\r\n<ModOps>\r\n  <ModOp GUID=\"300015\" Type=\"AddNextSibling\" Path=\"/\">\r\n    <Asset>\r\n      <Template>Video</Template>\r\n    </Asset>\r\n  </ModOp>\r\n  <ModOp Type=\"add\" GUID=\"140501\" Path=\"/Values\"><X/></ModOp>\r\n</ModOps>\r\n";

#[test]
fn the_intro_in_the_game_has_the_documented_type_spelling() {
    let temp = scratch();
    let app = app_with_intro(temp.path());
    let game = game_dir(temp.path());
    let shipped = app.join("res/ModToolLogo/data/config/export/main/asset/assets.xml");
    let installed = game.join("mods/ModToolLogo/data/config/export/main/asset/assets.xml");
    let documented = SHIPPED_INTRO.replace("AddNextSibling", "addNextSibling");
    write_file(&shipped, SHIPPED_INTRO);

    assert!(install_intro(&app, &game).expect("install").copied);
    assert_eq!(fs::read_to_string(&installed).unwrap(), documented);
    // The shipped file itself is not touched.
    assert_eq!(fs::read_to_string(&shipped).unwrap(), SHIPPED_INTRO);

    // One that the original or an older version installed is respelled too, and only that.
    write_file(&installed, SHIPPED_INTRO);
    assert!(
        !install_intro(&app, &game)
            .expect("installed already")
            .copied
    );
    assert_eq!(fs::read_to_string(&installed).unwrap(), documented);

    // Nothing to respell: the file is not written again.
    let before = fs::metadata(&installed).unwrap().modified().unwrap();
    install_intro(&app, &game).expect("again");
    assert_eq!(
        fs::metadata(&installed).unwrap().modified().unwrap(),
        before
    );
}

#[test]
fn intro_install_repairs_partial_copies_and_uninstall_removes_video() {
    let temp = scratch();
    let app = app_with_intro(temp.path());
    let game = game_dir(temp.path());
    // A stale disabled copy is removed on install.
    write_file(
        &game.join("mods").join("_ModToolLogo").join("stale.txt"),
        "stale",
    );

    let settings = Settings::default();
    assert!(settings.intro);
    let outcome = apply_intro_setting(&settings, &app, &game).expect("install intro");
    assert_eq!(outcome.action, IntroAction::Install);
    assert!(outcome.copied);
    assert_eq!(outcome.installed_dir, game.join("mods").join("ModToolLogo"));
    assert!(
        outcome
            .removed
            .contains(&game.join("mods").join("_ModToolLogo"))
    );
    assert!(!game.join("mods").join("_ModToolLogo").exists());
    assert!(intro_installed(&game));
    assert_eq!(
        fs::read(game.join("mods/ModToolLogo/data/ui/video/intro_vid.bik")).unwrap(),
        b"bik"
    );
    assert_eq!(
        fs::read(game.join("mods/ModToolLogo/data/config/export/main/asset/assets.xml")).unwrap(),
        b"<ModOps/>"
    );

    // Fully installed: idempotent, nothing copied or removed.
    let outcome = install_intro(&app, &game).expect("reinstall");
    assert!(!outcome.copied);
    assert!(outcome.removed.is_empty());

    // A missing video is repaired even though assets.xml exists (the original
    // only checked assets.xml and left the broken copy in place).
    fs::remove_file(game.join("mods/ModToolLogo/data/ui/video/intro_vid.bik")).unwrap();
    assert!(!intro_installed(&game));
    let outcome = install_intro(&app, &game).expect("repair");
    assert!(outcome.copied);
    assert!(intro_installed(&game));

    // Uninstall removes both mod folders and the game-root intro video.
    write_file(&game.join("data/ui/video/intro_vid.bik"), b"game-video");
    write_file(&game.join("mods/_ModToolLogo/x.txt"), "x");
    let outcome = uninstall_intro(&game).expect("uninstall");
    assert_eq!(outcome.action, IntroAction::Uninstall);
    assert!(outcome.video_removed);
    assert!(!outcome.copied);
    assert!(
        outcome
            .removed
            .contains(&game.join("data/ui/video/intro_vid.bik"))
    );
    assert!(!game.join("mods/ModToolLogo").exists());
    assert!(!game.join("mods/_ModToolLogo").exists());
    assert!(!game.join("data/ui/video/intro_vid.bik").exists());
    assert!(!intro_installed(&game));
    // A second uninstall is a clean no-op.
    let outcome = uninstall_intro(&game).expect("uninstall again");
    assert!(outcome.removed.is_empty());
    assert!(!outcome.video_removed);

    // set_intro persists the flag only after a successful file operation.
    let mut settings = Settings::default();
    let game2 = game_dir(&temp.path().join("second"));
    write_file(&game2.join("data/ui/video/intro_vid.bik"), b"old");
    let outcome = set_intro(&mut settings, &app, &game2, false).expect("disable intro");
    assert_eq!(outcome.action, IntroAction::Uninstall);
    assert!(!settings.intro);
    assert!(!game2.join("data/ui/video/intro_vid.bik").exists());
    let outcome = set_intro(&mut settings, &app, &game2, true).expect("enable intro");
    assert_eq!(outcome.action, IntroAction::Install);
    assert!(settings.intro);
    assert!(intro_installed(&game2));
    // Startup follows the persisted flag.
    let outcome = apply_intro_setting(&settings, &app, &game2).expect("startup intro");
    assert_eq!(outcome.action, IntroAction::Install);

    // `intro=0` round-trips (the original never saved the preference).
    settings.intro = false;
    settings.save(temp.path()).expect("save intro=false");
    assert!(
        fs::read_to_string(temp.path().join("AssetEditor.ini"))
            .unwrap()
            .contains("intro=0\r\n")
    );
    let load = Settings::load(temp.path()).expect("reload intro=false");
    assert!(!load.settings.intro);
    assert_eq!(
        apply_intro_setting(&load.settings, &app, &game2)
            .expect("startup without intro")
            .action,
        IntroAction::Uninstall
    );
    assert!(!intro_installed(&game2));

    // Missing/incomplete source is a structured error; a failed set_intro
    // leaves the flag untouched.
    let empty_app = temp.path().join("empty-app");
    fs::create_dir_all(&empty_app).unwrap();
    let error = install_intro(&empty_app, &game2).expect_err("missing source dir");
    assert!(matches!(error, SettingsError::IntroSourceMissing(_)));
    let partial_app = temp.path().join("partial-app");
    write_file(
        &partial_app.join("res/ModToolLogo/data/config/export/main/asset/assets.xml"),
        "<ModOps/>",
    );
    let error = install_intro(&partial_app, &game2).expect_err("missing source video");
    match error {
        SettingsError::IntroSourceMissing(path) => {
            assert!(path.ends_with("data/ui/video/intro_vid.bik"));
        }
        other => panic!("unexpected error: {other}"),
    }
    let mut settings = Settings::default();
    let error = set_intro(&mut settings, &empty_app, &game2, true).expect_err("cannot enable");
    assert!(matches!(error, SettingsError::IntroSourceMissing(_)));
    assert!(settings.intro, "flag unchanged after a failed install");
}

/// The mod loader does not load a folder that starts with "-". A user who
/// switched the intro off that way keeps it off: the start makes no second
/// copy beside it. Ticking the box in the program brings the intro back, and
/// switching it off in the program leaves no copy at all.
#[test]
fn an_intro_switched_off_with_a_dash_stays_off() {
    let temp = scratch();
    let app = app_with_intro(temp.path());
    let game = game_dir(temp.path());
    let off = game.join("mods/-ModToolLogo");
    write_file(&off.join("data/ui/video/intro_vid.bik"), b"old");

    // The start with the setting on: nothing is made, nothing is taken away.
    let mut settings = Settings::default();
    assert!(settings.intro);
    let outcome = apply_intro_setting(&settings, &app, &game).expect("start");
    assert!(!outcome.copied);
    assert!(outcome.removed.is_empty());
    assert!(!game.join("mods/ModToolLogo").exists());
    assert!(off.is_dir());

    // The box in the program: the intro is there again, once.
    let outcome = set_intro(&mut settings, &app, &game, true).expect("tick");
    assert!(outcome.copied);
    assert!(intro_installed(&game));
    assert!(!off.exists());
    assert!(settings.intro);

    // Switched off in the program: no copy is left, also not a switched-off one.
    write_file(&off.join("stale.txt"), "stale");
    let outcome = set_intro(&mut settings, &app, &game, false).expect("untick");
    assert!(outcome.removed.contains(&off));
    assert!(!off.exists());
    assert!(!game.join("mods/ModToolLogo").exists());
    assert!(!settings.intro);
}

#[test]
fn intro_uninstall_removes_loader_disabled_dash_folder() {
    let temp = scratch();
    let game = game_dir(temp.path());
    let dash = game.join("mods/-ModToolLogo");
    let legacy = game.join("mods/_ModToolLogo");
    let installed = game.join("mods/ModToolLogo");
    write_file(&dash.join("stale.txt"), "stale");
    write_file(&legacy.join("stale.txt"), "legacy");
    write_file(
        &installed.join("data/config/export/main/asset/assets.xml"),
        "<ModOps/>",
    );

    let outcome = uninstall_intro(&game).expect("uninstall intro");
    assert_eq!(outcome.action, IntroAction::Uninstall);
    assert!(
        !dash.join("stale.txt").exists(),
        "-ModToolLogo/stale.txt must be removed"
    );
    assert!(!dash.exists(), "loader-disabled dash folder removed");
    assert!(!legacy.exists(), "legacy underscore folder removed");
    assert!(!installed.exists(), "installed folder removed");
    assert!(outcome.removed.contains(&dash));
    assert!(outcome.removed.contains(&legacy));
    assert!(outcome.removed.contains(&installed));
}

#[test]
fn shipped_intro_source_installs_into_a_temp_game_folder() {
    let Some(modtool) = distribution_modtool_dir() else {
        eprintln!("distribution ModTool folder not present; skipping intro source check");
        return;
    };
    let source_video = modtool.join("res/ModToolLogo/data/ui/video/intro_vid.bik");
    let source_assets = modtool.join("res/ModToolLogo/data/config/export/main/asset/assets.xml");
    if !source_video.is_file() || !source_assets.is_file() {
        eprintln!("shipped intro source incomplete; skipping");
        return;
    }
    let temp = scratch();
    let game = game_dir(temp.path());
    let outcome = install_intro(&modtool, &game).expect("install shipped intro");
    assert!(outcome.copied);
    assert!(intro_installed(&game));
    let installed_video = game.join("mods/ModToolLogo/data/ui/video/intro_vid.bik");
    let source_len = fs::metadata(&source_video).unwrap().len();
    assert_eq!(fs::metadata(&installed_video).unwrap().len(), source_len);
    assert!(
        source_len > 3_000_000,
        "shipped intro video is ~3.7 MB, got {source_len}"
    );
    let outcome = uninstall_intro(&game).expect("uninstall shipped intro");
    assert!(
        !outcome.video_removed,
        "install never writes the game-root video"
    );
    assert!(!intro_installed(&game));
}
