//! Tests for the startup orchestration (`crates/modtool-gui/src/startup.rs`):
//! `_STARTUP` / `INILOAD` planning decisions, the F16 auto-close cancel path,
//! chosen-language adoption and the second-run skip, the F05 title splash /
//! F38 / F12 / F39 window lifecycle with exact phase labels, and a synthetic
//! end-to-end `source_xml -> AssetSplit -m -f (_tAll) -> CreateCache` build.
//!
//! The window tests create real Win32 windows; run them with
//! `MODTOOL_OFFSCREEN_UI=1` so every form stays at (-32000,-32000) and never
//! covers the desktop or the observed original ModTool instance.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_anno::cache::editor_cache_file_names;
use modtool_features::guid::GuidCache;
use modtool_features::history::{HISTORY_MAX, History};
use modtool_features::settings::{
    APP_VERSION, DEFAULT_BASE_GUID, FirstRunSetup, GAME_PATH_ENV, IntroAction, NoRegistry,
    SaveOutcome, Settings, TextEncoding, TextureQuality, write_welcome_marker,
};
use modtool_features::translation::{GameLanguage, Language};
use modtool_gui::app::LaunchOptions;
use modtool_gui::form::{Lang, translate};
use modtool_gui::infomsg_ui::ProgressKind;
use modtool_gui::quicksave::CleanupReport;
use modtool_gui::resources::Resources;
use modtool_gui::settings_ui::{IniLoadOutcome, IniLoadResult};
use modtool_gui::startup::{
    CACHE_INTACT_FILES, CRASH_PROMPT_TEXT, CacheFilesReport, DEFAULT_SESSION_NAME,
    FAMILY_ID_CACHE_FILES, GLOBAL_IMAGE_FILES, HISTORY_CACHE_FILE, IGNORE_CACHE_FILE,
    MOD_PROD_CHAINS_CACHE_FILE, PHASE_CLEANING_UP, PHASE_COMPLETE_INHERITANCES,
    PHASE_CONVERTING_ICONS, PHASE_CREATE_COLLECTION, PHASE_CREATING_CACHE, PHASE_CREATING_ICONS,
    PHASE_EXTRACT_XML, PHASE_FORMAT_XML, PHASE_GETTING_READY, PHASE_MERGE_TEMPLATES,
    PHASE_RDA_EXTRACT, PHASE_RDA_MODELS, PHASE_RDA_MOVING, PHASE_READ_TEXTS, PHASE_SORTING_FILES,
    RESERVED_USED_GUID_COUNT, SEED_DOCKLANDS, SEED_POPULATION, SEED_RESEARCH, StartupHotkeys,
    StartupOptions, StartupPhase, StartupPhaseKind, T_ALL_DONE_CONTENT, USED_GUIDS_CACHE_FILE,
    VALID_CACHE_FILE, ValidAsset, ValidAssetSource, ValidAssetsReport, apply_startup_language,
    cache_files_at_exit, cache_files_at_startup, copy_global_mods, extract_rda_sources,
    get_used_guids_from_cache, get_used_guids_from_cache_with, init_valid_assets,
    init_valid_assets_from_roots, load_global_images, load_session_names, plan_startup,
    render_valid_cache, restore_global_build_menu_org, run_startup, startup_report_lines,
    write_temp_history_cache, write_temp_ignore_cache, write_temp_used_guids_cache,
    write_temp_valid_cache,
};
use modtool_gui::texts::GameTexts;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;

// ---------------------------------------------------------------------------
// Synthetic fixture data (all inputs below are synthetic)
// ---------------------------------------------------------------------------

const TEMPLATE_GROUPS: &str = r#"<Templates>
  <Product><Item>Product</Item></Product>
  <Farm><Item>FarmBuilding</Item></Farm>
  <Factory><Item>FactoryBuilding7</Item></Factory>
  <Item><Item>GuildhouseItem</Item></Item>
  <Vehicle><Item>TradeShip</Item></Vehicle>
  <Public><Item>PublicServiceBuilding</Item></Public>
  <Skin><Item>Skin</Item></Skin>
</Templates>"#;

const ASSETS_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<AssetList>
  <Groups>
    <Group>
      <Name>TestAssets</Name>
      <Assets>
        <Asset>
          <Template>Product</Template>
          <Values>
            <Standard><GUID>5010</GUID><Name>product</Name><IconFilename>data/ui/product.png</IconFilename></Standard>
            <Product><ProductCategory>30</ProductCategory><AssociatedRegion>Moderate</AssociatedRegion></Product>
          </Values>
        </Asset>
        <Asset>
          <Template>GuildhouseItem</Template>
          <Values>
            <Standard><GUID>5011</GUID><Name>item</Name><IconFilename>data/ui/item.png</IconFilename></Standard>
            <Item><Rarity>Rare</Rarity></Item>
          </Values>
        </Asset>
      </Assets>
    </Group>
  </Groups>
</AssetList>"#;

const TEMPLATES_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Templates>
  <Group>
    <Name>TestTemplates</Name>
    <Template>
      <Name>Product</Name>
      <Properties>
        <Standard><Version>main</Version></Standard>
        <Product><Name /></Product>
        <Cost>
          <Costs>
            <Item><Amount>50</Amount></Item>
          </Costs>
        </Cost>
      </Properties>
    </Template>
    <Template>
      <Name>GuildhouseItem</Name>
      <Properties>
        <Standard><Version>main</Version></Standard>
        <Item><Some>template-some</Some></Item>
      </Properties>
    </Template>
  </Group>
</Templates>"#;

const PROPERTIES_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Properties>
  <Groups>
    <Group>
      <DefaultValues>
        <Standard>
          <Comments />
          <InfoDescription>0</InfoDescription>
          <Version>main</Version>
        </Standard>
        <Cost>
          <Costs>
            <Item><Amount>0</Amount></Item>
          </Costs>
        </Cost>
      </DefaultValues>
      <Name>Default</Name>
    </Group>
  </Groups>
</Properties>"#;

const TEXTS_ENGLISH_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TextExport>
  <Texts>
    <Text><GUID>5010</GUID><Text>Product</Text></Text>
    <Text><GUID>5011</GUID><Text>Item</Text></Text>
  </Texts>
</TextExport>"#;

const STUB_T_ALL_WRAPPER: &str = r#"<ModOps><ModOp GUID="1" Type="Replace" Path="/"><Asset><Template>Product</Template><Values><Standard><GUID>1</GUID><Name>Stub</Name></Standard></Values></Asset></ModOp></ModOps>"#;

fn resources() -> Resources {
    Resources::discover(None, None, None, None, None)
}

fn write_str(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, contents).unwrap();
}

fn make_game(root: &Path, name: &str, with_data0: bool) -> PathBuf {
    let game = root.join(name);
    fs::create_dir_all(game.join("mods")).unwrap();
    if with_data0 {
        fs::create_dir_all(game.join("maindata")).unwrap();
        fs::write(game.join("maindata").join("data0.rda"), b"stub").unwrap();
    }
    game
}

fn english_settings(game_dir: &Path) -> Settings {
    Settings {
        language: Language::English,
        game_language: GameLanguage::english(),
        game_path: game_dir.to_path_buf(),
        auto_install: false,
        intro: false,
        ..Settings::default()
    }
}

fn fresh_setup_for(game: &Path) -> FirstRunSetup {
    let game_text = game.to_string_lossy().into_owned();
    let env = move |name: &str| -> Option<String> {
        if name == GAME_PATH_ENV {
            Some(game_text.clone())
        } else {
            None
        }
    };
    FirstRunSetup::fresh(&NoRegistry, &env)
}

/// `CACHEINTACT` state: current `no_welcome`, five `Temp` cache files,
/// `EditorFiles/_tAll/_done` + one stub wrapper, `source_xml/assets.xml` and
/// `texts_english.xml`. Does not write `AssetEditor.ini`.
fn write_cache_intact_markers(app_dir: &Path) {
    write_welcome_marker(app_dir, APP_VERSION).unwrap();
    fs::create_dir_all(app_dir.join("Temp")).unwrap();
    for name in CACHE_INTACT_FILES {
        fs::write(app_dir.join("Temp").join(name), b"").unwrap();
    }
    write_str(
        app_dir,
        "EditorFiles/_tAll/_done",
        std::str::from_utf8(T_ALL_DONE_CONTENT).unwrap(),
    );
    write_str(
        app_dir,
        "EditorFiles/_tAll/1 [stub].xml",
        STUB_T_ALL_WRAPPER,
    );
    write_str(app_dir, "source_xml/assets.xml", "<Assets></Assets>");
    write_str(
        app_dir,
        "source_xml/texts_english.xml",
        "<TextExport><Texts></Texts></TextExport>",
    );
}

/// Synthetic MAKEASSETS + cache-build fixture: `res/`, `bin/`, and the four
/// `source_xml` XMLs that `AssetSplit -m -f` consumes. `MAKEASSETS` and the
/// cache build are both due (`_tAll/_done` and the caches are absent).
fn write_makeassets_fixture(app_dir: &Path) {
    write_str(app_dir, "res/templateGroups.xml", TEMPLATE_GROUPS);
    write_str(app_dir, "res/unsupported.guid", "900\n");
    write_str(
        app_dir,
        "res/used_templates.txt",
        "Product\nGuildhouseItem\n",
    );
    write_str(app_dir, "bin/include_texts.txt", "5011\n");
    write_str(app_dir, "source_xml/assets.xml", ASSETS_XML);
    write_str(app_dir, "source_xml/templates.xml", TEMPLATES_XML);
    write_str(app_dir, "source_xml/properties.xml", PROPERTIES_XML);
    write_str(app_dir, "source_xml/texts_english.xml", TEXTS_ENGLISH_XML);
}

// ---------------------------------------------------------------------------
// Synthetic RDA v2.2 fixture (uncompressed, multi-entry, single block)
// ---------------------------------------------------------------------------

const RDA_FIXTURE_FIRST_BLOCK_OFFSET: usize = 0x310;
const RDA_FIXTURE_BLOCK_HEADER_SIZE: usize = 0x20;
const RDA_FIXTURE_ENTRY_SIZE: usize = 0x230;
const RDA_FIXTURE_ENTRY_NAME_SIZE: usize = 0x208;

/// Build a minimal valid uncompressed RDA v2.2 archive with the given entries
/// (layout mirror of `modtool-formats/src/rda.rs` unit tests: header | payloads
/// | directory | block header).
fn rda_v22_archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut file = vec![0u8; modtool_formats::rda::RDA_HEADER_SIZE];
    file[..modtool_formats::rda::RDA_MAGIC_V22.len()]
        .copy_from_slice(modtool_formats::rda::RDA_MAGIC_V22);
    let data_start = file.len() as u64;
    let mut directory = Vec::with_capacity(entries.len() * RDA_FIXTURE_ENTRY_SIZE);
    let mut cursor = data_start;
    for (name, payload) in entries {
        file.extend_from_slice(payload);
        let mut record = vec![0u8; RDA_FIXTURE_ENTRY_SIZE];
        let (name_slots, _) = record[..RDA_FIXTURE_ENTRY_NAME_SIZE].as_chunks_mut::<2>();
        for (slot, unit) in name_slots.iter_mut().zip(name.encode_utf16()) {
            *slot = unit.to_le_bytes();
        }
        record[RDA_FIXTURE_ENTRY_NAME_SIZE..RDA_FIXTURE_ENTRY_NAME_SIZE + 8]
            .copy_from_slice(&cursor.to_le_bytes());
        record[RDA_FIXTURE_ENTRY_NAME_SIZE + 8..RDA_FIXTURE_ENTRY_NAME_SIZE + 16]
            .copy_from_slice(&(payload.len() as u64).to_le_bytes());
        record[RDA_FIXTURE_ENTRY_NAME_SIZE + 16..RDA_FIXTURE_ENTRY_NAME_SIZE + 24]
            .copy_from_slice(&(payload.len() as u64).to_le_bytes());
        record[RDA_FIXTURE_ENTRY_NAME_SIZE + 24..RDA_FIXTURE_ENTRY_NAME_SIZE + 32]
            .copy_from_slice(&1234u64.to_le_bytes());
        directory.extend_from_slice(&record);
        cursor += payload.len() as u64;
    }
    file.extend_from_slice(&directory);
    let block_offset = file.len() as u64;
    file.extend_from_slice(&0u32.to_le_bytes()); // block flags
    file.extend_from_slice(&(entries.len() as u32).to_le_bytes()); // file_count
    file.extend_from_slice(&(directory.len() as u64).to_le_bytes()); // directory_stored_size
    file.extend_from_slice(&(directory.len() as u64).to_le_bytes()); // directory_size
    file.extend_from_slice(&(block_offset + RDA_FIXTURE_BLOCK_HEADER_SIZE as u64).to_le_bytes());
    file[RDA_FIXTURE_FIRST_BLOCK_OFFSET..RDA_FIXTURE_FIRST_BLOCK_OFFSET + 8]
        .copy_from_slice(&block_offset.to_le_bytes());
    file
}

/// Minimal valid 4×4 DXT1 (BC1) DDS texture for the `DDSTOPNG` test path.
fn synthetic_dxt1_dds() -> Vec<u8> {
    let mut dds = Vec::new();
    dds.extend_from_slice(b"DDS ");
    dds.extend_from_slice(&124u32.to_le_bytes()); // dwSize
    dds.extend_from_slice(&0x0008_1007u32.to_le_bytes()); // CAPS|HEIGHT|WIDTH|PIXELFORMAT|LINEARSIZE
    dds.extend_from_slice(&4u32.to_le_bytes()); // height
    dds.extend_from_slice(&4u32.to_le_bytes()); // width
    dds.extend_from_slice(&8u32.to_le_bytes()); // pitchOrLinearSize
    dds.extend_from_slice(&0u32.to_le_bytes()); // depth
    dds.extend_from_slice(&1u32.to_le_bytes()); // mipMapCount
    for _ in 0..11 {
        dds.extend_from_slice(&0u32.to_le_bytes());
    }
    dds.extend_from_slice(&32u32.to_le_bytes()); // DDS_PIXELFORMAT.dwSize
    dds.extend_from_slice(&0x4u32.to_le_bytes()); // DDPF_FOURCC
    dds.extend_from_slice(b"DXT1");
    for _ in 0..5 {
        dds.extend_from_slice(&0u32.to_le_bytes()); // bit count + RGBA masks
    }
    dds.extend_from_slice(&0x1000u32.to_le_bytes()); // DDSCAPS_TEXTURE
    for _ in 0..4 {
        dds.extend_from_slice(&0u32.to_le_bytes());
    }
    dds.extend_from_slice(&[0x00, 0xF8, 0x1F, 0x00, 0x00, 0x00, 0x00, 0x00]);
    assert_eq!(dds.len(), 136);
    dds
}

// ---------------------------------------------------------------------------
// 1. plan_startup decisions + shipped-tree guard
// ---------------------------------------------------------------------------

#[test]
fn plan_startup_decisions_and_shipped_tree_guard() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let app_dir = dir.path().join("app");
    fs::create_dir_all(&app_dir).unwrap();

    // Fresh directory: no ini, no no_welcome, no caches, no _tAll/_done, no assets.xml.
    let options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    let fresh = plan_startup(&options);
    assert_eq!(fresh.app_dir, app_dir);
    assert!(!fresh.ini_exists);
    assert!(fresh.show_ini_load);
    assert!(fresh.first_run_due);
    assert!(fresh.show_splash);
    assert_eq!(fresh.splash_background, "bigback4.bmp");
    assert!(!fresh.source_xml_present);
    assert!(fresh.needs_extraction);
    assert!(!fresh.extraction_available);
    assert!(!fresh.t_all_done);
    assert!(fresh.needs_asset_build);
    assert_eq!(fresh.missing_cache_files, CACHE_INTACT_FILES);
    assert!(fresh.caches_missing);
    assert!(!fresh.cache_intact);
    assert_eq!(fresh.game_dir, PathBuf::from(r"C:\Games\Anno 1800"));

    // Game override with maindata/data0.rda makes RDA extraction "available".
    let game_with_rda = make_game(dir.path(), "game-rda", true);
    let mut options_game =
        StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options_game.game_dir = Some(game_with_rda.clone());
    let plan_rda = plan_startup(&options_game);
    assert!(plan_rda.extraction_available);
    assert!(plan_rda.needs_extraction);
    assert_eq!(plan_rda.game_dir, game_with_rda);

    // Existing valid ini + current no_welcome + 5 caches + _tAll/_done + assets.xml.
    let game = make_game(dir.path(), "game-ok", false);
    let mut settings = english_settings(&game);
    settings.save(&app_dir).unwrap();
    write_cache_intact_markers(&app_dir);
    let ready = plan_startup(&options);
    assert!(ready.ini_exists);
    assert!(!ready.first_run_due);
    assert!(!ready.show_ini_load);
    assert!(!ready.needs_extraction);
    assert!(ready.source_xml_present);
    assert_eq!(ready.splash_background, "bigback3.bmp");
    assert!(ready.t_all_done);
    assert!(!ready.needs_asset_build);
    assert!(ready.missing_cache_files.is_empty());
    assert!(!ready.caches_missing);
    assert!(ready.cache_intact);
    assert!(ready.show_splash);
    assert_eq!(ready.game_dir, game);
    assert!(ready.warnings.is_empty(), "{:?}", ready.warnings);

    // Ctrl forces F16 even when the ini exists.
    let mut ctrl = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    ctrl.ctrl_held = true;
    let ctrl_plan = plan_startup(&ctrl);
    assert!(ctrl_plan.show_ini_load);
    assert!(ctrl_plan.cache_intact);

    // headless / skip_splash suppress the title splash.
    let mut skip = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    skip.skip_splash = true;
    assert!(!plan_startup(&skip).show_splash);
    skip.skip_splash = false;
    skip.headless = true;
    assert!(!plan_startup(&skip).show_splash);

    // Missing one cache file.
    fs::remove_file(app_dir.join("Temp").join("icons.cache")).unwrap();
    let missing = plan_startup(&options);
    assert_eq!(missing.missing_cache_files, vec!["icons.cache"]);
    assert!(missing.caches_missing);
    assert!(!missing.cache_intact);
    fs::write(app_dir.join("Temp").join("icons.cache"), b"").unwrap();

    // Stale no_welcome version → first_run_due and CACHEINTACT false even with caches.
    write_welcome_marker(&app_dir, "01.01.1970").unwrap();
    let stale = plan_startup(&options);
    assert!(stale.first_run_due);
    assert!(!stale.cache_intact);
    assert!(!stale.caches_missing);
    write_welcome_marker(&app_dir, APP_VERSION).unwrap();
    assert!(plan_startup(&options).cache_intact);

    // Writable app_dir inside the shipped distribution is refused before any write.
    let shipped = resources
        .modtool_dir
        .clone()
        .expect("shipped ModTool dir discovered");
    let rejected_dir = shipped.join("Temp").join("startup-should-not-exist");
    let mut bad = StartupOptions::new(std::ptr::null_mut(), &resources);
    bad.app_dir = Some(rejected_dir.clone());
    bad.headless = true;
    let error = run_startup(std::ptr::null_mut(), &bad).unwrap_err();
    assert!(error.contains("refusing"), "{error}");
    assert!(!rejected_dir.exists());
}

