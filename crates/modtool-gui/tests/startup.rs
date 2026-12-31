//! Tests of the program start (`src/startup.rs`) with a small made-up game and
//! ModTool folder.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use modtool_features::settings::{APP_VERSION, Settings, write_welcome_marker};
use modtool_features::translation::{GameLanguage, Language};
use modtool_gui::data::texts::GameTexts;
use modtool_gui::program::resources::Resources;
use modtool_gui::program::startup::{Started, StartupKeys, run_startup};
use modtool_gui::ui::form::Lang;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    IsWindowEnabled, VK_ESCAPE, VK_N, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, IsWindowVisible, KillTimer, PostMessageW, SetTimer, WM_CLOSE, WM_KEYDOWN,
};

const ASSETS: &str = r#"<AssetList><Groups><Group><Assets>
  <Asset><Template>Product</Template><Values>
    <Standard><GUID>5010</GUID><Name>product</Name><IconFilename>data/ui/2kimages/main/3dicons/icon_test.png</IconFilename></Standard>
    <Product><ProductCategory>30</ProductCategory><AssociatedRegion>Moderate</AssociatedRegion></Product>
  </Values></Asset>
  <Asset><Template>GuildhouseItem</Template><Values>
    <Standard><GUID>5011</GUID><Name>item</Name></Standard>
    <Item><Rarity>Rare</Rarity></Item>
  </Values></Asset>
  <Asset><Template>Product</Template><Values>
    <Standard><GUID>5380</GUID><Name>squid</Name></Standard>
  </Values></Asset>
</Assets></Group></Groups></AssetList>"#;

const TEMPLATES: &str = r#"<Templates><Group>
  <Template><Name>Product</Name><Properties>
    <Standard /><Product /><Cost><Costs><Item><Amount>50</Amount></Item></Costs></Cost>
  </Properties></Template>
  <Template><Name>GuildhouseItem</Name><Properties>
    <Standard /><Item><Allocation>GuildHouse</Allocation></Item>
  </Properties></Template>
</Group></Templates>"#;

const PROPERTIES: &str = r#"<Properties><Groups><Group><DefaultValues>
  <Standard><InfoDescription>0</InfoDescription></Standard>
</DefaultValues></Group></Groups></Properties>"#;

const TEXTS: &str = r#"<TextExport><Texts>
  <Text><GUID>5010</GUID><Text>Coffee</Text></Text>
  <Text><GUID>5011</GUID><Text>Item</Text></Text>
</Texts></TextExport>"#;

const DEFAULTS: StartupKeys = StartupKeys {
    alt: false,
    ctrl: false,
    shift: false,
};

/// A folder with a game, a shipped ModTool and an empty home folder.
struct Setup {
    _dir: tempfile::TempDir,
    root: PathBuf,
    resources: Resources,
}