// ---------------------------------------------------------------------------
// 2. F16 auto-close: cancelled cleanly, no splash/progress/INI
// ---------------------------------------------------------------------------

#[test]
fn first_run_f16_auto_close_cancels_without_splash_or_progress() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let game = make_game(dir.path(), "game", true);
    let app_dir = dir.path().join("app");
    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options.game_dir = Some(game.clone());
    options.lang = Lang::English;
    options.initial_setup = Some(fresh_setup_for(&game));
    options.auto_close_ini_ms = Some(80);

    let outcome = run_startup(std::ptr::null_mut(), &options).expect("run_startup");
    assert!(outcome.cancelled);
    assert!(outcome.ini_load_ran);
    // No language was chosen: defaults apply (German UI like INILOAD's $G_LANG = 1).
    assert_eq!(outcome.lang, Lang::German);
    assert_eq!(outcome.settings.language, Language::German);
    assert_eq!(
        outcome.game_language,
        GameLanguage::from_language(Language::German)
    );
    assert!(!outcome.splash_shown);
    assert!(outcome.windows.title_splash.is_none());
    assert!(outcome.windows.wait_splash.is_none());
    assert!(outcome.windows.progress.is_empty());
    assert!(outcome.progress_phases.is_empty());
    assert!(!outcome.assets_built);
    assert!(!outcome.caches_built);
    assert!(!outcome.collection_refreshed);
    assert!(!outcome.settings_saved);
    // No no_welcome was written, so the welcome page would still be due.
    assert!(outcome.welcome_due);
    assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);
    // Cancel writes nothing beyond the INILOAD prologue working dirs.
    assert!(
        !app_dir.join("AssetEditor.ini").exists(),
        "auto-closed F16 must not save the INI"
    );
    assert!(!app_dir.join("Temp").join("app_running").exists());
    assert!(
        !app_dir
            .join("EditorFiles")
            .join("_tAll")
            .join("_done")
            .exists()
    );
    assert!(app_dir.join("new_mods").is_dir());
    assert!(app_dir.join("new_mods_packages").is_dir());
}

// ---------------------------------------------------------------------------
// 3. Chosen language flows into the outcome; second run skips F16
// ---------------------------------------------------------------------------

#[test]
fn ini_load_override_adopts_chosen_language_then_second_run_skips_f16() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let game = make_game(dir.path(), "game", false);
    let app_dir = dir.path().join("app");
    write_cache_intact_markers(&app_dir);
    let chosen = english_settings(&game);

    // First run (no AssetEditor.ini yet): F16 would be due; the override seam
    // supplies the result of pressing English + Start ("Started").
    let save_stub = SaveOutcome {
        path: app_dir.join("AssetEditor.ini"),
        encoding: TextEncoding::Utf8,
        upgraded_encoding: false,
        bytes: 0,
    };
    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options.game_dir = Some(game.clone());
    options.headless = true;
    options.ini_load_result = Some(IniLoadResult {
        outcome: IniLoadOutcome::Started {
            settings: chosen.clone(),
            save: save_stub,
            texture_quality: TextureQuality::VeryGood,
            needs_extraction: false,
            welcome_due: false,
        },
        notices: vec!["test notice".to_owned()],
    });
    assert!(plan_startup(&options).show_ini_load);
    let first = run_startup(std::ptr::null_mut(), &options).expect("first run_startup");
    assert!(!first.cancelled);
    assert!(first.ini_load_ran);
    assert_eq!(first.lang, Lang::English);
    assert_eq!(first.settings.language, Language::English);
    assert_eq!(first.game_language, GameLanguage::english());
    assert_eq!(first.texture_quality, TextureQuality::VeryGood);
    assert!(!first.splash_shown);
    assert!(first.progress_phases.is_empty());
    assert!(!first.assets_built);
    assert!(!first.caches_built);
    assert!(first.collection_refreshed);
    assert!(first.settings_saved);
    assert!(first.warnings.contains(&"test notice".to_owned()));
    // Intact-cache fast path: no crash marker, no CLEANUP, no cache phases,
    // but the standard Temp seeds still run (42964–42985).
    assert!(!first.crash_marker_found);
    assert!(!first.crash_purged);
    assert!(first.cleanup_report.is_none());
    assert_eq!(first.res_cache_files_copied, 0);
    assert_eq!(
        first.seeds_copied,
        [SEED_POPULATION, SEED_DOCKLANDS, SEED_RESEARCH]
    );
    assert!(first.seed_source_dir.is_some());
    assert!(app_dir.join("AssetEditor.ini").is_file());
    assert_eq!(
        Settings::load(&app_dir).unwrap().settings.language,
        Language::English
    );

    // Second run: the ini written by INISAVE exists, F16 must be skipped.
    let plan_second = {
        let mut probe =
            StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
        probe.game_dir = Some(game.clone());
        plan_startup(&probe)
    };
    assert!(plan_second.ini_exists);
    assert!(!plan_second.show_ini_load);
    assert!(plan_second.cache_intact);
    let mut second = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    second.game_dir = Some(game.clone());
    second.headless = true;
    let outcome = run_startup(std::ptr::null_mut(), &second).expect("second run_startup");
    assert!(!outcome.cancelled);
    assert!(!outcome.ini_load_ran);
    assert_eq!(outcome.lang, Lang::English);
    assert!(!outcome.splash_shown);
    assert!(outcome.windows.title_splash.is_none());
    assert!(outcome.progress_phases.is_empty());
    assert!(!outcome.assets_built);
    assert!(!outcome.caches_built);
    assert!(outcome.collection_refreshed);
    assert!(outcome.settings_saved);
    assert!(!outcome.welcome_due);
    assert!(
        outcome.collection_path.as_deref() == Some(app_dir.join("bin/collection.xml").as_path())
    );
    assert!(app_dir.join("bin/collection.xml").is_file());
    // The first run wrote Temp/app_running and never exited, so the second
    // (headless, no seam) run sees the crash marker, shows no window, defaults
    // to No with a warning and keeps Temp; the intact-cache path skips CLEANUP
    // and the seeds already exist.
    assert!(outcome.crash_marker_found);
    assert!(!outcome.crash_prompt_shown);
    assert!(!outcome.crash_purged);
    assert!(outcome.cleanup_report.is_none());
    assert_eq!(outcome.res_cache_files_copied, 0);
    assert!(outcome.seeds_copied.is_empty());
    assert_eq!(outcome.warnings.len(), 1, "{:?}", outcome.warnings);
    assert!(outcome.warnings[0].contains("Temp/app_running exists from a previous run"));
    assert!(outcome.warnings[0].contains("headless"));

    // Pure helpers for app::run integration + report text.
    let mut launch = LaunchOptions {
        lang: Lang::German,
        ..LaunchOptions::default()
    };
    apply_startup_language(&mut launch, &outcome);
    assert_eq!(launch.lang, Lang::English);
    let lines = startup_report_lines(&outcome);
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("startup: app_dir="))
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("language: ui=English game=english"))
    );
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("result: cancelled=false ini_load_ran=false"))
    );
    assert!(lines.iter().any(|line| line.starts_with("collection: ")));
}

// ---------------------------------------------------------------------------
// 4. Splash + F38/F12/F39 overlays + MAKEASSETS + cache build (end to end)
// ---------------------------------------------------------------------------

#[test]
fn splash_progress_phases_and_synthetic_cache_build_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let app_dir = dir.path().join("app");
    let game = make_game(dir.path(), "game", false);
    write_makeassets_fixture(&app_dir);
    english_settings(&game).save(&app_dir).unwrap();

    let seen = RefCell::new(Vec::<StartupPhase>::new());
    let hook = |phase: &StartupPhase| seen.borrow_mut().push(phase.clone());
    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options.game_dir = Some(game.clone());
    options.lang = Lang::English;
    options.progress_hook = Some(&hook);

    let plan = plan_startup(&options);
    assert!(plan.ini_exists && !plan.show_ini_load);
    assert!(plan.show_splash);
    assert_eq!(plan.splash_background, "bigback3.bmp");
    assert!(plan.needs_asset_build && !plan.t_all_done);
    assert!(plan.caches_missing && !plan.cache_intact);
    assert!(!plan.needs_extraction);

    let outcome = run_startup(std::ptr::null_mut(), &options).expect("run_startup");
    assert!(!outcome.cancelled);
    assert!(!outcome.ini_load_ran);
    assert!(outcome.splash_shown);
    assert_eq!(outcome.lang, Lang::English);
    assert!(!outcome.needs_extraction);
    assert!(!outcome.extraction_ran);
    assert!(outcome.assets_built);
    assert!(outcome.caches_built);
    assert!(outcome.collection_refreshed);
    assert!(outcome.settings_saved);
    assert!(outcome.welcome_due, "startup does not write no_welcome");

    // Startup tail after the cache step: used GUIDs from the freshly written
    // Temp/guids.cache (CacheBuilder), valid-asset dictionary, intro skipped
    // or run against the sandbox game (intro=0 in the fixture), global images
    // and session names resolved from the read-only shipped resources.
    let used = outcome
        .used_guids_report
        .as_ref()
        .expect("used guid report");
    assert!(used.used_cache, "{used:?}");
    assert!(used.cache_entries >= 2, "{used:?}");
    assert!(outcome.used_guids.contains(&5010));
    assert!(outcome.used_guids.contains(&5011));
    assert!(outcome.valid_assets.count > 1000);
    assert!(outcome.valid_assets.contains("114330"));
    assert!(outcome.valid_assets.warnings.is_empty());
    assert_eq!(outcome.global_images.len(), 6);
    assert!(outcome.global_images.missing.is_empty());
    assert_eq!(outcome.session_names[0], DEFAULT_SESSION_NAME);
    assert!(outcome.session_names.len() > 2);
    assert!(!outcome.intro_installed);
    assert!(!outcome.intro_skipped);

    let summary = outcome.asset_summary.as_ref().expect("AssetSplit summary");
    assert_eq!(summary.assets_matched, 2);
    assert_eq!(summary.extracted_top_level, 2);
    assert_eq!(summary.merged_template_assets, 2);
    assert_eq!(summary.formatted_files, 2);
    assert_eq!(summary.collection_modops, 2);
    assert!(
        outcome.warnings.is_empty(),
        "unexpected warnings: {:?}",
        outcome.warnings
    );

    // Full-cache branch: CLEANUP() ran (empty app -> nothing to delete) and
    // the shipped res/cache files were copied into Temp; the standard Temp
    // seeds were populated from the read-only shipped EditorFiles.
    assert_eq!(outcome.cleanup_report, Some(CleanupReport::default()));
    let shipped_res = resources.res_dir.clone().expect("shipped res dir");
    let shipped_res_cache_files = fs::read_dir(shipped_res.join("cache"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .count();
    assert!(shipped_res_cache_files > 0);
    assert_eq!(outcome.res_cache_files_copied, shipped_res_cache_files);
    assert_eq!(
        outcome.seeds_copied,
        [SEED_POPULATION, SEED_DOCKLANDS, SEED_RESEARCH]
    );
    assert!(app_dir.join("Temp/Population").is_dir());
    assert!(
        app_dir
            .join("Temp/Docklands/601470 [Speicherstadt].xml")
            .is_file()
    );
    assert!(
        app_dir
            .join("Temp/Research/120244 [ResearchFeature].xml")
            .is_file()
    );

    // Exact observed/AutoIt phase order (consecutive duplicates collapsed).
    let mut deduped: Vec<&str> = Vec::new();
    for phase in &outcome.progress_phases {
        if deduped.last() != Some(&phase.main_text.as_str()) {
            deduped.push(phase.main_text.as_str());
        }
    }
    assert_eq!(
        deduped,
        [
            PHASE_EXTRACT_XML,
            PHASE_MERGE_TEMPLATES,
            PHASE_COMPLETE_INHERITANCES,
            PHASE_FORMAT_XML,
            PHASE_CLEANING_UP,
            PHASE_CREATING_CACHE,
            PHASE_READ_TEXTS,
            // CreateCache `addExternalMods(Temp)` scans the freshly seeded
            // Temp directories as mod folders and reports their names (the
            // original observed `Einwohner` for `Population`, translated by
            // GT; the raw folder name is `Population`).
            SEED_DOCKLANDS,
            SEED_POPULATION,
            SEED_RESEARCH,
            PHASE_CREATE_COLLECTION,
            PHASE_GETTING_READY,
        ]
    );
    let kinds: Vec<StartupPhaseKind> = outcome.progress_phases.iter().map(|p| p.kind).collect();
    assert_eq!(
        &kinds[..6],
        &[
            StartupPhaseKind::ExtractXml,
            StartupPhaseKind::MergeTemplates,
            StartupPhaseKind::CompleteInheritances,
            StartupPhaseKind::FormatXml,
            StartupPhaseKind::CleaningUp,
            StartupPhaseKind::CreatingCache,
        ]
    );
    assert_eq!(outcome.progress_phases[0].sub_text, "Reading assets.xml...");
    let text_phase = outcome
        .progress_phases
        .iter()
        .find(|phase| phase.kind == StartupPhaseKind::ReadTextObjects && phase.right_text == "2/2")
        .expect("Reading text objects... 2/2 status from CreateCache BuildLog");
    assert_eq!(text_phase.main_text, PHASE_READ_TEXTS);
    assert_eq!(text_phase.percent, Some(100));
    let collection_phase = outcome
        .progress_phases
        .iter()
        .find(|phase| phase.kind == StartupPhaseKind::CreateCollection && phase.right_text == "2/2")
        .expect("Creating collection... 2/2 status");
    assert_eq!(collection_phase.main_text, PHASE_CREATE_COLLECTION);
    assert_eq!(collection_phase.percent, Some(100));
    let last = outcome.progress_phases.last().expect("Getting ready phase");
    assert_eq!(last.kind, StartupPhaseKind::GettingReady);
    assert_eq!(last.main_text, PHASE_GETTING_READY);
    assert_eq!(last.percent, Some(100));
    assert_eq!(*seen.borrow(), outcome.progress_phases);

    // Overlay/splash windows were created and every handle is destroyed on return.
    assert_eq!(outcome.windows.progress.len(), 2);
    assert_eq!(outcome.windows.progress[0].kind, ProgressKind::Main);
    assert_eq!(outcome.windows.progress[1].kind, ProgressKind::Start);
    let title_hwnd = outcome
        .windows
        .title_splash
        .expect("F05 title splash handle");
    let wait_hwnd = outcome.windows.wait_splash.expect("F12 wait splash handle");
    for record in &outcome.windows.progress {
        assert_ne!(record.hwnd, 0);
        assert_eq!(
            unsafe { IsWindow(record.hwnd as HWND) },
            0,
            "progress window {:#x} must be destroyed",
            record.hwnd
        );
    }
    for hwnd in [title_hwnd, wait_hwnd] {
        assert_ne!(hwnd, 0);
        assert_eq!(
            unsafe { IsWindow(hwnd as HWND) },
            0,
            "splash window {hwnd:#x} must be destroyed"
        );
    }

    // Files written only below app_dir: _tAll/_done, _tAll xmls, caches, collection.
    let done_path = app_dir.join("EditorFiles/_tAll/_done");
    assert_eq!(fs::read(&done_path).unwrap(), T_ALL_DONE_CONTENT);
    let t_all_xmls = fs::read_dir(app_dir.join("EditorFiles/_tAll"))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
        })
        .count();
    assert_eq!(t_all_xmls, 2);
    for name in editor_cache_file_names("english") {
        assert!(
            app_dir.join("Temp").join(&name).is_file(),
            "missing Temp/{name}"
        );
    }
    assert_eq!(outcome.cache_files_written.len(), 11);
    assert!(
        outcome
            .cache_files_written
            .iter()
            .all(|path| path.starts_with(&app_dir))
    );
    assert_eq!(
        outcome.collection_path.as_deref(),
        Some(app_dir.join("bin/collection.xml").as_path())
    );
    assert!(app_dir.join("bin/collection.xml").is_file());
    assert!(app_dir.join("Temp/app_running").is_file());
    assert_eq!(
        fs::read(app_dir.join("Temp/app_running")).unwrap().len(),
        16
    );
    assert!(app_dir.join("AssetEditor.ini").is_file());

    // The read-only shipped distribution stays untouched.
    let shipped = resources
        .modtool_dir
        .clone()
        .expect("shipped ModTool dir discovered");
    assert!(!shipped.join("AssetEditor.ini").exists());
    assert!(!shipped.join("no_welcome").exists());
    assert!(!shipped.join("EditorFiles/_tAll").exists());
    assert!(!shipped.join("bin/collection.xml").exists());
    assert_eq!(
        fs::read_dir(shipped.join("Temp")).unwrap().count(),
        0,
        "shipped Temp must stay empty"
    );
    assert_eq!(
        fs::read_dir(shipped.join("source_xml")).unwrap().count(),
        0,
        "shipped source_xml must stay empty"
    );

    let report = startup_report_lines(&outcome);
    assert!(
        report.iter().any(|line| line
            == "phase: [extract-xml] Extracting XML data... | Reading assets.xml... |  | -")
    );
    assert!(
        report
            .iter()
            .any(|line| { line == "phase: [cleaning-up] Cleaning up... |  |  | -" })
    );
    assert!(
        report
            .iter()
            .any(|line| { line == "phase: [creating-cache] Creating cache... |  |  | -" })
    );
    assert!(
        report
            .iter()
            .any(|line| line.starts_with("makeassets: matched=2"))
    );
    assert!(
        report
            .iter()
            .any(|line| line.starts_with("cache_files: 11 ("))
    );
    assert!(report.iter().any(|line| line.starts_with(
        "cleanup: mod_wrappers_deleted=0 quick_files_deleted=0 cache_files_deleted=0"
    )));
    assert!(
        report
            .iter()
            .any(|line| line.starts_with("seeds: copied=Population,Docklands,Research source="))
    );
}

// ---------------------------------------------------------------------------
// 5. Missing/unreadable game data is reported honestly
// ---------------------------------------------------------------------------