impl Setup {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        let shipped = root.join("shipped");
        for (name, text) in [
            ("bin/include_texts.txt", "5011\n"),
            ("res/ModToolLogo/data/ui/video/intro_vid.bik", "video"),
            (
                "res/ModToolLogo/data/config/export/main/asset/assets.xml",
                "<ModOps />",
            ),
            ("EditorFiles/Population/1010343 [House].xml", "<Asset />"),
            (
                "EditorFiles/TradeContractFeature/601470 [Speicherstadt].xml",
                "<Asset />",
            ),
            (
                "EditorFiles/TradeContractFeature/DocklandsTrigger.xml",
                "<Asset />",
            ),
            (
                "EditorFiles/ResearchFeature/120244 [ResearchFeature].xml",
                "<Asset />",
            ),
            (
                "EditorFiles/ResearchFeature/data/modgraphics/icons/research.png",
                "png",
            ),
            ("EditorFiles/_lGlobalBuildMenu/org/000000 Menu.xml", "org"),
            (
                "EditorFiles/_pProductsRaw/xml.list",
                "5010 [Coffee].xml\r\n",
            ),
        ] {
            write(&shipped.join(name), text);
        }
        let pictures = Resources::discover(None, None, None, None, None).res_dir;
        let resources = Resources::discover(None, pictures.as_deref(), None, None, Some(&shipped));
        fs::create_dir_all(root.join("game/maindata")).unwrap();
        fs::create_dir_all(root.join("game/mods")).unwrap();
        Self {
            _dir: dir,
            root,
            resources,
        }
    }

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    fn game(&self) -> PathBuf {
        self.root.join("game")
    }

    fn save_settings(&self, change: impl FnOnce(&mut Settings)) {
        let mut settings = Settings {
            language: Language::English,
            game_language: GameLanguage::english(),
            game_path: self.game(),
            intro: false,
            ..Settings::default()
        };
        change(&mut settings);
        settings.save(&self.home()).unwrap();
    }

    fn settings(&self) -> Settings {
        Settings::load(&self.home()).unwrap().settings
    }

    /// The first start is done: game files, `_tAll` and caches are there.
    fn finished(self) -> Self {
        self.write_archive("data0.rda", &game_files(ASSETS));
        self.save_settings(|_| {});
        assert!(self.start(DEFAULTS).is_some());
        write_welcome_marker(&self.home(), APP_VERSION).unwrap();
        fs::remove_file(self.home().join("Temp/app_running")).unwrap();
        self
    }

    fn write_archive(&self, name: &str, files: &[(&str, &[u8])]) {
        fs::write(self.game().join("maindata").join(name), rda(files)).unwrap();
    }

    fn start(&self, keys: StartupKeys) -> Option<Started<'_>> {
        run_startup(&self.home(), &self.resources, Lang::English, keys).unwrap()
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn game_files(assets: &str) -> Vec<(&str, &[u8])> {
    vec![
        (
            "data/config/export/main/asset/assets.xml",
            assets.as_bytes(),
        ),
        (
            "data/config/export/main/asset/templates.xml",
            TEMPLATES.as_bytes(),
        ),
        (
            "data/config/export/main/asset/properties.xml",
            PROPERTIES.as_bytes(),
        ),
        ("data/config/gui/texts_english.xml", TEXTS.as_bytes()),
        ("data/config/gui/texts_french.xml", TEXTS.as_bytes()),
    ]
}

/// An archive (version 2.2) with one unpacked block.
fn rda(files: &[(&str, &[u8])]) -> Vec<u8> {
    const FIRST_BLOCK: usize = 0x310;
    let mut archive = vec![0u8; modtool_formats::rda::RDA_HEADER_SIZE];
    let magic = modtool_formats::rda::RDA_MAGIC_V22;
    archive[..magic.len()].copy_from_slice(magic);
    let mut directory = Vec::new();
    for (name, bytes) in files {
        let mut entry: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        entry.resize(0x208, 0);
        let size = bytes.len() as u64;
        for number in [archive.len() as u64, size, size, 1234, 0] {
            entry.extend_from_slice(&number.to_le_bytes());
        }
        directory.extend_from_slice(&entry);
        archive.extend_from_slice(bytes);
    }
    archive.extend_from_slice(&directory);
    let block = archive.len() as u64;
    let size = directory.len() as u64;
    archive.extend_from_slice(&0u32.to_le_bytes());
    archive.extend_from_slice(&(files.len() as u32).to_le_bytes());
    for number in [size, size, block + 0x20] {
        archive.extend_from_slice(&number.to_le_bytes());
    }
    archive[FIRST_BLOCK..FIRST_BLOCK + 8].copy_from_slice(&block.to_le_bytes());
    archive
}

/// A picture of 4x4 pixels in DXT1 format.
fn dds() -> Vec<u8> {
    let mut words = [0u32; 31];
    words[..7].copy_from_slice(&[124, 0x0008_1007, 4, 4, 8, 0, 1]);
    words[18] = 32;
    words[19] = 4;
    words[20] = u32::from_le_bytes(*b"DXT1");
    words[26] = 0x1000;
    let mut picture = b"DDS ".to_vec();
    picture.extend(words.iter().flat_map(|word| word.to_le_bytes()));
    picture.extend([0x00, 0xF8, 0x1F, 0x00, 0, 0, 0, 0]);
    picture
}

/// Presses a key in the windows of this thread until it is dropped; 0 closes
/// them.
struct PressKey(usize);

static KEY: AtomicU32 = AtomicU32::new(0);

impl PressKey {
    fn new(key: u16) -> Self {
        unsafe extern "system" fn post(window: HWND, _: LPARAM) -> i32 {
            let key = KEY.load(Ordering::Relaxed) as usize;
            unsafe {
                if IsWindowVisible(window) != 0 && IsWindowEnabled(window) != 0 {
                    let message = if key == 0 { WM_CLOSE } else { WM_KEYDOWN };
                    PostMessageW(window, message, key, 0);
                }
            }
            1
        }
        unsafe extern "system" fn tick(_: HWND, _: u32, _: usize, _: u32) {
            unsafe {
                EnumThreadWindows(GetCurrentThreadId(), Some(post), 0);
            }
        }
        KEY.store(u32::from(key), Ordering::Relaxed);
        Self(unsafe { SetTimer(std::ptr::null_mut(), 0, 200, Some(tick)) })
    }
}

impl Drop for PressKey {
    fn drop(&mut self) {
        unsafe {
            KillTimer(std::ptr::null_mut(), self.0);
        }
    }
}

#[test]
fn the_first_start_extracts_splits_and_builds_the_caches() {
    let setup = Setup::new();
    let icon = dds();
    setup.write_archive(
        "data0.rda",
        &[
            ("data/config/export/main/asset/assets.xml", b"<Old />"),
            ("data/graphics/ship.cfg", b"config"),
        ],
    );
    let mut files = game_files(ASSETS);
    files.extend([
        ("data/ui/2kimages/main/3dicons/icon_test_0.dds", &icon[..]),
        ("data/ui/2kimages/main/3dicons/icon_test_1.dds", b"small"),
        ("data/other/readme.txt", b"not needed"),
    ]);
    setup.write_archive("data1.rda", &files);
    setup.save_settings(|settings| settings.last_product = "7".to_owned());

    let started = setup.start(DEFAULTS).expect("no reason to stop");
    assert!(started.welcome);
    assert_eq!(started.settings.last_product, "1010192");
    drop(started);

    let home = setup.home();
    let read = |name: &str| fs::read_to_string(home.join(name)).expect(name);
    // The newer archive wins; other files stay in the archives.
    assert_eq!(read("source_xml/assets.xml"), ASSETS);
    // Models follow in the background.
    let waiting = home.join("modgraphics/not_unpacked.txt");
    let start = std::time::Instant::now();
    while waiting.exists() && start.elapsed().as_secs() < 30 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!waiting.exists(), "the models are not unpacked");
    assert_eq!(read("modgraphics/data/graphics/ship.cfg"), "config");
    assert!(!home.join("modgraphics/data/other").exists());
    let icons = home.join("modgraphics/data/ui/2kimages/main/3dicons");
    let names: Vec<_> = fs::read_dir(&icons)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["icon_test.png"]);

    assert_eq!(read("EditorFiles/_tAll/_done"), "done\r\n");
    assert!(read("EditorFiles/_tAll/5010 [Coffee].xml").contains("<Amount>50</Amount>"));
    assert!(read("bin/collection.xml").contains("<GUID>5010</GUID>"));
    assert!(read("Temp/texts_English.cache").contains("5010->Coffee"));
    assert!(read("Temp/icons.cache").contains("icon_test.png"));
    // Standard data of the editors and shipped lists.
    assert!(home.join("Temp/product_ids.cache").is_file());
    assert!(home.join("Temp/Population/1010343 [House].xml").is_file());
    assert!(
        home.join("Temp/Docklands/601470 [Speicherstadt].xml")
            .is_file()
    );
    assert!(
        home.join("modgraphics/data/modgraphics/icons/research.png")
            .is_file()
    );
    assert_eq!(read("EditorFiles/_lGlobalBuildMenu/000000 Menu.xml"), "org");
    // The list knows an object of the game that is newer than ModTool.
    let goods = read("EditorFiles/_pProductsRaw/xml.list");
    assert!(goods.starts_with("5010 [Coffee].xml\r\n5380 ["), "{goods}");
    assert!(home.join("Temp/app_running").is_file());
    assert_eq!(setup.settings().last_product, "1010192");
}