#[test]
fn run_startup_reports_missing_game_data_honestly() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let app = dir.path().join("app-missing");
    let game_missing = make_game(dir.path(), "game-missing", false);
    fs::create_dir_all(&app).unwrap();
    english_settings(&game_missing).save(&app).unwrap();
    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app);
    options.game_dir = Some(game_missing.clone());
    options.headless = true;
    let plan = plan_startup(&options);
    assert!(plan.needs_extraction);
    assert!(!plan.extraction_available);
    let outcome = run_startup(std::ptr::null_mut(), &options).expect("run_startup");
    assert!(!outcome.cancelled);
    assert!(!outcome.ini_load_ran);
    assert!(!outcome.splash_shown);
    assert!(outcome.needs_extraction);
    assert!(!outcome.extraction_attempted);
    assert!(!outcome.extraction_ran);
    assert!(outcome.extraction_report.is_none());
    assert!(!outcome.assets_built);
    assert!(!outcome.caches_built);
    assert!(!outcome.collection_refreshed);
    assert!(!outcome.settings_saved);
    assert!(outcome.progress_phases.is_empty());
    assert!(!app.join("Temp/app_running").exists());
    assert!(!app.join("EditorFiles/_tAll").exists());
    assert!(!app.join("bin/collection.xml").exists());
    assert!(
        outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("RDA extraction required")
                && warning.contains("data0.rda")),
        "{:?}",
        outcome.warnings
    );
}

#[test]
fn run_startup_corrupt_rda_archive_fails_extraction_honestly() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let app = dir.path().join("app-corrupt");
    // `make_game(..., true)` writes a non-RDA `data0.rda` stub.
    let game_corrupt = make_game(dir.path(), "game-corrupt", true);
    fs::create_dir_all(&app).unwrap();
    english_settings(&game_corrupt).save(&app).unwrap();
    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app);
    options.game_dir = Some(game_corrupt.clone());
    options.headless = true;
    assert!(plan_startup(&options).extraction_available);
    let error = run_startup(std::ptr::null_mut(), &options).unwrap_err();
    assert!(
        error.contains("RDAEXTRACTFILE") && error.contains("data0.rda"),
        "{error}"
    );
    assert!(!app.join("source_xml/assets.xml").exists());
    assert!(!app.join("source_xml/texts_english.xml").exists());
    assert!(!app.join("Temp/app_running").exists());
    assert!(!app.join("EditorFiles/_tAll").exists());
    assert!(!app.join("bin/collection.xml").exists());
}

// ---------------------------------------------------------------------------
// 6. extract_rda_sources: winners, filter, moving, DDSTOPNG (synthetic RDA)
// ---------------------------------------------------------------------------

const OLD_ASSETS_XML: &str =
    r#"<Assets><Asset><Values><Standard><GUID>1</GUID></Standard></Asset></Assets>"#;

#[test]
fn extract_rda_sources_selects_winners_filters_and_converts_ui_dds() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let game = make_game(dir.path(), "game", false);
    let maindata = game.join("maindata");
    fs::create_dir_all(&maindata).unwrap();
    let dds = synthetic_dxt1_dds();
    fs::write(
        maindata.join("data0.rda"),
        rda_v22_archive(&[
            (
                "data/config/export/main/asset/assets.xml",
                OLD_ASSETS_XML.as_bytes(),
            ),
            (
                "data/config/gui/texts_english.xml",
                b"<TextExport><Texts></Texts></TextExport>",
            ),
            ("data/config/export/main/asset/obsolete.xml", b"<Obsolete/>"),
        ]),
    )
    .unwrap();
    fs::write(
        maindata.join("data1.rda"),
        rda_v22_archive(&[
            (
                "data/config/export/main/asset/assets.xml",
                ASSETS_XML.as_bytes(),
            ),
            (
                "data/config/export/main/asset/templates.xml",
                TEMPLATES_XML.as_bytes(),
            ),
            (
                "data/config/export/main/asset/properties.xml",
                PROPERTIES_XML.as_bytes(),
            ),
            (
                "data/config/export/main/asset/assets.xml.checksum",
                b"0123456789abcdef0123456789abcdef",
            ),
            (
                "data/config/gui/texts_english.xml",
                TEXTS_ENGLISH_XML.as_bytes(),
            ),
            ("data/graphics/models/ship.rdm", b"RDMDATA"),
            ("data/other/readme.txt", b"not matched"),
            (
                "data/ui/2kimages/main/3dicons/icon_test_0.dds",
                dds.as_slice(),
            ),
            (
                "data/ui/2kimages/main/3dicons/icon_test_1.dds",
                b"mip-level-1".as_slice(),
            ),
        ]),
    )
    .unwrap();

    let mut phases: Vec<StartupPhase> = Vec::new();
    let report = extract_rda_sources(&game, &app, TextureQuality::Good, &mut |phase| {
        phases.push(phase.clone());
    })
    .expect("extract_rda_sources");

    assert_eq!(report.matched_entries, 8);
    assert_eq!(report.extracted_files, 8);
    assert_eq!(report.archives, vec!["data1.rda"]);
    assert_eq!(report.archives_scanned, 2);
    assert_eq!(
        report.moved_xml_files,
        vec![
            "assets.xml",
            "properties.xml",
            "templates.xml",
            "texts_english.xml"
        ]
    );
    assert_eq!(report.dds_converted, 1);
    assert_eq!(report.dds_failures, 0, "{:?}", report.dds_warnings);
    assert!(report.dds_warnings.is_empty());
    assert_eq!(
        report.extracted_bytes,
        (ASSETS_XML.len()
            + TEMPLATES_XML.len()
            + PROPERTIES_XML.len()
            + 32
            + TEXTS_ENGLISH_XML.len()
            + "RDMDATA".len()
            + dds.len()
            + "mip-level-1".len()) as u64
    );

    // Winners from data1.rda, not the overridden data0.rda copies.
    assert_eq!(
        fs::read_to_string(app.join("source_xml/assets.xml")).unwrap(),
        ASSETS_XML
    );
    assert_eq!(
        fs::read_to_string(app.join("source_xml/templates.xml")).unwrap(),
        TEMPLATES_XML
    );
    assert_eq!(
        fs::read_to_string(app.join("source_xml/properties.xml")).unwrap(),
        PROPERTIES_XML
    );
    assert_eq!(
        fs::read_to_string(app.join("source_xml/texts_english.xml")).unwrap(),
        TEXTS_ENGLISH_XML
    );
    // Only .xml files move; the checksum stays in modgraphics (observed run).
    assert!(!app.join("source_xml/assets.xml.checksum").exists());
    assert_eq!(
        fs::read(app.join("modgraphics/data/config/export/main/asset/assets.xml.checksum"))
            .unwrap(),
        b"0123456789abcdef0123456789abcdef"
    );
    assert_eq!(
        fs::read(app.join("modgraphics/data/graphics/models/ship.rdm")).unwrap(),
        b"RDMDATA"
    );
    assert!(!app.join("modgraphics/data/other/readme.txt").exists());
    assert!(
        !app.join("modgraphics/data/config/export/main/asset/obsolete.xml")
            .exists()
    );
    // DDSTOPNG: icon_test_0.dds -> icon_test.png, _1.dds mip deleted.
    let png = app.join("modgraphics/data/ui/2kimages/main/3dicons/icon_test.png");
    let png_bytes = fs::read(&png).expect("converted UI icon PNG");
    assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    let ui_dir = app.join("modgraphics/data/ui/2kimages/main/3dicons");
    assert!(!ui_dir.join("icon_test_0.dds").exists());
    assert!(!ui_dir.join("icon_test_1.dds").exists());

    // Progress phases: exact labels in order, with real per-step counts.
    let main_texts: Vec<&str> = phases
        .iter()
        .map(|phase| phase.main_text.as_str())
        .collect();
    let mut deduped: Vec<&str> = Vec::new();
    for text in main_texts {
        if deduped.last() != Some(&text) {
            deduped.push(text);
        }
    }
    assert_eq!(
        deduped,
        [
            PHASE_RDA_EXTRACT,
            PHASE_RDA_MODELS,
            PHASE_RDA_MOVING,
            PHASE_CREATING_ICONS,
        ]
    );
    assert_eq!(phases[0].kind, StartupPhaseKind::ExtractRda);
    assert_eq!(phases[0].sub_text, "Extracting from data1.rda");
    assert!(
        phases
            .iter()
            .any(|phase| phase.main_text == PHASE_RDA_MODELS
                && phase.sub_text == "Extracting from RDAs... (1/2)"
                && phase.percent == Some(50))
    );
    assert!(
        phases
            .iter()
            .any(|phase| phase.main_text == PHASE_RDA_MODELS
                && phase.sub_text == "Extracting from RDAs... (2/2)"
                && phase.percent == Some(100))
    );
    assert!(
        phases
            .iter()
            .any(|phase| phase.main_text == PHASE_RDA_MOVING && phase.percent == Some(100))
    );
    assert!(
        phases
            .iter()
            .any(|phase| phase.kind == StartupPhaseKind::DdsToPng
                && phase.main_text == PHASE_CREATING_ICONS
                && phase.sub_text == PHASE_SORTING_FILES)
    );
    assert!(
        phases
            .iter()
            .any(|phase| phase.kind == StartupPhaseKind::DdsToPng
                && phase.main_text == PHASE_CREATING_ICONS
                && phase.sub_text == PHASE_CONVERTING_ICONS
                && phase.percent == Some(100))
    );
}

// ---------------------------------------------------------------------------
// 7. Full run_startup with a synthetic RDA: extraction -> MAKEASSETS -> caches
// ---------------------------------------------------------------------------

#[test]
fn run_startup_extracts_synthetic_rda_then_builds_makeassets_and_caches() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let game = make_game(dir.path(), "game", false);
    let maindata = game.join("maindata");
    fs::create_dir_all(&maindata).unwrap();
    fs::write(
        maindata.join("data0.rda"),
        rda_v22_archive(&[
            (
                "data/config/export/main/asset/assets.xml",
                ASSETS_XML.as_bytes(),
            ),
            (
                "data/config/export/main/asset/templates.xml",
                TEMPLATES_XML.as_bytes(),
            ),
            (
                "data/config/export/main/asset/properties.xml",
                PROPERTIES_XML.as_bytes(),
            ),
            (
                "data/config/gui/texts_english.xml",
                TEXTS_ENGLISH_XML.as_bytes(),
            ),
        ]),
    )
    .unwrap();
    let app = dir.path().join("app");
    english_settings(&game).save(&app).unwrap();

    let seen = RefCell::new(Vec::<StartupPhase>::new());
    let hook = |phase: &StartupPhase| seen.borrow_mut().push(phase.clone());
    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app);
    options.game_dir = Some(game.clone());
    options.lang = Lang::English;
    options.progress_hook = Some(&hook);

    let plan = plan_startup(&options);
    assert!(!plan.show_ini_load);
    assert!(plan.show_splash);
    assert_eq!(plan.splash_background, "bigback4.bmp");
    assert!(plan.needs_extraction && plan.extraction_available);
    assert!(plan.needs_asset_build);
    assert!(plan.caches_missing && !plan.cache_intact);

    let outcome = run_startup(std::ptr::null_mut(), &options).expect("run_startup");
    assert!(!outcome.cancelled);
    assert!(!outcome.ini_load_ran);
    assert!(outcome.splash_shown);
    assert_eq!(outcome.lang, Lang::English);
    assert!(outcome.extraction_attempted);
    assert!(outcome.extraction_ran);
    assert!(!outcome.needs_extraction);
    let extraction = outcome
        .extraction_report
        .as_ref()
        .expect("extraction report");
    assert_eq!(extraction.matched_entries, 4);
    assert_eq!(extraction.extracted_files, 4);
    assert_eq!(extraction.archives, vec!["data0.rda"]);
    assert_eq!(extraction.archives_scanned, 1);
    assert_eq!(
        extraction.moved_xml_files,
        vec![
            "assets.xml",
            "properties.xml",
            "templates.xml",
            "texts_english.xml"
        ]
    );
    assert_eq!(extraction.dds_converted, 0);
    assert!(outcome.assets_built);
    assert!(outcome.caches_built);
    assert!(outcome.collection_refreshed);
    assert!(outcome.settings_saved);
    assert!(outcome.welcome_due);
    assert!(
        outcome.warnings.is_empty(),
        "unexpected warnings: {:?}",
        outcome.warnings
    );
    let summary = outcome.asset_summary.as_ref().expect("AssetSplit summary");
    assert_eq!(summary.assets_matched, 2);
    assert_eq!(summary.extracted_top_level, 2);
    assert_eq!(summary.formatted_files, 2);
    assert_eq!(summary.collection_modops, 2);

    // Exact phase order across extraction, MAKEASSETS and cache build.
    let mut deduped: Vec<&str> = Vec::new();
    for phase in &outcome.progress_phases {
        if deduped.last() != Some(&phase.main_text.as_str()) {
            deduped.push(phase.main_text.as_str());
        }
    }
    assert_eq!(
        deduped,
        [
            PHASE_RDA_EXTRACT,
            PHASE_RDA_MODELS,
            PHASE_RDA_MOVING,
            PHASE_EXTRACT_XML,
            PHASE_MERGE_TEMPLATES,
            PHASE_COMPLETE_INHERITANCES,
            PHASE_FORMAT_XML,
            PHASE_CLEANING_UP,
            PHASE_CREATING_CACHE,
            PHASE_READ_TEXTS,
            SEED_DOCKLANDS,
            SEED_POPULATION,
            SEED_RESEARCH,
            PHASE_CREATE_COLLECTION,
            PHASE_GETTING_READY,
        ]
    );
    assert!(outcome.progress_phases.iter().any(|phase| {
        phase.kind == StartupPhaseKind::ExtractRda
            && phase.sub_text == "Extracting from RDAs... (1/1)"
            && phase.percent == Some(100)
    }));
    assert_eq!(outcome.cleanup_report, Some(CleanupReport::default()));
    assert!(outcome.res_cache_files_copied > 0);
    assert_eq!(
        outcome.seeds_copied,
        [SEED_POPULATION, SEED_DOCKLANDS, SEED_RESEARCH]
    );
    assert_eq!(*seen.borrow(), outcome.progress_phases);

    // Windows: title splash + two F38 (RDA, MAKEASSETS) + F12 wait + F39 bar,
    // every handle destroyed before run_startup returned.
    assert_eq!(outcome.windows.progress.len(), 3);
    let kinds: Vec<ProgressKind> = outcome
        .windows
        .progress
        .iter()
        .map(|record| record.kind)
        .collect();
    assert_eq!(
        kinds,
        [ProgressKind::Main, ProgressKind::Main, ProgressKind::Start]
    );
    let title_hwnd = outcome.windows.title_splash.expect("title splash handle");
    let wait_hwnd = outcome.windows.wait_splash.expect("wait splash handle");
    let mut handles = vec![title_hwnd, wait_hwnd];
    handles.extend(outcome.windows.progress.iter().map(|record| record.hwnd));
    for hwnd in handles {
        assert_ne!(hwnd, 0);
        assert_eq!(
            unsafe { IsWindow(hwnd as HWND) },
            0,
            "startup window {hwnd:#x} must be destroyed"
        );
    }

    // Outputs live below the writable app_dir only.
    assert_eq!(
        fs::read_to_string(app.join("source_xml/assets.xml")).unwrap(),
        ASSETS_XML
    );
    assert!(app.join("source_xml/templates.xml").is_file());
    assert!(app.join("source_xml/properties.xml").is_file());
    assert_eq!(
        fs::read_to_string(app.join("source_xml/texts_english.xml")).unwrap(),
        TEXTS_ENGLISH_XML
    );
    assert_eq!(
        fs::read(app.join("EditorFiles/_tAll/_done")).unwrap(),
        T_ALL_DONE_CONTENT
    );
    for name in editor_cache_file_names("english") {
        assert!(app.join("Temp").join(&name).is_file(), "missing {name}");
    }
    assert_eq!(outcome.cache_files_written.len(), 11);
    assert!(app.join("bin/collection.xml").is_file());
    assert_eq!(
        outcome.collection_path.as_deref(),
        Some(app.join("bin/collection.xml").as_path())
    );
    assert!(app.join("Temp/app_running").is_file());
    let texts_cache_name = &editor_cache_file_names("english")[0];
    assert_eq!(texts_cache_name, "texts_English.cache");
    let texts_cache = fs::read_to_string(app.join("Temp").join(texts_cache_name)).unwrap();
    assert!(texts_cache.contains("5010->Product"), "{texts_cache}");
    let shipped = resources
        .modtool_dir
        .clone()
        .expect("shipped ModTool dir discovered");
    assert!(!shipped.join("AssetEditor.ini").exists());
    assert!(!shipped.join("no_welcome").exists());
    assert!(!shipped.join("EditorFiles/_tAll").exists());
    assert!(!shipped.join("bin/collection.xml").exists());
    assert_eq!(fs::read_dir(shipped.join("Temp")).unwrap().count(), 0);
    assert_eq!(fs::read_dir(shipped.join("source_xml")).unwrap().count(), 0);

    let report = startup_report_lines(&outcome);
    assert!(
        report
            .iter()
            .any(|line| line.starts_with("rda_extraction: matched=4"))
    );
    assert!(report.iter().any(|line| {
        line.contains("needs_extraction=false extraction_attempted=true extraction_ran=true")
    }));
}

// ---------------------------------------------------------------------------
// 8. Full cache branch: CLEANUP + res/cache seed + phase order (42993–43024)
// ---------------------------------------------------------------------------