#[test]
fn a_later_start_only_adds_new_mods_to_the_collection() {
    let setup = Setup::new().finished();
    let home = setup.home();
    setup.save_settings(|settings| settings.last_product = "5010".to_owned());
    let collection = home.join("bin/collection.xml");
    let changed = || fs::metadata(&collection).unwrap().modified().unwrap();
    let before = changed();
    write(&home.join("Temp/products.quick"), "unsaved");

    let started = setup.start(DEFAULTS).unwrap();
    assert!(!started.welcome);
    assert_eq!(started.settings.last_product, "5010");
    drop(started);
    assert_eq!(changed(), before);
    assert!(home.join("Temp/products.quick").is_file());

    fs::remove_file(home.join("Temp/app_running")).unwrap();
    write(
        &home.join("EditorFiles/_tAll/1400000000 [New_MOD].xml"),
        "<ModOps><ModOp Type=\"add\"><Asset><Template>Product</Template><Values><Standard>\
         <GUID>1400000000</GUID></Standard></Values></Asset></ModOp></ModOps>",
    );
    assert!(setup.start(DEFAULTS).is_some());
    let text = fs::read_to_string(&collection).unwrap();
    assert!(text.contains("1400000000"));
}

#[test]
fn a_new_language_or_a_moved_program_gets_new_caches() {
    let setup = Setup::new().finished();
    setup.save_settings(|settings| {
        settings.language = Language::French;
        settings.game_language = GameLanguage::from_language(Language::French);
        settings.last_product = "5010".to_owned();
    });
    let table = setup.home().join("Temp/texts_french.cache");
    assert!(!table.exists());
    let started = setup.start(DEFAULTS).unwrap();
    assert_eq!(started.settings.last_product, "5010");
    drop(started);
    let texts = GameTexts::load_table(&table).unwrap();
    assert_eq!(texts.text_for_id("5010"), "Coffee");

    // With its text table nothing is made again.
    let cache = setup.home().join("Temp/icons.cache");
    fs::remove_file(setup.home().join("Temp/app_running")).unwrap();
    write(&cache, "5010->C:\\old.png\r\n");
    assert!(setup.start(DEFAULTS).is_some());
    let text = fs::read_to_string(&cache).unwrap();
    assert_eq!(text, "5010->C:\\old.png\r\n");

    fs::remove_file(setup.home().join("Temp/app_running")).unwrap();
    write(&cache, "5010->C:\\gone\\res\\noicon.png\r\n");
    assert!(setup.start(DEFAULTS).is_some());
    let text = fs::read_to_string(&cache).unwrap();
    assert!(!text.contains("gone"), "{text}");
}

#[test]
fn an_update_of_the_program_renews_the_lists() {
    let setup = Setup::new().finished();
    let files = setup.home().join("EditorFiles");
    let list = files.join("_pProductsRaw/xml.list");
    // A list of an older version, which did not know the squid (5380) yet.
    write(&files.join("newer_objects.txt"), "_pProductsRaw: 5010");
    write(&list, "5010 [Coffee].xml\r\n");
    let cache = setup.home().join("Temp/outputs.cache");
    let built = fs::metadata(&cache).unwrap().modified().unwrap();
    assert!(setup.start(DEFAULTS).is_some());
    let text = fs::read_to_string(&list).unwrap();
    assert_eq!(text, "5010 [Coffee].xml\r\n5380 [squid].xml\r\n");
    // Only the lists are renewed, the caches are not built again.
    assert_eq!(fs::metadata(&cache).unwrap().modified().unwrap(), built);

    // The next start leaves them alone.
    fs::remove_file(setup.home().join("Temp/app_running")).unwrap();
    write(&list, "5010 [Coffee].xml\r\n");
    assert!(setup.start(DEFAULTS).is_some());
    let text = fs::read_to_string(&list).unwrap();
    assert_eq!(text, "5010 [Coffee].xml\r\n");
}

#[test]
fn temp_is_emptied_with_shift_or_after_a_crash_if_the_user_agrees() {
    let setup = Setup::new().finished();
    let temp = setup.home().join("Temp");
    let mark = |running: bool| {
        write(&temp.join("mine.txt"), "x");
        write(&temp.join("products.quick"), "x");
        match running {
            true => write(&temp.join("app_running"), "x"),
            false => drop(fs::remove_file(temp.join("app_running"))),
        }
    };

    mark(true);
    let key = PressKey::new(VK_N);
    drop(setup.start(DEFAULTS));
    drop(key);
    assert!(temp.join("mine.txt").is_file());

    mark(true);
    let key = PressKey::new(VK_RETURN);
    drop(setup.start(DEFAULTS));
    drop(key);
    assert!(!temp.join("mine.txt").exists());
    assert!(temp.join("icons.cache").is_file(), "caches are made again");

    mark(false);
    drop(setup.start(StartupKeys {
        alt: true,
        ..DEFAULTS
    }));
    assert!(temp.join("mine.txt").is_file());
    assert!(!temp.join("products.quick").exists());

    mark(true);
    drop(setup.start(StartupKeys {
        shift: true,
        ..DEFAULTS
    }));
    assert!(!temp.join("mine.txt").exists());
}