#[test]
fn full_cache_build_cleans_wrappers_and_copies_res_cache_before_cache_phases() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let app_dir = dir.path().join("app");
    let game = make_game(dir.path(), "game", false);
    write_makeassets_fixture(&app_dir);
    english_settings(&game).save(&app_dir).unwrap();

    // Pre-existing generated wrappers (EditorFiles root + a subfolder that
    // MAKEASSETS does not touch), a non-wrapper and Temp quick/cache files.
    write_str(
        &app_dir,
        "EditorFiles/1400000001 [Root_MOD].xml",
        "<ModOps/>",
    );
    write_str(
        &app_dir,
        "EditorFiles/_customMODs/1400000002 [Stale_MOD].xml",
        "<ModOps/>",
    );
    write_str(&app_dir, "EditorFiles/_customMODs/keep.xml", "<ModOps/>");
    fs::create_dir_all(app_dir.join("Temp")).unwrap();
    fs::write(app_dir.join("Temp/products.quick"), "q").unwrap();
    fs::write(app_dir.join("Temp/old.cache"), "c").unwrap();
    fs::write(app_dir.join("Temp/keep.txt"), "keep").unwrap();

    let seen = RefCell::new(Vec::<StartupPhase>::new());
    let hook = |phase: &StartupPhase| seen.borrow_mut().push(phase.clone());
    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options.game_dir = Some(game.clone());
    options.lang = Lang::English;
    options.headless = true;
    options.progress_hook = Some(&hook);

    let plan = plan_startup(&options);
    assert!(plan.caches_missing && !plan.cache_intact);
    assert!(plan.needs_asset_build);

    let outcome = run_startup(std::ptr::null_mut(), &options).expect("run_startup");
    assert!(outcome.assets_built && outcome.caches_built);
    assert!(
        outcome.warnings.is_empty(),
        "unexpected warnings: {:?}",
        outcome.warnings
    );
    let cleanup = outcome.cleanup_report.as_ref().expect("cleanup report");
    // Two pre-existing *_MOD].xml wrappers, one quick file and one cache file
    // were deleted by CLEANUP(); Temp/keep.txt and the non-wrapper stay.
    assert_eq!(cleanup.mod_wrappers_deleted, 2);
    assert_eq!(cleanup.quick_files_deleted, 1);
    assert_eq!(cleanup.cache_files_deleted, 1);
    assert!(cleanup.warnings.is_empty(), "{:?}", cleanup.warnings);
    assert!(
        !app_dir
            .join("EditorFiles/1400000001 [Root_MOD].xml")
            .exists()
    );
    assert!(
        !app_dir
            .join("EditorFiles/_customMODs/1400000002 [Stale_MOD].xml")
            .exists()
    );
    assert!(app_dir.join("EditorFiles/_customMODs/keep.xml").is_file());
    assert!(!app_dir.join("Temp/products.quick").exists());
    assert!(!app_dir.join("Temp/old.cache").exists());
    assert!(app_dir.join("Temp/keep.txt").is_file());

    // res/cache/*.* was copied into Temp (42995) before CreateCache rewrote
    // the eleven cache files.
    let shipped_res = resources.res_dir.clone().expect("shipped res dir");
    let shipped_caches: Vec<String> = fs::read_dir(shipped_res.join("cache"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(!shipped_caches.is_empty());
    assert_eq!(outcome.res_cache_files_copied, shipped_caches.len());
    for name in &shipped_caches {
        assert!(
            app_dir.join("Temp").join(name).is_file(),
            "missing Temp/{name}"
        );
    }
    assert_eq!(outcome.cache_files_written.len(), 11);

    // Cache-build label order around CLEANUP: Cleaning up... -> Creating
    // cache... -> Reading text objects... -> Creating collection... ->
    // Getting ready....
    let labels: Vec<&str> = outcome
        .progress_phases
        .iter()
        .map(|phase| phase.main_text.as_str())
        .collect();
    let cleaning = labels
        .iter()
        .position(|label| *label == PHASE_CLEANING_UP)
        .expect("Cleaning up... phase");
    let creating = labels
        .iter()
        .position(|label| *label == PHASE_CREATING_CACHE)
        .expect("Creating cache... phase");
    let reading = labels
        .iter()
        .position(|label| *label == PHASE_READ_TEXTS)
        .expect("Reading text objects... phase");
    let collection = labels
        .iter()
        .position(|label| *label == PHASE_CREATE_COLLECTION)
        .expect("Creating collection... phase");
    let ready = labels
        .iter()
        .position(|label| *label == PHASE_GETTING_READY)
        .expect("Getting ready... phase");
    assert!(
        cleaning < creating && creating < reading && reading < collection && collection < ready,
        "{labels:?}"
    );
    assert_eq!(
        outcome.progress_phases[cleaning].kind,
        StartupPhaseKind::CleaningUp
    );
    assert_eq!(
        outcome.progress_phases[creating].kind,
        StartupPhaseKind::CreatingCache
    );
    assert_eq!(outcome.progress_phases[cleaning].percent, None);
    assert_eq!(outcome.progress_phases[creating].percent, None);
    // CreateCache scans the seeded Temp directories as external mod folders
    // and reports their names as `ModTool: ` progress rows (observed original:
    // `Einwohner` / `ModTool: `; raw name `Population`).
    let seed_statuses: Vec<&str> = outcome
        .progress_phases
        .iter()
        .filter(|phase| phase.kind == StartupPhaseKind::ModProgress)
        .map(|phase| phase.main_text.as_str())
        .collect();
    assert_eq!(
        seed_statuses,
        [SEED_DOCKLANDS, SEED_POPULATION, SEED_RESEARCH]
    );
    assert!(
        outcome
            .progress_phases
            .iter()
            .filter(|phase| phase.kind == StartupPhaseKind::ModProgress)
            .all(|phase| phase.sub_text == "ModTool: ")
    );
    assert_eq!(*seen.borrow(), outcome.progress_phases);
}

// ---------------------------------------------------------------------------
// 9. Crash recovery (42958–42963): YES purges Temp, NO keeps, absent = none
// ---------------------------------------------------------------------------

#[test]
fn crash_marker_yes_purges_sandbox_temp_reseeds_and_rebuilds_cache() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let game = make_game(dir.path(), "game", false);
    let app_dir = dir.path().join("app");
    write_makeassets_fixture(&app_dir);
    write_cache_intact_markers(&app_dir);
    english_settings(&game).save(&app_dir).unwrap();

    // Previous run left the crash marker, stale caches, quick files and seed
    // directories that the YES purge must remove together with Temp.
    fs::write(app_dir.join("Temp/app_running"), b"app is running\r\n").unwrap();
    for name in CACHE_INTACT_FILES {
        fs::write(app_dir.join("Temp").join(name), b"stale").unwrap();
    }
    write_str(&app_dir, "Temp/old.quick", "q");
    write_str(&app_dir, "Temp/stale.txt", "stale");
    write_str(&app_dir, "Temp/Population/old.txt", "old");
    write_str(&app_dir, "Temp/Docklands/old.txt", "old");
    write_str(&app_dir, "Temp/Research/old.txt", "old");
    write_str(
        &app_dir,
        "Temp/Docklands/data/modgraphics/icons/old.png",
        "old",
    );
    // Files outside Temp survive the purge.
    write_str(&app_dir, "outside.txt", "keep");

    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options.game_dir = Some(game.clone());
    options.lang = Lang::English;
    options.headless = true;
    options.crash_prompt_answer = Some(true);
    let plan = plan_startup(&options);
    assert!(plan.cache_intact);
    assert!(!plan.needs_asset_build);

    let outcome = run_startup(std::ptr::null_mut(), &options).expect("run_startup");
    assert!(outcome.crash_marker_found);
    assert!(!outcome.crash_prompt_shown);
    assert!(outcome.crash_purged);
    // Purging Temp invalidates CACHEINTACT, so the full cache build runs even
    // though the pre-run plan said the caches were intact.
    assert!(outcome.plan.cache_intact);
    assert!(outcome.caches_built);
    assert!(!outcome.assets_built);
    assert_eq!(outcome.cleanup_report, Some(CleanupReport::default()));
    assert!(outcome.res_cache_files_copied > 0);
    assert_eq!(
        outcome.seeds_copied,
        [SEED_POPULATION, SEED_DOCKLANDS, SEED_RESEARCH]
    );
    assert!(
        outcome.warnings.is_empty(),
        "unexpected warnings: {:?}",
        outcome.warnings
    );

    // Every stale Temp entry is gone; fresh seeds, caches and the marker exist.
    assert!(!app_dir.join("Temp/old.quick").exists());
    assert!(!app_dir.join("Temp/stale.txt").exists());
    assert!(!app_dir.join("Temp/Population/old.txt").exists());
    assert!(!app_dir.join("Temp/Docklands/old.txt").exists());
    assert!(!app_dir.join("Temp/Research/old.txt").exists());
    assert!(
        !app_dir
            .join("Temp/Docklands/data/modgraphics/icons/old.png")
            .exists()
    );
    assert!(app_dir.join("Temp/Population").is_dir());
    assert!(
        app_dir
            .join("Temp/Docklands/601470 [Speicherstadt].xml")
            .is_file()
    );
    assert!(
        app_dir
            .join("Temp/Research/120244 [ResearchFeature].xml")
            .is_file()
    );
    assert_eq!(
        fs::read(app_dir.join("Temp/app_running")).unwrap().len(),
        16
    );
    for name in CACHE_INTACT_FILES {
        let path = app_dir.join("Temp").join(name);
        assert!(path.is_file(), "missing rebuilt Temp/{name}");
        assert_ne!(
            fs::read(&path).unwrap(),
            b"stale",
            "Temp/{name} must be rebuilt after the purge"
        );
    }
    assert_eq!(outcome.cache_files_written.len(), 11);
    assert!(app_dir.join("outside.txt").is_file());

    let labels: Vec<&str> = outcome
        .progress_phases
        .iter()
        .map(|phase| phase.main_text.as_str())
        .collect();
    let cleaning = labels
        .iter()
        .position(|label| *label == PHASE_CLEANING_UP)
        .expect("Cleaning up... phase");
    let creating = labels
        .iter()
        .position(|label| *label == PHASE_CREATING_CACHE)
        .expect("Creating cache... phase");
    let reading = labels
        .iter()
        .position(|label| *label == PHASE_READ_TEXTS)
        .expect("Reading text objects... phase");
    assert!(cleaning < creating && creating < reading, "{labels:?}");
    assert!(!labels.contains(&PHASE_EXTRACT_XML));

    let report = startup_report_lines(&outcome);
    assert!(
        report
            .iter()
            .any(|line| line == "crash: marker_found=true prompt_shown=false purged=true")
    );
    assert_eq!(
        translate(Lang::German, CRASH_PROMPT_TEXT),
        "ModTool wurde nicht sauber beendet. Cache leeren?"
    );
    assert_eq!(
        translate(Lang::English, CRASH_PROMPT_TEXT),
        CRASH_PROMPT_TEXT
    );
}

#[test]
fn crash_marker_no_keeps_temp_and_absent_marker_never_purges() {
    let resources = resources();
    let game_dir = tempfile::tempdir().unwrap();
    let game = make_game(game_dir.path(), "game", false);

    // NO: marker present, explicit seam false (no headless default warning).
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("app");
    write_cache_intact_markers(&app_dir);
    english_settings(&game).save(&app_dir).unwrap();
    fs::write(app_dir.join("Temp/app_running"), b"app is running\r\n").unwrap();
    write_str(&app_dir, "Temp/keep.txt", "keep");
    write_str(&app_dir, "Temp/Population/keep.txt", "keep");
    write_str(&app_dir, "Temp/products.quick", "q");
    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options.game_dir = Some(game.clone());
    options.headless = true;
    options.crash_prompt_answer = Some(false);
    let outcome = run_startup(std::ptr::null_mut(), &options).expect("NO run_startup");
    assert!(outcome.crash_marker_found);
    assert!(!outcome.crash_prompt_shown);
    assert!(!outcome.crash_purged);
    // Intact-cache path: no CLEANUP, no cache phases, Temp stays untouched.
    assert!(outcome.cleanup_report.is_none());
    assert_eq!(outcome.res_cache_files_copied, 0);
    assert!(outcome.progress_phases.is_empty());
    assert!(!outcome.caches_built);
    assert!(
        outcome.warnings.is_empty(),
        "unexpected warnings: {:?}",
        outcome.warnings
    );
    assert!(app_dir.join("Temp/keep.txt").is_file());
    assert!(app_dir.join("Temp/Population/keep.txt").is_file());
    assert!(app_dir.join("Temp/products.quick").is_file());
    // Pre-existing Population is not reseeded; Docklands/Research are new.
    assert_eq!(outcome.seeds_copied, [SEED_DOCKLANDS, SEED_RESEARCH]);
    assert!(
        !app_dir
            .join("Temp/Population/1010343 [Bauernhaus].xml")
            .exists()
    );
    assert_eq!(
        fs::read(app_dir.join("Temp/app_running")).unwrap().len(),
        16
    );

    // Absent marker: the seam answer is not consulted and nothing is purged.
    let dir2 = tempfile::tempdir().unwrap();
    let app_dir2 = dir2.path().join("app");
    write_cache_intact_markers(&app_dir2);
    english_settings(&game).save(&app_dir2).unwrap();
    write_str(&app_dir2, "Temp/keep.txt", "keep");
    let mut options2 =
        StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir2);
    options2.game_dir = Some(game.clone());
    options2.headless = true;
    options2.crash_prompt_answer = Some(true);
    let outcome2 = run_startup(std::ptr::null_mut(), &options2).expect("absent marker run_startup");
    assert!(!outcome2.crash_marker_found);
    assert!(!outcome2.crash_prompt_shown);
    assert!(!outcome2.crash_purged);
    assert!(outcome2.cleanup_report.is_none());
    assert!(outcome2.progress_phases.is_empty());
    assert!(
        outcome2.warnings.is_empty(),
        "unexpected warnings: {:?}",
        outcome2.warnings
    );
    assert!(app_dir2.join("Temp/keep.txt").is_file());
    assert_eq!(
        outcome2.seeds_copied,
        [SEED_POPULATION, SEED_DOCKLANDS, SEED_RESEARCH]
    );
    assert_eq!(
        fs::read(app_dir2.join("Temp/app_running")).unwrap().len(),
        16
    );
}

// ---------------------------------------------------------------------------
// 10. Temp standard seeds (42964–42985): synthetic sources + missing sources
// ---------------------------------------------------------------------------

fn write_seed_source(root: &Path) {
    // Population (nested file proves recursive DirCopy semantics).
    write_str(
        root,
        "Population/1010343 [Bauernhaus].xml",
        "<Asset>population</Asset>",
    );
    write_str(root, "Population/sub/extra.xml", "<Asset>nested</Asset>");
    // TradeContractFeature (Docklands sources).
    write_str(
        root,
        "TradeContractFeature/601470 [Speicherstadt].xml",
        "<Asset>docklands</Asset>",
    );
    write_str(
        root,
        "TradeContractFeature/DocklandsTrigger.xml",
        "<Asset>trigger</Asset>",
    );
    write_str(
        root,
        "TradeContractFeature/131764 [TradeContractFeature].xml",
        "<Assets>plain</Assets>",
    );
    write_str(
        root,
        "TradeContractFeature/131764 [TradeContractFeatureBonus].xml",
        "<Assets>bonus</Assets>",
    );
    write_str(
        root,
        "TradeContractFeature/131769 [ImportTrader_Test_Unlock0].xml",
        "<Assets></Assets>",
    );
    write_str(
        root,
        "TradeContractFeature/data/config/gui/texts_german.xml",
        "<TextExport><Texts></Texts></TextExport>",
    );
    write_str(
        root,
        "TradeContractFeature/data/modgraphics/icons/trader.png",
        "PNGDATA",
    );
    write_str(
        root,
        "TradeContractFeature/config/optional.txt",
        "optional-config",
    );
    write_str(
        root,
        "TradeContractFeature/modgraphics/optional.png",
        "optional-gfx",
    );
    // Research sources.
    write_str(
        root,
        "GodlikeBonus/2000006004 [Godlike].xml",
        "<Asset>godlike-bonus</Asset>",
    );
    write_str(
        root,
        "Godlike/2000006004 [Godlike].xml",
        "<Asset>godlike-plain</Asset>",
    );
    write_str(
        root,
        "ProgressBalancing/191400 [Progress].xml",
        "<Asset>balance</Asset>",
    );
    write_str(
        root,
        "ResearchFeature/120244 [ResearchFeature].xml",
        "<Asset>research</Asset>",
    );
    write_str(
        root,
        "ResearchFeature/data/config/gui/texts_german.xml",
        "<TextExport><Texts></Texts></TextExport>",
    );
    write_str(
        root,
        "ResearchFeature/data/modgraphics/icons/research.png",
        "PNGDATA",
    );
}

#[test]
fn temp_seeds_copy_synthetic_sources_only_when_missing_and_warn_when_absent() {
    let resources = resources();
    let game_dir = tempfile::tempdir().unwrap();
    let game = make_game(game_dir.path(), "game", false);
    let dir = tempfile::tempdir().unwrap();
    let seed_root = dir.path().join("seed-EditorFiles");
    write_seed_source(&seed_root);

    let app_dir = dir.path().join("app");
    write_cache_intact_markers(&app_dir);
    english_settings(&game).save(&app_dir).unwrap();

    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options.game_dir = Some(game.clone());
    options.headless = true;
    options.seed_source_dir = Some(seed_root.clone());
    let plan = plan_startup(&options);
    assert!(plan.cache_intact);
    assert!(!plan.needs_asset_build);

    // Intact-cache path: seeds run, but CLEANUP / cache phases do not.
    let outcome = run_startup(std::ptr::null_mut(), &options).expect("seeded run_startup");
    assert!(outcome.plan.cache_intact);
    assert!(outcome.cleanup_report.is_none());
    assert!(!outcome.caches_built);
    assert!(outcome.progress_phases.is_empty());
    assert_eq!(
        outcome.seed_source_dir.as_deref(),
        Some(seed_root.as_path())
    );
    assert_eq!(
        outcome.seeds_copied,
        [SEED_POPULATION, SEED_DOCKLANDS, SEED_RESEARCH]
    );
    assert!(
        outcome.warnings.is_empty(),
        "unexpected warnings: {:?}",
        outcome.warnings
    );

    // Population copied recursively.
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/Population/1010343 [Bauernhaus].xml")).unwrap(),
        "<Asset>population</Asset>"
    );
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/Population/sub/extra.xml")).unwrap(),
        "<Asset>nested</Asset>"
    );
    // Docklands: RESTOREDOCKLANDS + RESTORETRADERS(-1) (bonus source) +
    // RESTORETRIGGERS(-1) + optional config/modgraphics folders.
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/Docklands/601470 [Speicherstadt].xml")).unwrap(),
        "<Asset>docklands</Asset>"
    );
    assert!(
        app_dir
            .join("Temp/Docklands/DocklandsTrigger.xml")
            .is_file()
    );
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/Docklands/131764 [TradeContractFeature].xml"))
            .unwrap(),
        "<Assets>bonus</Assets>"
    );
    assert!(
        app_dir
            .join("Temp/Docklands/131769 [ImportTrader_Test_Unlock0].xml")
            .is_file()
    );
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/Docklands/config/optional.txt")).unwrap(),
        "optional-config"
    );
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/Docklands/modgraphics/optional.png")).unwrap(),
        "optional-gfx"
    );
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/Docklands/data/modgraphics/icons/trader.png"))
            .unwrap(),
        "PNGDATA"
    );
    // Research: GodlikeBonus (default $G_BONUS_MOD_RESEARCH = 1),
    // ProgressBalancing, ResearchFeature + data tree.
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/Research/2000006004 [Godlike].xml")).unwrap(),
        "<Asset>godlike-bonus</Asset>"
    );
    assert!(
        app_dir
            .join("Temp/Research/191400 [Progress].xml")
            .is_file()
    );
    assert!(
        app_dir
            .join("Temp/Research/120244 [ResearchFeature].xml")
            .is_file()
    );
    assert!(
        app_dir
            .join("Temp/Research/data/config/gui/texts_german.xml")
            .is_file()
    );
    assert!(
        app_dir
            .join("Temp/Research/data/modgraphics/icons/research.png")
            .is_file()
    );
    // 42983–42984 modgraphics merges into the sandbox modgraphics folder.
    assert_eq!(
        fs::read_to_string(app_dir.join("modgraphics/data/modgraphics/icons/trader.png")).unwrap(),
        "PNGDATA"
    );
    assert_eq!(
        fs::read_to_string(app_dir.join("modgraphics/icons/research.png")).unwrap(),
        "PNGDATA"
    );

    // Second run: all seed directories exist, so nothing is copied again (new
    // source files are ignored, files removed from Temp stay removed). The
    // first run left Temp/app_running, so the headless default No warns.
    write_str(&seed_root, "Population/new.txt", "new");
    fs::remove_file(app_dir.join("Temp/Population/sub/extra.xml")).unwrap();
    let outcome2 = run_startup(std::ptr::null_mut(), &options).expect("second seeded run_startup");
    assert!(outcome2.seeds_copied.is_empty());
    assert!(!app_dir.join("Temp/Population/new.txt").exists());
    assert!(!app_dir.join("Temp/Population/sub/extra.xml").exists());
    assert!(
        app_dir
            .join("Temp/Population/1010343 [Bauernhaus].xml")
            .is_file()
    );
    assert!(outcome2.cleanup_report.is_none());
    assert!(outcome2.progress_phases.is_empty());
    assert!(
        outcome2
            .warnings
            .iter()
            .any(|warning| warning.contains("crash prompt skipped in headless mode")),
        "{:?}",
        outcome2.warnings
    );

    // Bonus flags off: picks TradeContractFeature.xml and Godlike/*.xml.
    let dir3 = tempfile::tempdir().unwrap();
    let app3 = dir3.path().join("app");
    write_cache_intact_markers(&app3);
    let mut plain = english_settings(&game);
    plain.docklands_bonus = false;
    plain.research_bonus = false;
    plain.save(&app3).unwrap();
    let mut options3 = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app3);
    options3.game_dir = Some(game.clone());
    options3.headless = true;
    options3.seed_source_dir = Some(seed_root.clone());
    let outcome3 =
        run_startup(std::ptr::null_mut(), &options3).expect("non-bonus seed run_startup");
    assert_eq!(
        outcome3.seeds_copied,
        [SEED_POPULATION, SEED_DOCKLANDS, SEED_RESEARCH]
    );
    assert!(
        outcome3.warnings.is_empty(),
        "unexpected warnings: {:?}",
        outcome3.warnings
    );
    assert_eq!(
        fs::read_to_string(app3.join("Temp/Docklands/131764 [TradeContractFeature].xml")).unwrap(),
        "<Assets>plain</Assets>"
    );
    assert_eq!(
        fs::read_to_string(app3.join("Temp/Research/2000006004 [Godlike].xml")).unwrap(),
        "<Asset>godlike-plain</Asset>"
    );

    // Missing seed sources: directories are created (source DirCreate order),
    // nothing is fabricated, and warnings name every absent source.
    let dir2 = tempfile::tempdir().unwrap();
    let empty_seed = dir2.path().join("empty-seed-EditorFiles");
    fs::create_dir_all(&empty_seed).unwrap();
    let app2 = dir2.path().join("app");
    write_cache_intact_markers(&app2);
    english_settings(&game).save(&app2).unwrap();
    let mut options2 = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app2);
    options2.game_dir = Some(game.clone());
    options2.headless = true;
    options2.seed_source_dir = Some(empty_seed);
    let outcome4 = run_startup(std::ptr::null_mut(), &options2).expect("missing-seed run_startup");
    assert_eq!(outcome4.seeds_copied, Vec::<String>::new());
    assert!(outcome4.cleanup_report.is_none());
    assert!(outcome4.progress_phases.is_empty());
    assert!(!outcome4.caches_built);
    assert!(
        outcome4
            .warnings
            .iter()
            .any(|warning| warning.starts_with("seed Population: source directory not found")),
        "{:?}",
        outcome4.warnings
    );
    assert!(
        outcome4
            .warnings
            .iter()
            .any(|warning| warning.starts_with("seed Docklands: source directory not found")),
        "{:?}",
        outcome4.warnings
    );
    assert!(
        outcome4
            .warnings
            .iter()
            .any(|warning| warning.starts_with("seed Research: source directory not found")),
        "{:?}",
        outcome4.warnings
    );
    assert!(
        outcome4
            .warnings
            .iter()
            .any(|warning| warning.contains("ResearchFeature/data not found")),
        "{:?}",
        outcome4.warnings
    );
    assert!(app2.join("Temp/Population").is_dir());
    assert!(app2.join("Temp/Docklands").is_dir());
    assert!(app2.join("Temp/Research").is_dir());
    assert_eq!(
        fs::read_dir(app2.join("Temp/Population")).unwrap().count(),
        0
    );
    assert_eq!(
        fs::read_dir(app2.join("Temp/Docklands")).unwrap().count(),
        0
    );
    assert_eq!(fs::read_dir(app2.join("Temp/Research")).unwrap().count(), 0);
    assert!(!app2.join("modgraphics").exists());
}

// ---------------------------------------------------------------------------
// 11. INITVALIDASSETS (44265–44282) + valid.cache rendering (61349–61354)
// ---------------------------------------------------------------------------

#[test]
fn init_valid_assets_builds_dictionary_from_xml_lists_mod_wrappers_and_texts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("EditorFiles");
    // Duplicate GUID with leading zeros, a line without a leading digit and a
    // blank line (skipped); Windows wildcard matching is case-insensitive.
    write_str(
        &root,
        "_lAssets/xml.list",
        "1010196 [Potatoes].xml\r\n 001010196 [Potatoes dup].xml\r\ngarbage\r\n\r\n1500000000 [Wood].xml\r\n",
    );
    write_str(
        &root,
        "_nested/sub/xml.LIST",
        "1500000001 [Widget_MOD].xml\n",
    );
    // UTF-16LE with BOM xml.list (legacy cache encoding).
    let utf16_list = "1500000002 [Umfeld].xml\r\n";
    let mut bytes = vec![0xFF, 0xFE];
    for unit in utf16_list.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::create_dir_all(root.join("_lUtf16")).unwrap();
    fs::write(root.join("_lUtf16/xml.list"), &bytes).unwrap();
    // _tAll: only *_MOD].xml filenames add GUIDs; only wrappers with a readable
    // Asset/Template contribute to the template histogram.
    write_str(
        &root,
        "_tAll/1500000000 [Wood MOD_MOD].xml",
        "<ModOps><ModOp GUID=\"1500000000\"><Asset><Template>Product</Template><Values><Standard><GUID>1500000000</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    write_str(
        &root,
        "_tAll/1500000003 [New MOD_MOD].xml",
        "<ModOps><ModOp GUID=\"1500000003\"><Asset><Template>FactoryBuilding7</Template></Asset></ModOp></ModOps>",
    );
    write_str(
        &root,
        "_tAll/1500000004 [Broken_MOD].xml",
        "<ModOps><ModOp>",
    );
    write_str(
        &root,
        "_tAll/1500000009 [Plain].xml",
        "<Asset><Template>Product</Template></Asset>",
    );
    write_str(
        dir.path(),
        "texts_english.xml",
        r#"<?xml version="1.0" encoding="utf-8"?>
<TextExport><Texts>
  <Text><GUID>1010196</GUID><Text>Potatoes</Text></Text>
  <Text><GUID>1500000003</GUID><Text>Neue Ware</Text></Text>
</Texts></TextExport>"#,
    );
    let texts = GameTexts::load(&dir.path().join("texts_english.xml")).unwrap();
    let report = init_valid_assets(&root, &texts);

    assert_eq!(report.roots, vec![root.clone()]);
    assert_eq!(report.xml_list_files, 3);
    // 3 + 1 + 1 = 5 GUID lines (duplicate counted in the raw entry count).
    assert_eq!(report.xml_list_entries, 5);
    assert_eq!(report.t_all_mod_files, 3);
    assert_eq!(report.count, 6);
    assert_eq!(report.count, report.assets.len());
    let guids: Vec<&str> = report.assets.iter().map(|a| a.guid.as_str()).collect();
    assert_eq!(
        guids,
        [
            "1010196",
            "1500000000",
            "1500000002",
            "1500000001",
            "1500000003",
            "1500000004"
        ]
    );
    let potatoes = &report.assets[0];
    assert_eq!(potatoes.name, "Potatoes");
    assert_eq!(potatoes.source, ValidAssetSource::XmlList);
    assert_eq!(potatoes.template, None);
    // Duplicate `_MOD].xml` wrapper for an xml.list GUID is ignored (first
    // occurrence wins), including its template.
    let wood = report
        .assets
        .iter()
        .find(|a| a.guid == "1500000000")
        .unwrap();
    assert_eq!(wood.source, ValidAssetSource::XmlList);
    assert_eq!(wood.template, None);
    assert_eq!(wood.name, "1500000000");
    let widget = report
        .assets
        .iter()
        .find(|a| a.guid == "1500000003")
        .unwrap();
    assert_eq!(widget.name, "Neue Ware");
    assert_eq!(widget.template.as_deref(), Some("FactoryBuilding7"));
    assert_eq!(widget.source, ValidAssetSource::ModWrapper);
    let broken = report
        .assets
        .iter()
        .find(|a| a.guid == "1500000004")
        .unwrap();
    assert_eq!(broken.template, None);
    assert_eq!(broken.source, ValidAssetSource::ModWrapper);
    assert!(!report.contains("1500000009"));
    assert!(!report.contains("0"));
    assert_eq!(report.text_for("1010196"), Some("Potatoes"));
    assert_eq!(report.text_for("1500000001"), Some("1500000001"));
    assert_eq!(report.text_for("9999999"), None);
    assert_eq!(report.templates.len(), 1);
    assert_eq!(report.templates.get("FactoryBuilding7"), Some(&1));
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    // CACHEFILES 61349–61354 `Temp/valid.cache` shape: GUID->Name, CRLF.
    assert_eq!(
        render_valid_cache(&report),
        "1010196->Potatoes\r\n\
         1500000000->1500000000\r\n\
         1500000002->1500000002\r\n\
         1500000001->1500000001\r\n\
         1500000003->Neue Ware\r\n\
         1500000004->1500000004\r\n"
    );
    assert_eq!(report.valid_cache_text(), render_valid_cache(&report));

    // Multiple roots in priority order (startup: sandbox then shipped):
    // first-seen GUID wins, later-root lists/wrappers only add new GUIDs.
    let shipped_root = dir.path().join("shipped-EditorFiles");
    write_str(
        &shipped_root,
        "_lAssets/xml.list",
        "1010196 [Other].xml\r\n1500000000 [Wood2].xml\r\n",
    );
    // Wrapper-only GUID (not in any xml.list): added with its template.
    write_str(
        &shipped_root,
        "_tAll/1500000005 [Extra_MOD].xml",
        "<Asset><Template>GuildhouseItem</Template></Asset>",
    );
    let merged = init_valid_assets_from_roots(&[&root, &shipped_root], &texts);
    assert_eq!(merged.roots, vec![root.clone(), shipped_root.clone()]);
    assert_eq!(merged.count, 7);
    assert_eq!(merged.xml_list_files, 4);
    assert_eq!(merged.xml_list_entries, 7);
    assert_eq!(merged.t_all_mod_files, 4);
    assert_eq!(merged.text_for("1010196"), Some("Potatoes"));
    let extra = merged
        .assets
        .iter()
        .find(|a| a.guid == "1500000005")
        .unwrap();
    assert_eq!(extra.name, "1500000005");
    assert_eq!(extra.template.as_deref(), Some("GuildhouseItem"));
    assert_eq!(merged.templates.get("GuildhouseItem"), Some(&1));

    // Missing root: empty dictionary, no fabricated entries or warnings.
    let missing = init_valid_assets(&dir.path().join("missing"), &texts);
    assert_eq!(missing.count, 0);
    assert!(missing.assets.is_empty());
    assert!(missing.warnings.is_empty());
    assert_eq!(render_valid_cache(&missing), "");
    assert!(missing.valid_cache_text().is_empty());
}

// ---------------------------------------------------------------------------
// 12. GETUSEDGUIDSFROMCACHE (57416–57428) + GETUSEDGUIDS (57429–57458)
// ---------------------------------------------------------------------------

#[test]
fn get_used_guids_from_cache_merges_cache_reserved_docklands_and_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    fs::create_dir_all(app.join("Temp")).unwrap();
    // Cache: two valid GUIDs, a duplicated line with padding, a blank line
    // (ignored without count) and garbage (counted as skipped).
    fs::write(
        app.join("Temp/guids.cache"),
        "1400000001\r\n1500000002\r\n 1500000002 \r\n\r\nnot-a-guid\r\n",
    )
    .unwrap();
    write_str(
        &app,
        "Temp/Docklands/data/config/gui/texts_german.xml",
        r#"<TextExport><Texts>
  <Text><GUID>1400000003</GUID><Text>A</Text></Text>
  <Text><GUID>1300000000</GUID><Text>Old</Text></Text>
  <Text><GUID>1400000004</GUID><Text>B</Text></Text>
</Texts></TextExport>"#,
    );
    let report = get_used_guids_from_cache_with(&app, "texts_german.xml", DEFAULT_BASE_GUID);
    assert_eq!(report.cache_path, app.join("Temp/guids.cache"));
    assert!(report.cache_present);
    assert!(report.used_cache);
    assert!(!report.fallback());
    assert_eq!(report.cache_entries, 2);
    assert_eq!(report.skipped_cache_lines, 2);
    assert_eq!(report.reserved_guids, RESERVED_USED_GUID_COUNT);
    assert_eq!(report.reserved_guids, 19);
    assert_eq!(
        report.docklands_texts,
        Some(app.join("Temp/Docklands/data/config/gui/texts_german.xml"))
    );
    assert_eq!(report.docklands_guids, 2);
    assert_eq!(report.used_guids.len(), 2 + 19 + 2);
    assert!(report.used_guids.windows(2).all(|pair| pair[0] < pair[1]));
    for expected in [
        1_400_000_001u32,
        1_500_000_002,
        1_400_000_003,
        1_400_000_004,
        1_700_009_001,
        1_700_009_012,
        2_000_006_000,
        2_000_006_004,
        1_620_000_100,
        1_620_000_105,
    ] {
        assert!(report.used_guids.contains(&expected), "missing {expected}");
    }
    assert!(!report.used_guids.contains(&1_300_000_000));
    assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
    assert!(report.warnings[0].contains("skipped 2 invalid/duplicate line(s)"));

    // One-argument helper: default English Docklands texts (absent -> 0) and
    // default base GUID.
    let default_helper = get_used_guids_from_cache(&app);
    assert_eq!(default_helper.docklands_texts, None);
    assert_eq!(default_helper.docklands_guids, 0);
    assert_eq!(default_helper.used_guids.len(), 2 + 19);
    assert_eq!(
        default_helper.warnings.len(),
        1,
        "{:?}",
        default_helper.warnings
    );
    assert!(default_helper.warnings[0].contains("skipped 2"));

    // Higher configured base GUID filters the Docklands texts, cache entries
    // and reservations are unchanged (legacy defect fix).
    write_str(
        &app,
        "Temp/Docklands/data/config/gui/texts_english.xml",
        "<TextExport><Texts><Text><GUID>1400000005</GUID><Text>C</Text></Text></Texts></TextExport>",
    );
    let high = get_used_guids_from_cache_with(&app, "texts_english.xml", 1_500_000_000);
    assert_eq!(high.docklands_guids, 0);
    assert!(!high.used_guids.contains(&1_400_000_005));
    assert!(high.used_guids.contains(&1_400_000_001));
    assert_eq!(high.used_guids.len(), 2 + 19);

    // Missing cache -> GETUSEDGUIDS(0) fallback (reserved + Docklands texts).
    let app2 = dir.path().join("app2");
    fs::create_dir_all(app2.join("Temp")).unwrap();
    write_str(
        &app2,
        "Temp/Docklands/data/config/gui/texts_english.xml",
        "<TextExport><Texts><Text><GUID>1400000005</GUID><Text>C</Text></Text></Texts></TextExport>",
    );
    let fallback = get_used_guids_from_cache(&app2);
    assert_eq!(fallback.cache_path, app2.join("Temp/guids.cache"));
    assert!(!fallback.cache_present);
    assert!(!fallback.used_cache);
    assert!(fallback.fallback());
    assert_eq!(fallback.cache_entries, 0);
    assert_eq!(fallback.skipped_cache_lines, 0);
    assert_eq!(fallback.reserved_guids, 19);
    assert_eq!(fallback.docklands_guids, 1);
    assert_eq!(fallback.used_guids.len(), 20);
    assert!(fallback.used_guids.contains(&1_400_000_005));
    assert!(fallback.used_guids.contains(&1_700_009_001));
    assert!(!fallback.used_guids.contains(&1_400_000_001));
    assert!(fallback.warnings.is_empty(), "{:?}", fallback.warnings);

    // Empty cache file: present but no usable GUIDs -> seeded fallback, quiet
    // (matches the empty marker files used by the intact-cache fixtures).
    let app3 = dir.path().join("app3");
    fs::create_dir_all(app3.join("Temp")).unwrap();
    fs::write(app3.join("Temp/guids.cache"), b"").unwrap();
    let empty = get_used_guids_from_cache(&app3);
    assert!(empty.cache_present);
    assert!(!empty.used_cache);
    assert_eq!(empty.cache_entries, 0);
    assert_eq!(empty.skipped_cache_lines, 0);
    assert_eq!(empty.used_guids.len(), 19);
    assert!(empty.warnings.is_empty(), "{:?}", empty.warnings);

    // Garbage-only cache: fallback + honest warning.
    fs::write(app3.join("Temp/guids.cache"), "nope\r\n-5\r\n0\r\n").unwrap();
    let garbage = get_used_guids_from_cache(&app3);
    assert!(garbage.cache_present);
    assert!(!garbage.used_cache);
    assert_eq!(garbage.skipped_cache_lines, 3);
    assert_eq!(garbage.used_guids.len(), 19);
    assert_eq!(garbage.warnings.len(), 1, "{:?}", garbage.warnings);
    assert!(garbage.warnings[0].contains("contained no valid GUIDs"));
}