/// The original kept its lists until a crash, whatever happened to the game.
#[test]
fn a_changed_game_and_changed_mods_are_noticed() {
    let setup = Setup::new().finished();
    let home = setup.home();
    let read = |name: &str| fs::read_to_string(home.join(name)).unwrap();
    let restart = || {
        drop(setup.start(DEFAULTS));
        fs::remove_file(home.join("Temp/app_running")).unwrap();
    };
    assert!(home.join("bin/made-of.txt").is_file());

    // Nothing has changed: nothing is read anew.
    write(&home.join("source_xml/assets.xml"), "kept");
    restart();
    assert_eq!(read("source_xml/assets.xml"), "kept");

    // The game brings an update.
    let newer = ASSETS.replace("<Name>squid</Name>", "<Name>octopus</Name>");
    setup.write_archive("data0.rda", &game_files(&newer));
    restart();
    assert_eq!(read("source_xml/assets.xml"), newer);
    let split = fs::read_dir(home.join("EditorFiles/_tAll"))
        .unwrap()
        .flatten()
        .find(|file| file.file_name().to_string_lossy().starts_with("5380 "))
        .expect("the object of the newer game");
    assert!(
        fs::read_to_string(split.path())
            .unwrap()
            .contains("octopus")
    );

    // A mod is installed in the game.
    let guids = home.join("Temp/guids.cache");
    let before = fs::metadata(&guids).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    write(
        &setup
            .game()
            .join("mods/[Test] one more/data/config/export/main/asset/assets.xml"),
        "<ModOps><ModOp Type=\"addNextSibling\" GUID=\"5380\"><Asset><Template>Product</Template><Values>\
         <Standard><GUID>1500000001</GUID><Name>of a mod</Name></Standard></Values></Asset></ModOp></ModOps>",
    );
    restart();
    assert!(fs::metadata(&guids).unwrap().modified().unwrap() > before);
    assert!(read("Temp/guids.cache").contains("1500000001"));

    // And again nothing.
    let before = fs::metadata(&guids).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    restart();
    assert_eq!(fs::metadata(&guids).unwrap().modified().unwrap(), before);
}

#[test]
fn the_intro_follows_the_setting() {
    let setup = Setup::new().finished();
    let video = setup
        .game()
        .join("mods/ModToolLogo/data/ui/video/intro_vid.bik");
    setup.save_settings(|settings| settings.intro = true);
    drop(setup.start(DEFAULTS));
    assert!(video.is_file());
    fs::remove_file(setup.home().join("Temp/app_running")).unwrap();
    setup.save_settings(|settings| settings.intro = false);
    drop(setup.start(DEFAULTS));
    assert!(!video.exists());
}

#[test]
fn the_program_ends_without_a_game_or_when_the_user_cancels() {
    let setup = Setup::new();
    // The first-run dialog comes because there are no settings yet. It knows
    // no Escape (55290).
    let key = PressKey::new(0);
    assert!(setup.start(DEFAULTS).is_none());
    assert!(!setup.home().join("AssetEditor.ini").exists());
    drop(key);

    let _key = PressKey::new(VK_ESCAPE);

    setup.save_settings(|_| {});
    assert!(setup.start(DEFAULTS).is_none(), "data0.rda is missing");

    fs::write(setup.game().join("maindata/data0.rda"), "damaged").unwrap();
    let error = run_startup(&setup.home(), &setup.resources, Lang::English, DEFAULTS)
        .err()
        .unwrap();
    assert!(error.contains("data0.rda"), "{error}");
}

#[test]
fn a_missing_mod_folder_is_created_with_a_warning() {
    let setup = Setup::new().finished();
    fs::remove_dir_all(setup.game().join("mods")).unwrap();
    let _key = PressKey::new(VK_ESCAPE);
    assert!(setup.start(DEFAULTS).is_some());
    assert!(setup.game().join("mods").is_dir());
}