// ---------------------------------------------------------------------------
// 13. INSTALLINTRO / UNINSTALLINTRO (43048–43052, 74484–74494)
// ---------------------------------------------------------------------------

fn write_intro_source(app: &Path) {
    write_str(
        app,
        "res/ModToolLogo/modtool.tag",
        "[ModTool]\nType=Intro\n",
    );
    write_str(app, "res/ModToolLogo/modtool.desc", "ModTool intro");
    write_str(
        app,
        "res/ModToolLogo/data/config/export/main/asset/assets.xml",
        "<ModOps/>",
    );
    write_str(
        app,
        "res/ModToolLogo/data/ui/video/intro_vid.bik",
        "BIKDATA",
    );
}

#[test]
fn startup_intro_installs_and_uninstalls_into_sandbox_game_with_settings_flag() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let shipped = resources
        .modtool_dir
        .clone()
        .expect("shipped ModTool dir discovered");
    let shipped_logo = resources.res_dir.as_ref().unwrap().join("ModToolLogo");
    let shipped_assets = shipped_logo.join("data/config/export/main/asset/assets.xml");
    let shipped_video = shipped_logo.join("data/ui/video/intro_vid.bik");
    let shipped_video_len = fs::metadata(&shipped_video).unwrap().len();

    // Default mode (no intro_target_dir seam): the configured sandbox game
    // folder (options.game_dir) is the $GGANNOPATH equivalent.
    let game = make_game(dir.path(), "game", false);
    let app_dir = dir.path().join("app");
    write_cache_intact_markers(&app_dir);
    let mut settings = english_settings(&game);
    settings.intro = true;
    settings.save(&app_dir).unwrap();
    write_intro_source(&app_dir);

    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options.game_dir = Some(game.clone());
    options.headless = true;
    options.crash_prompt_answer = Some(false);
    let outcome = run_startup(std::ptr::null_mut(), &options).expect("intro install run_startup");
    assert!(outcome.intro_installed);
    assert!(!outcome.intro_skipped);
    let intro = outcome.intro_outcome.as_ref().expect("intro outcome");
    assert_eq!(intro.action, IntroAction::Install);
    assert!(intro.copied);
    assert_eq!(intro.installed_dir, game.join("mods/ModToolLogo"));
    assert!(intro.removed.is_empty());
    assert!(!intro.video_removed);
    let installed = game.join("mods/ModToolLogo");
    assert_eq!(
        fs::read_to_string(installed.join("data/config/export/main/asset/assets.xml")).unwrap(),
        "<ModOps/>"
    );
    assert_eq!(
        fs::read_to_string(installed.join("data/ui/video/intro_vid.bik")).unwrap(),
        "BIKDATA"
    );
    assert_eq!(
        fs::read_to_string(installed.join("modtool.tag")).unwrap(),
        "[ModTool]\nType=Intro\n"
    );
    assert_eq!(
        fs::read_to_string(installed.join("modtool.desc")).unwrap(),
        "ModTool intro"
    );
    // Source stays in the sandbox app dir; warnings are clean.
    assert!(
        app_dir
            .join("res/ModToolLogo/data/ui/video/intro_vid.bik")
            .is_file()
    );
    assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);

    // Second run with the intro already installed: idempotent (copied=false).
    let outcome_again =
        run_startup(std::ptr::null_mut(), &options).expect("intro second run_startup");
    assert!(outcome_again.intro_installed);
    assert!(!outcome_again.intro_skipped);
    let intro_again = outcome_again.intro_outcome.as_ref().unwrap();
    assert_eq!(intro_again.action, IntroAction::Install);
    assert!(!intro_again.copied);
    assert!(
        outcome_again.warnings.is_empty(),
        "{:?}",
        outcome_again.warnings
    );

    // Explicit seam override: writes only into the seam target, never the
    // configured game folder.
    let target = make_game(dir.path(), "intro-target", false);
    let mut options_seam = StartupOptions::new(std::ptr::null_mut(), &resources)
        .with_app_dir(&app_dir)
        .with_intro_target_dir(&target);
    options_seam.game_dir = Some(game.clone());
    options_seam.headless = true;
    options_seam.crash_prompt_answer = Some(false);
    let outcome_seam =
        run_startup(std::ptr::null_mut(), &options_seam).expect("intro seam run_startup");
    assert!(outcome_seam.intro_installed);
    assert!(!outcome_seam.intro_skipped);
    assert!(
        outcome_seam
            .intro_outcome
            .as_ref()
            .is_some_and(|intro| intro.installed_dir == target.join("mods/ModToolLogo"))
    );
    assert!(
        target
            .join("mods/ModToolLogo/data/ui/video/intro_vid.bik")
            .is_file()
    );
    // The first game's mod folder still exists (seam did not touch it), and a
    // fresh game folder is not touched by the seam run.
    let untouched = make_game(dir.path(), "untouched-game", false);
    assert!(game.join("mods/ModToolLogo").is_dir());
    assert!(!untouched.join("mods/ModToolLogo").exists());

    // Disabled intro (`intro=0` persisted in AssetEditor.ini): UNINSTALLINTRO
    // removes both mod spellings and the game intro video.
    let mut off = english_settings(&game);
    off.intro = false;
    off.save(&app_dir).unwrap();
    write_str(&game, "mods/_ModToolLogo/old.txt", "old");
    write_str(&game, "data/ui/video/intro_vid.bik", "ORIGINAL");
    let mut options_off =
        StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options_off.game_dir = Some(game.clone());
    options_off.headless = true;
    options_off.crash_prompt_answer = Some(false);
    let outcome_off =
        run_startup(std::ptr::null_mut(), &options_off).expect("intro uninstall run_startup");
    assert!(!outcome_off.intro_installed);
    assert!(!outcome_off.intro_skipped);
    let intro_off = outcome_off
        .intro_outcome
        .as_ref()
        .expect("uninstall report");
    assert_eq!(intro_off.action, IntroAction::Uninstall);
    assert!(intro_off.video_removed);
    assert_eq!(intro_off.removed.len(), 3);
    assert!(!game.join("mods/ModToolLogo").exists());
    assert!(!game.join("mods/_ModToolLogo").exists());
    assert!(!game.join("data/ui/video/intro_vid.bik").exists());
    assert!(
        outcome_off.warnings.is_empty(),
        "{:?}",
        outcome_off.warnings
    );
    let lines = startup_report_lines(&outcome_off);
    assert!(
        lines.iter().any(|line| line
            == "intro: installed=false skipped=false outcome=uninstall copied=false removed=3 video_removed=true")
    );

    // Sandbox without `res/ModToolLogo`: install falls back to the read-only
    // shipped source; shipped tree stays untouched.
    let game2 = make_game(dir.path(), "game2", false);
    let app2 = dir.path().join("app2");
    write_cache_intact_markers(&app2);
    let mut on2 = english_settings(&game2);
    on2.intro = true;
    on2.save(&app2).unwrap();
    let mut options_shipped =
        StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app2);
    options_shipped.game_dir = Some(game2.clone());
    options_shipped.headless = true;
    options_shipped.crash_prompt_answer = Some(false);
    let outcome_shipped =
        run_startup(std::ptr::null_mut(), &options_shipped).expect("shipped-source intro run");
    assert!(outcome_shipped.intro_installed);
    assert!(!outcome_shipped.intro_skipped);
    assert!(
        outcome_shipped
            .intro_outcome
            .as_ref()
            .is_some_and(|intro| intro.copied)
    );
    assert!(
        game2
            .join("mods/ModToolLogo/data/config/export/main/asset/assets.xml")
            .is_file()
    );
    assert_eq!(
        fs::metadata(game2.join("mods/ModToolLogo/data/ui/video/intro_vid.bik"))
            .unwrap()
            .len(),
        shipped_video_len
    );
    assert!(shipped_assets.is_file());
    assert!(shipped_video.is_file());
    assert_eq!(
        fs::metadata(&shipped_video).unwrap().len(),
        shipped_video_len
    );
    assert!(!shipped.join("mods").exists());
    assert!(
        outcome_shipped.warnings.is_empty(),
        "{:?}",
        outcome_shipped.warnings
    );

    // A target inside the shipped tree is refused before any write.
    let mut on = english_settings(&game);
    on.intro = true;
    on.save(&app_dir).unwrap();
    let mut options_refuse = StartupOptions::new(std::ptr::null_mut(), &resources)
        .with_app_dir(&app_dir)
        .with_intro_target_dir(&shipped);
    options_refuse.game_dir = Some(game.clone());
    options_refuse.headless = true;
    options_refuse.crash_prompt_answer = Some(false);
    let outcome_refuse =
        run_startup(std::ptr::null_mut(), &options_refuse).expect("refused intro run_startup");
    assert!(!outcome_refuse.intro_installed);
    assert!(outcome_refuse.intro_skipped);
    assert!(outcome_refuse.intro_outcome.is_none());
    assert!(
        outcome_refuse
            .warnings
            .iter()
            .any(|warning| warning.contains("inside the read-only shipped ModTool tree")),
        "{:?}",
        outcome_refuse.warnings
    );
    assert!(!shipped.join("mods").exists());
}

#[test]
fn startup_intro_skips_without_mods_dir_or_intro_source() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let app_dir = dir.path().join("app");
    write_cache_intact_markers(&app_dir);
    // Game root without `mods`: default intro mode must not create folders in
    // the game directory.
    let no_mods_game = dir.path().join("game-without-mods");
    fs::create_dir_all(&no_mods_game).unwrap();
    let mut settings = english_settings(&no_mods_game);
    settings.intro = true;
    settings.save(&app_dir).unwrap();
    write_intro_source(&app_dir);
    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options.game_dir = Some(no_mods_game.clone());
    options.headless = true;
    options.crash_prompt_answer = Some(false);
    let outcome = run_startup(std::ptr::null_mut(), &options).expect("no-mods intro run_startup");
    assert!(!outcome.intro_installed);
    assert!(outcome.intro_skipped);
    assert!(outcome.intro_outcome.is_none());
    assert!(!no_mods_game.join("mods").exists());
    assert!(
        outcome.warnings.iter().any(|warning| warning
            .contains("INSTALLINTRO/UNINSTALLINTRO skipped: mods folder not found")),
        "{:?}",
        outcome.warnings
    );

    // Resources whose res dir has no ModToolLogo: install is skipped honestly.
    let fake_root = dir.path().join("fake-modtool");
    let fake_res = fake_root.join("res");
    write_str(
        &fake_root,
        "res/templateGroups.xml",
        "<Templates></Templates>",
    );
    write_str(&fake_root, "res/unsupported.guid", "900\n");
    let fake_resources = Resources::discover(None, Some(&fake_res), None, None, None);
    let game = make_game(dir.path(), "game", false);
    let app2 = dir.path().join("app2");
    write_cache_intact_markers(&app2);
    let mut on = english_settings(&game);
    on.intro = true;
    on.save(&app2).unwrap();
    let mut options2 = StartupOptions::new(std::ptr::null_mut(), &fake_resources)
        .with_app_dir(&app2)
        .with_intro_target_dir(&game);
    options2.game_dir = Some(game.clone());
    options2.headless = true;
    options2.crash_prompt_answer = Some(false);
    let outcome2 =
        run_startup(std::ptr::null_mut(), &options2).expect("missing-source intro run_startup");
    assert!(!outcome2.intro_installed);
    assert!(outcome2.intro_skipped);
    assert!(outcome2.intro_outcome.is_none());
    assert!(!game.join("mods/ModToolLogo").exists());
    assert!(
        outcome2
            .warnings
            .iter()
            .any(|warning| warning.contains("intro source res/ModToolLogo not found")),
        "{:?}",
        outcome2.warnings
    );
}

// ---------------------------------------------------------------------------
// 14. LOADGLOBALIMAGES (43065), session names (43066–43071), global mod
// copies (43072–43075) and _lGlobalBuildMenu org restore (43076)
// ---------------------------------------------------------------------------

#[test]
fn startup_tail_global_images_session_names_global_mods_and_build_menu_org() {
    let dir = tempfile::tempdir().unwrap();
    let shipped_res = dir.path().join("shipped-res");
    write_str(&shipped_res, "bt_newmenu_cm.png", "shipped-cm");
    write_str(&shipped_res, "bt_newmenu_cp.png", "shipped-cp");
    write_str(&shipped_res, "flag_moderate.bmp", "shipped-f0");
    write_str(&shipped_res, "flag_colony01.bmp", "shipped-f1");
    write_str(&shipped_res, "flag_arctic.bmp", "shipped-f2");
    write_str(&shipped_res, "flag_africa.bmp", "shipped-f3");
    let app_res = dir.path().join("app-res");
    write_str(&app_res, "bt_newmenu_cm.png", "app-cm");
    write_str(
        &app_res,
        "Sessions/names.txt",
        "Mumbo Jimbo\r\n\r\nGuacamola\r\n",
    );

    let images = load_global_images(&app_res, Some(&shipped_res));
    assert_eq!(images.len(), 6);
    assert!(!images.is_empty());
    assert!(images.missing.is_empty());
    assert_eq!(
        images.path_of("bt_newmenu_cm.png"),
        Some(app_res.join("bt_newmenu_cm.png").as_path())
    );
    assert_eq!(
        images.path_of("flag_africa.bmp"),
        Some(shipped_res.join("flag_africa.bmp").as_path())
    );
    let empty_res = dir.path().join("empty-res");
    fs::create_dir_all(&empty_res).unwrap();
    let partial = load_global_images(&app_res, None);
    assert_eq!(partial.len(), 1);
    assert_eq!(partial.missing.len(), 5);
    assert_eq!(
        partial.missing,
        GLOBAL_IMAGE_FILES
            .iter()
            .filter(|name| **name != "bt_newmenu_cm.png")
            .map(|name| (*name).to_owned())
            .collect::<Vec<_>>()
    );
    let none = load_global_images(&empty_res, None);
    assert!(none.is_empty());
    assert_eq!(none.missing.len(), 6);
    assert_eq!(none.path_of("bt_newmenu_cm.png"), None);

    // Session names: default first, then non-empty names.txt lines.
    let names = load_session_names(&app_res, Some(&shipped_res));
    assert_eq!(
        names.names,
        [DEFAULT_SESSION_NAME, "Mumbo Jimbo", "Guacamola"]
    );
    assert_eq!(names.lines_added, 2);
    let names_source = names.source.as_ref().expect("names.txt source");
    assert!(names_source.is_file());
    assert_eq!(
        names_source.file_name().and_then(|name| name.to_str()),
        Some("names.txt")
    );
    assert!(names.warnings.is_empty(), "{:?}", names.warnings);
    // Fallback to shipped res with case-insensitive `Sessions` lookup.
    write_str(
        &shipped_res,
        "Sessions/names.txt",
        "Shipped One\r\nShipped Two\r\n",
    );
    let names2 = load_session_names(&empty_res, Some(&shipped_res));
    assert_eq!(
        names2.names,
        [DEFAULT_SESSION_NAME, "Shipped One", "Shipped Two"]
    );
    let names2_source = names2.source.as_ref().expect("shipped names.txt source");
    assert!(names2_source.is_file());
    assert_eq!(
        names2_source.file_name().and_then(|name| name.to_str()),
        Some("names.txt")
    );
    // UTF-16LE names.txt is decoded.
    let utf16_names = "Wide One\r\nWide Two\r\n";
    let mut utf16_bytes = vec![0xFF, 0xFE];
    for unit in utf16_names.encode_utf16() {
        utf16_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::create_dir_all(shipped_res.join("Sessions")).unwrap();
    fs::write(shipped_res.join("Sessions/names.txt"), &utf16_bytes).unwrap();
    let names_utf16 = load_session_names(&empty_res, Some(&shipped_res));
    assert_eq!(
        names_utf16.names,
        [DEFAULT_SESSION_NAME, "Wide One", "Wide Two"]
    );
    // Missing everywhere: default only + honest warning.
    let missing = load_session_names(&empty_res, None);
    assert_eq!(missing.names, [DEFAULT_SESSION_NAME]);
    assert_eq!(missing.source, None);
    assert_eq!(missing.warnings.len(), 1, "{:?}", missing.warnings);
    assert!(missing.warnings[0].contains("sessions/names.txt not found"));

    // Global mod copies (43072–43075): reads <game>/mods, writes new_mods.
    let game = make_game(dir.path(), "game", false);
    write_str(
        &game,
        "mods/_0Global/data/config/export/main/asset/assets.xml",
        "<ModOps/>",
    );
    write_str(&game, "mods/_0Menus/modtool.tag", "Menus");
    let app = dir.path().join("app");
    fs::create_dir_all(&app).unwrap();
    let report = copy_global_mods(&game, &app, true);
    assert_eq!(report.sorter_prefix, "_");
    assert_eq!(report.target_dir, app.join("new_mods"));
    assert_eq!(report.copied, ["_0Global", "_0Menus"]);
    assert_eq!(report.missing, ["_0GlobalStart", "_0Chains"]);
    assert_eq!(report.files_copied, 2);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(
        fs::read_to_string(app.join("new_mods/_0Global/data/config/export/main/asset/assets.xml"))
            .unwrap(),
        "<ModOps/>"
    );
    assert!(app.join("new_mods/_0Menus/modtool.tag").is_file());
    // modtool_first=false: no sorter prefix.
    let game2 = make_game(dir.path(), "game2", false);
    write_str(&game2, "mods/0Global/modtool.tag", "global");
    let app2 = dir.path().join("app2");
    fs::create_dir_all(&app2).unwrap();
    let report2 = copy_global_mods(&game2, &app2, false);
    assert_eq!(report2.sorter_prefix, "");
    assert_eq!(report2.copied, ["0Global"]);
    assert_eq!(report2.missing, ["0GlobalStart", "0Chains", "0Menus"]);
    assert_eq!(report2.files_copied, 1);
    assert!(app2.join("new_mods/0Global/modtool.tag").is_file());

    // _lGlobalBuildMenu\org\*.* restore (43076).
    let app3 = dir.path().join("app3");
    write_str(
        &app3,
        "EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml",
        "<new/>",
    );
    write_str(
        &app3,
        "EditorFiles/_lGlobalBuildMenu/org/000000 BuildMenus.xml.old",
        "<old/>",
    );
    write_str(
        &app3,
        "EditorFiles/_lGlobalBuildMenu/org/sub/ignored.txt",
        "x",
    );
    write_str(
        &app3,
        "EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml",
        "<stale/>",
    );
    write_str(
        &app3,
        "EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml.old",
        "<stale-old/>",
    );
    let menu = restore_global_build_menu_org(&app3);
    assert_eq!(
        menu.copied,
        ["000000 BuildMenus.xml", "000000 BuildMenus.xml.old"]
    );
    assert!(menu.warnings.is_empty(), "{:?}", menu.warnings);
    assert_eq!(
        fs::read_to_string(app3.join("EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml"))
            .unwrap(),
        "<new/>"
    );
    assert_eq!(
        fs::read_to_string(app3.join("EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml.old"))
            .unwrap(),
        "<old/>"
    );
    assert!(
        !app3
            .join("EditorFiles/_lGlobalBuildMenu/ignored.txt")
            .exists()
    );
    assert!(!app3.join("EditorFiles/_lGlobalBuildMenu/sub").exists());
    let menu_missing = restore_global_build_menu_org(&app2);
    assert!(menu_missing.copied.is_empty());
    assert!(menu_missing.warnings.is_empty());

    // run_startup wires all of the above after INISAVE (43065–43076).
    let resources = resources();
    let app_dir = dir.path().join("startup-app");
    write_cache_intact_markers(&app_dir);
    let game3 = make_game(dir.path(), "game3", false);
    write_str(&game3, "mods/_0Global/modtool.tag", "global");
    english_settings(&game3).save(&app_dir).unwrap();
    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options.game_dir = Some(game3.clone());
    options.headless = true;
    let outcome = run_startup(std::ptr::null_mut(), &options).expect("startup tail run");
    assert_eq!(outcome.global_images.len(), 6);
    assert!(outcome.global_images.missing.is_empty());
    assert_eq!(outcome.session_names[0], DEFAULT_SESSION_NAME);
    assert!(outcome.session_names.len() > 2);
    assert!(outcome.session_names_source.is_some());
    assert_eq!(outcome.global_mods.copied, ["_0Global"]);
    assert_eq!(
        outcome.global_mods.missing,
        ["_0GlobalStart", "_0Chains", "_0Menus"]
    );
    assert!(app_dir.join("new_mods/_0Global/modtool.tag").is_file());
    // CacheBuilder wrote the sandbox `_lGlobalBuildMenu/org` file; 43076
    // restores it into the `_lGlobalBuildMenu` root.
    assert_eq!(outcome.global_build_menu.copied, ["000000 BuildMenus.xml"]);
    assert!(
        app_dir
            .join("EditorFiles/_lGlobalBuildMenu/000000 BuildMenus.xml")
            .is_file()
    );
    assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);
    let lines = startup_report_lines(&outcome);
    assert!(
        lines
            .iter()
            .any(|line| line == "global_images: resolved=6/6 missing=-")
    );
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("session_names: count=") && line.contains("source="))
    );
    assert!(lines.iter().any(|line| line
        == "global_mods: copied=_0Global missing=_0GlobalStart,_0Chains,_0Menus files=1"));
    assert!(
        lines
            .iter()
            .any(|line| line == "global_build_menu: files_copied=1")
    );
}

// ---------------------------------------------------------------------------
// 15. run_startup: used GUIDs + valid assets populated after the cache step
// ---------------------------------------------------------------------------

#[test]
fn run_startup_populates_used_guids_valid_assets_and_tail_report_lines() {
    let dir = tempfile::tempdir().unwrap();
    let resources = resources();
    let game = make_game(dir.path(), "game", false);
    let app_dir = dir.path().join("app");
    write_cache_intact_markers(&app_dir);
    english_settings(&game).save(&app_dir).unwrap();
    // UI texts with a name for the sandbox list GUID.
    write_str(
        &app_dir,
        "source_xml/texts_english.xml",
        r#"<?xml version="1.0" encoding="utf-8"?>
<TextExport><Texts>
  <Text><GUID>1400000010</GUID><Text>Sandbox Object</Text></Text>
</Texts></TextExport>"#,
    );
    // Synthetic used-GUID cache + Docklands texts (UI language English).
    fs::write(
        app_dir.join("Temp/guids.cache"),
        "1400000001\r\n1500000002\r\n",
    )
    .unwrap();
    write_str(
        &app_dir,
        "Temp/Docklands/data/config/gui/texts_english.xml",
        "<TextExport><Texts><Text><GUID>1400000003</GUID><Text>Dock</Text></Text></Texts></TextExport>",
    );
    // Sandbox EditorFiles list + mod wrapper on top of the shipped lists.
    write_str(
        &app_dir,
        "EditorFiles/_lSandbox/xml.list",
        "1400000010 [Sandbox Object].xml\r\n",
    );
    write_str(
        &app_dir,
        "EditorFiles/_tAll/1400000011 [Sandbox Mod_MOD].xml",
        "<ModOps><ModOp GUID=\"1400000011\"><Asset><Template>Product</Template></Asset></ModOp></ModOps>",
    );

    let mut options = StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_dir);
    options.game_dir = Some(game.clone());
    options.headless = true;
    let outcome = run_startup(std::ptr::null_mut(), &options).expect("startup tail run_startup");
    assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);

    // 43032 CACHEFILES(1): valid.cache empty (INITVALIDASSETS runs later),
    // history/ignore/modProdChains and the 7 res/cache ID lists are written;
    // CacheBuilder's guids.cache (synthetic here) is preserved.
    let startup_caches = outcome
        .startup_cache_files
        .as_ref()
        .expect("startup CACHEFILES report");
    assert!(!startup_caches.refused);
    assert!(
        startup_caches.warnings.is_empty(),
        "{:?}",
        startup_caches.warnings
    );
    assert_eq!(startup_caches.files_written.len(), 11);
    assert_eq!(
        startup_caches.preserved_cachebuilder_files,
        editor_cache_file_names("english")
    );
    assert_eq!(fs::metadata(app_dir.join("Temp/valid.cache")).unwrap().len(), 0);
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/history.cache")).unwrap(),
        History::new().to_cache(0)
    );
    assert_eq!(fs::metadata(app_dir.join("Temp/ignore.cache")).unwrap().len(), 0);
    assert_eq!(
        fs::metadata(app_dir.join("Temp/modProdChains.cache")).unwrap().len(),
        0
    );
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/guids.cache")).unwrap(),
        "1400000001\r\n1500000002\r\n"
    );
    let shipped_cache_dir = resources.res_dir.as_ref().unwrap().join("cache");
    for name in FAMILY_ID_CACHE_FILES {
        assert_eq!(
            fs::read(app_dir.join("Temp").join(name)).unwrap(),
            fs::read(shipped_cache_dir.join(name)).unwrap(),
            "{name}"
        );
    }

    // GETUSEDGUIDSFROMCACHE after the cache step (intact-cache path).
    let used = outcome
        .used_guids_report
        .as_ref()
        .expect("used guid report");
    assert!(used.used_cache);
    assert!(used.cache_present);
    assert_eq!(used.cache_entries, 2);
    assert_eq!(used.reserved_guids, 19);
    assert_eq!(used.docklands_guids, 1);
    assert_eq!(used.used_guids.len(), 22);
    assert_eq!(outcome.used_guids, used.used_guids);
    for guid in [
        1_400_000_001u32,
        1_500_000_002,
        1_400_000_003,
        1_700_009_001,
        1_620_000_105,
    ] {
        assert!(outcome.used_guids.contains(&guid), "missing {guid}");
    }

    // INITVALIDASSETS: sandbox list + wrapper + read-only shipped lists.
    let valid = &outcome.valid_assets;
    assert!(valid.count > 1000, "count {}", valid.count);
    assert_eq!(valid.count, valid.assets.len());
    assert!(valid.roots.contains(&app_dir.join("EditorFiles")));
    assert!(
        valid
            .roots
            .contains(resources.editor_files.as_ref().unwrap())
    );
    assert!(valid.xml_list_files >= 124);
    assert_eq!(valid.t_all_mod_files, 1);
    assert_eq!(valid.text_for("1400000010"), Some("Sandbox Object"));
    let sandbox = valid
        .assets
        .iter()
        .find(|asset| asset.guid == "1400000010")
        .expect("sandbox list GUID");
    assert_eq!(sandbox.source, ValidAssetSource::XmlList);
    assert_eq!(sandbox.template, None);
    let wrapper = valid
        .assets
        .iter()
        .find(|asset| asset.guid == "1400000011")
        .expect("sandbox wrapper GUID");
    assert_eq!(wrapper.source, ValidAssetSource::ModWrapper);
    assert_eq!(wrapper.template.as_deref(), Some("Product"));
    assert_eq!(valid.templates.get("Product"), Some(&1));
    // Shipped `_lPopulation/xml.list` GUID 114330 is part of the overlay.
    assert!(valid.contains("114330"));
    assert_eq!(valid.text_for("114330"), Some("114330"));

    let lines = startup_report_lines(&outcome);
    assert!(lines.iter().any(|line| line
        == "used_guids: source=cache cache_present=true cache_entries=2 reserved=19 docklands=1 skipped_lines=0 total=22"));
    assert!(lines.iter().any(|line| {
        line.starts_with("valid_assets: count=")
            && line.contains("xml_lists=")
            && line.contains("mod_wrappers=1")
            && line.contains("roots=2")
    }));
    assert!(lines.iter().any(|line| line
        == "intro: installed=false skipped=false outcome=uninstall copied=false removed=0 video_removed=false"));
    assert!(
        lines
            .iter()
            .any(|line| line == "global_images: resolved=6/6 missing=-")
    );
    assert!(lines.iter().any(|line| line
        == "global_mods: copied=- missing=_0Global,_0GlobalStart,_0Chains,_0Menus files=0"));
    assert_eq!(outcome.global_build_menu.copied, ["000000 BuildMenus.xml"]);
    assert!(
        lines
            .iter()
            .any(|line| line == "global_build_menu: files_copied=1")
    );
    assert!(
        lines
            .iter()
            .any(|line| line == "hotkeys: alt=false shift=false quick_deleted=0 temp_purged=false")
    );
    assert!(
        lines
            .iter()
            .any(|line| line == "cache_files_startup: files=11 preserved=11 refused=false")
    );

    // Exit hook (EXITAPP 61317): cache_files_at_exit rebuilds valid.cache from
    // EditorFiles (matching INITVALIDASSETS) and rewrites guids.cache with the
    // merged $G_USEDGUIDS list; repeated calls are idempotent.
    let exit_report = cache_files_at_exit(&app_dir, &resources);
    assert!(!exit_report.refused);
    assert!(
        exit_report.warnings.is_empty(),
        "{:?}",
        exit_report.warnings
    );
    assert_eq!(exit_report.files_written.len(), 12);
    assert_eq!(exit_report.preserved_cachebuilder_files.len(), 10);
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/valid.cache")).unwrap(),
        outcome.valid_assets.valid_cache_text()
    );
    assert_eq!(
        fs::read_to_string(app_dir.join("Temp/valid.cache")).unwrap(),
        render_valid_cache(&outcome.valid_assets)
    );
    assert!(outcome.valid_assets.count > 1000);
    let exit_guids = fs::read_to_string(app_dir.join("Temp/guids.cache")).unwrap();
    assert_eq!(exit_guids.lines().count(), 22);
    assert!(exit_guids.contains("1400000003\r\n"));
    assert!(exit_guids.contains("1700009001\r\n"));
    let valid_before = fs::read(app_dir.join("Temp/valid.cache")).unwrap();
    let guids_before = fs::read(app_dir.join("Temp/guids.cache")).unwrap();
    let exit_again = cache_files_at_exit(&app_dir, &resources);
    assert_eq!(exit_again.files_written, exit_report.files_written);
    assert!(
        exit_again.warnings.is_empty(),
        "{:?}",
        exit_again.warnings
    );
    assert_eq!(
        fs::read(app_dir.join("Temp/valid.cache")).unwrap(),
        valid_before
    );
    assert_eq!(
        fs::read(app_dir.join("Temp/guids.cache")).unwrap(),
        guids_before
    );
}

// ---------------------------------------------------------------------------
// 15. CACHEFILES(1) / CACHEFILES(): valid.cache, startup/exit Temp caches
// ---------------------------------------------------------------------------

fn sample_valid_report() -> ValidAssetsReport {
    ValidAssetsReport {
        count: 3,
        assets: vec![
            ValidAsset {
                guid: "1010196".to_owned(),
                name: "Potatoes".to_owned(),
                template: None,
                source: ValidAssetSource::XmlList,
            },
            ValidAsset {
                guid: "1400000001".to_owned(),
                name: "Sandbox Object".to_owned(),
                template: None,
                source: ValidAssetSource::XmlList,
            },
            ValidAsset {
                guid: "1400000002".to_owned(),
                name: "Sandbox Mod".to_owned(),
                template: Some("Product".to_owned()),
                source: ValidAssetSource::ModWrapper,
            },
        ],
        ..ValidAssetsReport::default()
    }
}

#[test]
fn write_temp_valid_cache_matches_source_format_refuses_shipped_tree_and_handles_missing_dirs() {
    let resources = resources();
    let dir = tempfile::tempdir().unwrap();
    let report = sample_valid_report();
    let expected = "1010196->Potatoes\r\n1400000001->Sandbox Object\r\n1400000002->Sandbox Mod\r\n";
    assert_eq!(report.valid_cache_text(), expected);
    assert_eq!(render_valid_cache(&report), expected);

    // Missing app/Temp directories are created; content is GUID->Name CRLF.
    let app = dir.path().join("new-app");
    assert!(!app.exists());
    let path = write_temp_valid_cache(&app, &report).expect("write valid.cache");
    assert_eq!(path, app.join("Temp").join(VALID_CACHE_FILE));
    assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);

    // Empty report (startup 43032 before INITVALIDASSETS): 0-byte file.
    write_temp_valid_cache(&app, &ValidAssetsReport::default()).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().len(), 0);

    // Overwrite/truncate, not append (idempotent replacement).
    write_temp_valid_cache(&app, &report).unwrap();
    write_temp_valid_cache(&app, &report).unwrap();
    assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
    let single = ValidAssetsReport {
        count: 1,
        assets: vec![report.assets[0].clone()],
        ..ValidAssetsReport::default()
    };
    write_temp_valid_cache(&app, &single).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "1010196->Potatoes\r\n"
    );

    // Non-directory app / Temp are refused.
    let file_app = dir.path().join("not-a-dir");
    fs::write(&file_app, "x").unwrap();
    let error = write_temp_valid_cache(&file_app, &report).unwrap_err();
    assert!(error.contains("not a directory"), "{error}");
    let temp_file_app = dir.path().join("temp-is-file");
    fs::create_dir_all(&temp_file_app).unwrap();
    fs::write(temp_file_app.join("Temp"), "x").unwrap();
    let error = write_temp_valid_cache(&temp_file_app, &report).unwrap_err();
    assert!(error.contains("not a directory"), "{error}");

    // Structural shipped layout `<...>/ModTool_5.5/ModTool/res` is refused.
    let fake_dist = dir.path().join("ModTool_5.5");
    fs::create_dir_all(fake_dist.join("ModTool/res")).unwrap();
    let fake_app = fake_dist.join("ModTool");
    let error = write_temp_valid_cache(&fake_app, &report).unwrap_err();
    assert!(error.contains("refusing"), "{error}");
    assert!(error.contains("ModTool_5.5"), "{error}");
    assert!(
        !fake_app.join("Temp").exists(),
        "no Temp inside fake shipped tree"
    );
    let error = write_temp_valid_cache(&fake_dist, &report).unwrap_err();
    assert!(error.contains("refusing"), "{error}");

    // Real read-only shipped tree: every helper refuses and writes nothing.
    let shipped = resources
        .modtool_dir
        .clone()
        .expect("shipped ModTool dir discovered");
    let temp_before: Vec<_> = fs::read_dir(shipped.join("Temp"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name())
        .collect();
    let error = write_temp_valid_cache(&shipped, &report).unwrap_err();
    assert!(
        error.contains("refusing") && error.contains("ModTool_5.5"),
        "{error}"
    );
    let error = write_temp_valid_cache(&shipped.join("Temp"), &report).unwrap_err();
    assert!(error.contains("refusing"), "{error}");
    for (helper, outcome) in [
        ("startup", cache_files_at_startup(&shipped, &resources)),
        ("exit", cache_files_at_exit(&shipped, &resources)),
    ] {
        assert!(outcome.refused, "{helper}: {outcome:?}");
        assert!(outcome.files_written.is_empty(), "{helper}: {outcome:?}");
        assert!(
            outcome
                .warnings
                .iter()
                .any(|warning| warning.contains("refusing") && warning.contains("ModTool_5.5")),
            "{helper}: {:?}",
            outcome.warnings
        );
    }
    let temp_after: Vec<_> = fs::read_dir(shipped.join("Temp"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name())
        .collect();
    assert_eq!(
        temp_before, temp_after,
        "shipped Temp must stay untouched"
    );
}

#[test]
fn cache_files_at_startup_writes_cachefiles_outputs_and_preserves_cachebuilder_files() {
    let resources = resources();
    let shipped_cache = resources.res_dir.as_ref().unwrap().join("cache");
    let dir = tempfile::tempdir().unwrap();
    let game = make_game(dir.path(), "game", false);
    let app = dir.path().join("app");
    fs::create_dir_all(app.join("Temp")).unwrap();
    english_settings(&game).save(&app).unwrap();

    // CacheBuilder-owned cache files that the startup helper must preserve.
    let cachebuilder_names = editor_cache_file_names("english");
    assert_eq!(cachebuilder_names.len(), 11);
    for name in &cachebuilder_names {
        fs::write(
            app.join("Temp").join(name),
            format!("sentinel-{name}"),
        )
        .unwrap();
    }

    let report = cache_files_at_startup(&app, &resources);
    assert!(!report.refused);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let relative: Vec<String> = report
        .files_written
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        relative,
        [
            VALID_CACHE_FILE,
            HISTORY_CACHE_FILE,
            IGNORE_CACHE_FILE,
            "freeAreaTypes.cache",
            "product_ids.cache",
            "farm_ids.cache",
            "factory_ids.cache",
            "item_ids.cache",
            "ship_ids.cache",
            "public_ids.cache",
            MOD_PROD_CHAINS_CACHE_FILE,
        ]
    );
    assert!(
        report
            .files_written
            .iter()
            .all(|path| path.starts_with(app.join("Temp")))
    );
    assert_eq!(report.preserved_cachebuilder_files, cachebuilder_names);
    for name in &cachebuilder_names {
        assert_eq!(
            fs::read_to_string(app.join("Temp").join(name)).unwrap(),
            format!("sentinel-{name}"),
            "{name} must be preserved"
        );
    }
    // valid.cache is empty at startup (INITVALIDASSETS runs later); fresh
    // history.cache is "0" + 640 blank slots = 1283 bytes; ignore and
    // modProdChains are empty.
    assert_eq!(fs::metadata(app.join("Temp/valid.cache")).unwrap().len(), 0);
    let history_content = fs::read_to_string(app.join("Temp/history.cache")).unwrap();
    assert_eq!(history_content, History::new().to_cache(0));
    assert_eq!(history_content.len(), 1283);
    assert_eq!(history_content.lines().count(), HISTORY_MAX + 1);
    assert_eq!(fs::metadata(app.join("Temp/ignore.cache")).unwrap().len(), 0);
    assert_eq!(
        fs::metadata(app.join("Temp/modProdChains.cache")).unwrap().len(),
        0
    );
    // The seven ID caches match the bundled res/cache files byte-for-byte.
    for name in FAMILY_ID_CACHE_FILES {
        assert_eq!(
            fs::read(app.join("Temp").join(name)).unwrap(),
            fs::read(shipped_cache.join(name)).unwrap(),
            "{name}"
        );
    }
    assert_eq!(
        fs::read(app.join("Temp/freeAreaTypes.cache")).unwrap().len(),
        64
    );
    assert_eq!(
        fs::read(app.join("Temp/product_ids.cache")).unwrap().len(),
        1985
    );

    // Idempotent: a second call writes the same files with identical bytes.
    let history_before = fs::read(app.join("Temp/history.cache")).unwrap();
    let report_again = cache_files_at_startup(&app, &resources);
    assert_eq!(report_again, report);
    assert_eq!(
        fs::read(app.join("Temp/history.cache")).unwrap(),
        history_before
    );
    assert_eq!(fs::metadata(app.join("Temp/valid.cache")).unwrap().len(), 0);
    for name in &cachebuilder_names {
        assert_eq!(
            fs::read_to_string(app.join("Temp").join(name)).unwrap(),
            format!("sentinel-{name}")
        );
    }

    // Existing history/ignore/modProdChains contents are reloaded and
    // re-serialized like CREATEDICTIONARIES + CACHEFILES.
    let app2 = dir.path().join("app2");
    write_str(&app2, "Temp/history.cache", "2\r\n192450\r\n112084\r\n");
    write_str(&app2, "Temp/ignore.cache", "ModA\nmodB\r\nModA\r\n\r\n");
    write_str(
        &app2,
        "Temp/modProdChains.cache",
        "1400000001->1010192\r\n1400000001->1010193\r\n1400000002->1010194\r\n",
    );
    english_settings(&game).save(&app2).unwrap();
    let normalized = cache_files_at_startup(&app2, &resources);
    assert!(!normalized.refused);
    assert!(normalized.warnings.is_empty(), "{:?}", normalized.warnings);
    let history = fs::read_to_string(app2.join("Temp/history.cache")).unwrap();
    let lines: Vec<&str> = history.split("\r\n").collect();
    assert_eq!(lines[0], "2");
    assert_eq!(lines[1], "192450");
    assert_eq!(lines[2], "112084");
    assert_eq!(lines[3], "");
    assert_eq!(lines.len(), HISTORY_MAX + 2);
    assert_eq!(
        fs::read_to_string(app2.join("Temp/ignore.cache")).unwrap(),
        "ModA\r\nmodB\r\n"
    );
    assert_eq!(
        fs::read_to_string(app2.join("Temp/modProdChains.cache")).unwrap(),
        "1400000001->1010193\r\n1400000002->1010194\r\n"
    );

    // Missing res/cache sources: files are still created honestly (empty)
    // with explicit warnings, never fabricated.
    let fake_root = dir.path().join("fake-resources");
    let fake_res = fake_root.join("res");
    fs::create_dir_all(fake_res.join("cache")).unwrap();
    let fake_modtool = fake_root.join("ModTool");
    fs::create_dir_all(&fake_modtool).unwrap();
    let fake_resources =
        Resources::discover(None, Some(&fake_res), None, None, Some(&fake_modtool));
    let app3 = dir.path().join("app3");
    fs::create_dir_all(&app3).unwrap();
    let missing = cache_files_at_startup(&app3, &fake_resources);
    assert!(!missing.refused);
    assert_eq!(missing.files_written.len(), 11);
    let missing_warnings: Vec<&String> = missing
        .warnings
        .iter()
        .filter(|warning| warning.contains("no source lines"))
        .collect();
    assert_eq!(missing_warnings.len(), 7, "{:?}", missing.warnings);
    for name in FAMILY_ID_CACHE_FILES {
        assert_eq!(
            fs::metadata(app3.join("Temp").join(name)).unwrap().len(),
            0,
            "{name}"
        );
    }
    assert_eq!(fs::metadata(app3.join("Temp/valid.cache")).unwrap().len(), 0);
    assert_eq!(
        fs::read_to_string(app3.join("Temp/history.cache")).unwrap(),
        History::new().to_cache(0)
    );
}

#[test]
fn cache_files_at_exit_writes_valid_cache_used_guids_and_is_idempotent() {
    let shipped = resources();
    let shipped_cache = shipped.res_dir.as_ref().unwrap().join("cache");
    let dir = tempfile::tempdir().unwrap();
    let game = make_game(dir.path(), "game", false);

    // Fake Resources with a private res/cache and no shipped EditorFiles so the
    // exit valid.cache is deterministic (sandbox EditorFiles only).
    let res_dir = dir.path().join("res");
    fs::create_dir_all(res_dir.join("cache")).unwrap();
    for entry in fs::read_dir(&shipped_cache).unwrap().flatten() {
        if entry.path().is_file() {
            fs::copy(
                entry.path(),
                res_dir.join("cache").join(entry.file_name()),
            )
            .unwrap();
        }
    }
    let fake_modtool = dir.path().join("fake-modtool");
    fs::create_dir_all(&fake_modtool).unwrap();
    let fake_resources = Resources::discover(
        None,
        Some(&res_dir),
        None,
        None,
        Some(&fake_modtool),
    );
    assert!(fake_resources.editor_files.is_none());

    let app = dir.path().join("app");
    write_str(
        &app,
        "EditorFiles/_lSandbox/xml.list",
        "1400000010 [Sandbox Object].xml\r\n1400000099 [Unknown].xml\r\n",
    );
    write_str(
        &app,
        "EditorFiles/_tAll/1400000011 [Sandbox Mod_MOD].xml",
        "<ModOps><ModOp GUID=\"1400000011\"><Asset><Template>Product</Template></Asset></ModOp></ModOps>",
    );
    write_str(
        &app,
        "source_xml/texts_english.xml",
        r#"<?xml version="1.0" encoding="utf-8"?>
<TextExport><Texts>
  <Text><GUID>1400000010</GUID><Text>Sandbox Object</Text></Text>
  <Text><GUID>1400000011</GUID><Text>Sandbox Mod</Text></Text>
</Texts></TextExport>"#,
    );
    english_settings(&game).save(&app).unwrap();
    fs::create_dir_all(app.join("Temp")).unwrap();
    // Stale valid.cache (as created empty by startup) and synthetic guids +
    // Docklands texts.
    fs::write(app.join("Temp/valid.cache"), b"").unwrap();
    fs::write(
        app.join("Temp/guids.cache"),
        "1400000001\r\n1500000002\r\n",
    )
    .unwrap();
    write_str(
        &app,
        "Temp/Docklands/data/config/gui/texts_english.xml",
        "<TextExport><Texts><Text><GUID>1400000003</GUID><Text>Dock</Text></Text></Texts></TextExport>",
    );
    // Sentinels for CacheBuilder-owned files (must stay untouched).
    fs::write(app.join("Temp/texts_English.cache"), "sentinel-texts").unwrap();
    fs::write(app.join("Temp/icons.cache"), "sentinel-icons").unwrap();

    let expected_used =
        get_used_guids_from_cache_with(&app, "texts_english.xml", DEFAULT_BASE_GUID);
    assert_eq!(
        expected_used.used_guids.len(),
        2 + RESERVED_USED_GUID_COUNT + 1
    );
    let mut expected_guids = GuidCache::new();
    for guid in &expected_used.used_guids {
        expected_guids.insert(*guid);
    }

    let report = cache_files_at_exit(&app, &fake_resources);
    assert!(!report.refused);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let relative: Vec<String> = report
        .files_written
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        relative,
        [
            VALID_CACHE_FILE,
            HISTORY_CACHE_FILE,
            IGNORE_CACHE_FILE,
            "freeAreaTypes.cache",
            "product_ids.cache",
            "farm_ids.cache",
            "factory_ids.cache",
            "item_ids.cache",
            "ship_ids.cache",
            "public_ids.cache",
            USED_GUIDS_CACHE_FILE,
            MOD_PROD_CHAINS_CACHE_FILE,
        ]
    );
    assert_eq!(report.preserved_cachebuilder_files.len(), 10);
    assert!(
        !report
            .preserved_cachebuilder_files
            .contains(&USED_GUIDS_CACHE_FILE.to_owned())
    );
    assert_eq!(
        fs::read_to_string(app.join("Temp/texts_English.cache")).unwrap(),
        "sentinel-texts"
    );
    assert_eq!(
        fs::read_to_string(app.join("Temp/icons.cache")).unwrap(),
        "sentinel-icons"
    );

    // valid.cache: populated from the current EditorFiles state, exact
    // INITVALIDASSETS + TEXTFORID(GUID) format.
    let texts = GameTexts::load(&app.join("source_xml/texts_english.xml")).unwrap();
    let expected_valid = init_valid_assets(&app.join("EditorFiles"), &texts);
    assert_eq!(
        fs::read_to_string(app.join("Temp/valid.cache")).unwrap(),
        "1400000010->Sandbox Object\r\n1400000099->1400000099\r\n1400000011->Sandbox Mod\r\n"
    );
    assert_eq!(
        fs::read_to_string(app.join("Temp/valid.cache")).unwrap(),
        expected_valid.valid_cache_text()
    );
    assert_eq!(
        expected_valid.valid_cache_text(),
        render_valid_cache(&expected_valid)
    );

    // guids.cache: merged used GUIDs ($G_USEDGUIDS), sorted, one per line, no
    // count header.
    let guids_text = fs::read_to_string(app.join("Temp/guids.cache")).unwrap();
    assert_eq!(guids_text, expected_guids.to_text());
    assert_eq!(
        guids_text.lines().count(),
        2 + RESERVED_USED_GUID_COUNT + 1
    );
    assert!(guids_text.contains("1400000001\r\n"));
    assert!(guids_text.contains("1500000002\r\n"));
    assert!(guids_text.contains("1400000003\r\n"));
    assert!(guids_text.contains("1700009001\r\n"));
    assert!(
        !guids_text.starts_with("22\r\n"),
        "no AutoIt array count header"
    );

    // history fresh = 1283 bytes; ignore/modProdChains 0 bytes; IDs from res/cache.
    assert_eq!(
        fs::read_to_string(app.join("Temp/history.cache")).unwrap(),
        History::new().to_cache(0)
    );
    assert_eq!(fs::metadata(app.join("Temp/ignore.cache")).unwrap().len(), 0);
    assert_eq!(
        fs::metadata(app.join("Temp/modProdChains.cache")).unwrap().len(),
        0
    );
    for name in FAMILY_ID_CACHE_FILES {
        assert_eq!(
            fs::read(app.join("Temp").join(name)).unwrap(),
            fs::read(res_dir.join("cache").join(name)).unwrap(),
            "{name}"
        );
    }

    // Idempotent: second exit call produces identical bytes and reports.
    let written: Vec<(String, Vec<u8>)> = relative
        .iter()
        .map(|name| {
            (
                name.clone(),
                fs::read(app.join("Temp").join(name)).unwrap(),
            )
        })
        .collect();
    let report_again = cache_files_at_exit(&app, &fake_resources);
    assert_eq!(report_again, report);
    for (name, bytes) in &written {
        assert_eq!(
            &fs::read(app.join("Temp").join(name)).unwrap(),
            bytes,
            "{name}"
        );
    }
    // Second run reads the already-merged guids.cache and keeps the same set.
    assert_eq!(
        fs::read_to_string(app.join("Temp/guids.cache")).unwrap(),
        guids_text
    );

    // Missing Temp / EditorFiles / source_xml / res/cache: helper still runs,
    // creates Temp, writes an empty valid.cache + reserved guids, and warns
    // about missing UI texts and res/cache lists (no fabrication).
    let empty_res_root = dir.path().join("empty-resources");
    fs::create_dir_all(empty_res_root.join("res/cache")).unwrap();
    let empty_modtool = empty_res_root.join("ModTool");
    fs::create_dir_all(&empty_modtool).unwrap();
    let empty_resources = Resources::discover(
        None,
        Some(&empty_res_root.join("res")),
        None,
        None,
        Some(&empty_modtool),
    );
    let app2 = dir.path().join("app2");
    let missing = cache_files_at_exit(&app2, &empty_resources);
    assert!(!missing.refused);
    assert_eq!(missing.files_written.len(), 12);
    assert!(
        missing
            .warnings
            .iter()
            .any(|warning| warning.contains("cannot load UI texts")),
        "{:?}",
        missing.warnings
    );
    assert_eq!(
        missing
            .warnings
            .iter()
            .filter(|warning| warning.contains("no source lines"))
            .count(),
        7,
        "{:?}",
        missing.warnings
    );
    assert_eq!(fs::metadata(app2.join("Temp/valid.cache")).unwrap().len(), 0);
    assert_eq!(
        fs::read_to_string(app2.join("Temp/history.cache")).unwrap(),
        History::new().to_cache(0)
    );
    let reserved_guids = fs::read_to_string(app2.join("Temp/guids.cache")).unwrap();
    assert_eq!(reserved_guids.lines().count(), RESERVED_USED_GUID_COUNT);
    assert!(reserved_guids.contains("1700009001\r\n"));
    assert!(!app2.join("EditorFiles").exists());
}

// ---------------------------------------------------------------------------
// 16. _STARTUP hotkeys ISPRESSED(10/12) (42951–42957): Alt clears quick
//     files, Shift purges Temp before crash recovery/cache intact check
// ---------------------------------------------------------------------------

#[test]
fn startup_hotkeys_alt_clears_quick_files_and_shift_purges_temp_before_crash_check() {
    let resources = resources();
    let dir = tempfile::tempdir().unwrap();
    let game = make_game(dir.path(), "game", false);

    // Alt (ISPRESSED(12) = VK_MENU): removes Temp\*.quick only.
    let app_alt = dir.path().join("app-alt");
    write_cache_intact_markers(&app_alt);
    english_settings(&game).save(&app_alt).unwrap();
    write_str(&app_alt, "Temp/products.quick", "q");
    write_str(&app_alt, "Temp/farms_SysListView32_1.quick", "q");
    write_str(&app_alt, "Temp/keep.txt", "keep");
    write_str(&app_alt, "Temp/keep.cache", "keep");
    let mut alt_options =
        StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_alt);
    alt_options.game_dir = Some(game.clone());
    alt_options.headless = true;
    alt_options.startup_hotkeys = Some(StartupHotkeys {
        alt_clear_quick: true,
        shift_purge_temp: false,
    });
    let alt = run_startup(std::ptr::null_mut(), &alt_options).expect("alt hotkey run");
    assert!(alt.warnings.is_empty(), "{:?}", alt.warnings);
    assert!(alt.hotkeys.alt_pressed);
    assert!(!alt.hotkeys.shift_pressed);
    assert_eq!(alt.hotkeys.quick_files_deleted, 2);
    assert!(!alt.hotkeys.temp_purged);
    assert!(alt.hotkeys.warnings.is_empty());
    assert!(!app_alt.join("Temp/products.quick").exists());
    assert!(
        !app_alt
            .join("Temp/farms_SysListView32_1.quick")
            .exists()
    );
    assert!(app_alt.join("Temp/keep.txt").is_file());
    assert!(app_alt.join("Temp/keep.cache").is_file());
    // Intact-cache path was kept: no CLEANUP/cache phases.
    assert!(alt.cleanup_report.is_none());
    assert!(alt.progress_phases.is_empty());
    let lines = startup_report_lines(&alt);
    assert!(lines.iter().any(|line| {
        line == "hotkeys: alt=true shift=false quick_deleted=2 temp_purged=false"
    }));

    // Shift (ISPRESSED(10) = VK_SHIFT): purges Temp before the crash check, so
    // a pre-existing Temp/app_running is removed without a crash prompt, the
    // seeds are recreated, and the intact cache plan is invalidated.
    let app_shift = dir.path().join("app-shift");
    write_makeassets_fixture(&app_shift);
    write_cache_intact_markers(&app_shift);
    english_settings(&game).save(&app_shift).unwrap();
    fs::write(app_shift.join("Temp/app_running"), b"app is running\r\n").unwrap();
    write_str(&app_shift, "Temp/old.txt", "old");
    write_str(&app_shift, "Temp/old.quick", "q");
    write_str(&app_shift, "Temp/Population/old.txt", "old");
    let mut shift_options =
        StartupOptions::new(std::ptr::null_mut(), &resources).with_app_dir(&app_shift);
    shift_options.game_dir = Some(game.clone());
    shift_options.headless = true;
    shift_options.startup_hotkeys = Some(StartupHotkeys {
        alt_clear_quick: false,
        shift_purge_temp: true,
    });
    let plan = plan_startup(&shift_options);
    assert!(plan.cache_intact);
    let shift = run_startup(std::ptr::null_mut(), &shift_options).expect("shift hotkey run");
    assert!(shift.warnings.is_empty(), "{:?}", shift.warnings);
    assert!(!shift.hotkeys.alt_pressed);
    assert!(shift.hotkeys.shift_pressed);
    assert!(shift.hotkeys.temp_purged);
    assert_eq!(shift.hotkeys.quick_files_deleted, 0);
    // The purge removed the crash marker before 42958, so no crash recovery ran.
    assert!(!shift.crash_marker_found);
    assert!(!shift.crash_purged);
    // CACHEINTACT is evaluated after the purge: the full cache build runs.
    assert!(shift.plan.cache_intact);
    assert!(shift.caches_built);
    assert!(shift.cleanup_report.is_some());
    assert_eq!(
        shift.seeds_copied,
        [SEED_POPULATION, SEED_DOCKLANDS, SEED_RESEARCH]
    );
    assert!(!app_shift.join("Temp/old.txt").exists());
    assert!(!app_shift.join("Temp/old.quick").exists());
    assert!(!app_shift.join("Temp/Population/old.txt").exists());
    assert!(app_shift.join("Temp/Population").is_dir());
    assert!(app_shift.join("Temp/app_running").is_file());
    let label_texts: Vec<&str> = shift
        .progress_phases
        .iter()
        .map(|phase| phase.main_text.as_str())
        .collect();
    assert!(label_texts.contains(&PHASE_CLEANING_UP));
    assert!(label_texts.contains(&PHASE_CREATING_CACHE));
    assert!(label_texts.contains(&PHASE_READ_TEXTS));
}
