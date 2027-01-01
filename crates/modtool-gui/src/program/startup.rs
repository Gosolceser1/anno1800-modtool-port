//! Program start (`_STARTUP` 42903): first-run dialog, title splash,
//! extracting and splitting the game files, standard data and caches.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::SystemTime;

use modtool_anno::cache::{
    CacheBuilder, CacheLayout, CacheMode, CacheOptions, complete_lists, lists_are_complete,
};
use modtool_anno::legacy_split::{
    LegacySplitOptions, LocalSource, ModToolTargets, OverwritePolicy, run_legacy_split,
};
use modtool_anno::progress::{self, Progress};
use modtool_features::docklands::{DocklandsConfig, DocklandsController};

use modtool_features::research::{ResearchLayout, restore_research};
use modtool_features::settings::{
    AppPaths, Settings, TextureQuality, app_running_marker_present, apply_intro_setting,
    first_run_due, mark_app_running,
};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;

use crate::program::extract::{self, Step};
use crate::program::resources::Resources;
use crate::program::splash::{TITLE, TITLE_EXTRACTING, TitleSplash, WaitSplash};
use crate::ui::form::COL_RED;
use crate::ui::form::{Lang, translate};
use crate::ui::native::{editor_origin, set_editor_origin};
use crate::windows::popups::{
    InfoMsgOptions, ProgressOptions, ProgressOverlay, YesNoOptions, YesNoResult, run_info_msg,
    run_with_status, yes_no,
};
use modtool_core::files::copy_tree;

/// Keys that were held while the program started.
#[derive(Debug, Clone, Copy, Default)]
pub struct StartupKeys {
    /// Forget the unsaved editor contents.
    pub alt: bool,
    /// Show the first-run dialog again.
    pub ctrl: bool,
    /// Empty `Temp`.
    pub shift: bool,
}

impl StartupKeys {
    pub fn pressed() -> Self {
        let held = |key: u16| unsafe { GetAsyncKeyState(i32::from(key)) } < 0;
        Self {
            alt: held(VK_MENU),
            ctrl: held(VK_CONTROL),
            shift: held(VK_SHIFT),
        }
    }
}

/// The program can open an editor. The title splash stays until this is
/// dropped.
pub struct Started<'a> {
    pub settings: Settings,
    /// First start of this version: show the welcome page.
    pub welcome: bool,
    _stage: Stage<'a>,
}

/// `_STARTUP` (42903). `None` when the user cancels or the game files are
/// missing; the program then ends. `lang` is the language of the first-run
/// dialog.
pub fn run_startup<'a>(
    home: &Path,
    resources: &'a Resources,
    lang: Lang,
    keys: StartupKeys,
) -> Result<Option<Started<'a>>, String> {
    let paths = AppPaths::new(home);
    let _ = fs::remove_file(home.join("debug.txt"));
    paths
        .ensure_working_dirs()
        .map_err(|error| error.to_string())?;

    // INILOAD (55108)
    let loaded = crate::program::settings::load_or_ask(home, lang, resources, keys.ctrl)?;
    let Some((mut settings, quality)) = loaded else {
        return Ok(None);
    };
    let game = settings.game_path.clone();
    if let Some(origin) = saved_origin(&settings) {
        set_editor_origin(origin);
    }

    // The original never looked whether the game or its mods had changed
    // since its lists were made; they stayed as they were until a crash.
    let stamp = Stamp::of(&game);
    let split_done = paths.editor_files_all_dir().join(SPLIT_DONE);
    match stamp.changed_since(home, &paths.assets_xml()) {
        Changed::Game => {
            crate::program::timing::mark("the game has changed: its files are read anew");
            let _ = fs::remove_file(paths.assets_xml());
            let _ = fs::remove_file(&split_done);
            let _ = fs::remove_file(home.join("Temp").join("guids.cache"));
        }
        Changed::Mods => {
            crate::program::timing::mark("the mods have changed: the lists are made anew");
            let _ = fs::remove_file(home.join("Temp").join("guids.cache"));
        }
        Changed::Nothing => {}
    }
    let extract = !paths.assets_xml().is_file();
    if !extract && split_done.is_file() {
        // The largest file, read beside all other steps. It is read again if one of them renews it.
        let collection = home.join("bin").join(crate::data::loader::COLLECTION_FILE);
        std::thread::spawn(move || {
            let _ = crate::data::loader::load_assets_file(&collection, &mut |_| {});
        });
    }
    let mut stage = Stage::new(resources, &settings);
    stage.show_title(match extract {
        true => TITLE_EXTRACTING,
        false => TITLE,
    });
    stage.prepare_home(home)?;
    if extract {
        let archive = extract::latest_archive(&game.join("maindata"));
        if !game.join("maindata").join(&archive).is_file() {
            stage.message(&format!("{archive} not found."));
            return Ok(None);
        }
        stage.extract(&game, home, quality)?;
    }

    // 42939
    let mods = game.join("mods");
    if !mods.is_dir() {
        if game.is_dir() {
            warn(fs::create_dir(&mods));
        }
        let text = stage.text("Mod folder not found. Make sure modLoader is installed.");
        stage.message(&format!("Anno 1800 ModTool\r\n\r\n{text}"));
    }
    super::game_models::open(home, &game);
    let split = !split_done.is_file();
    if split {
        stage.show_title(TITLE_EXTRACTING);
        stage.split_assets(home, &settings)?;
    }
    stage.show_title(TITLE);

    let temp = paths.temp_dir();
    create_dir(&temp)?;
    if keys.alt {
        delete_files(&temp, "quick");
    }
    let crashed = !keys.shift
        && app_running_marker_present(home)
        && stage.ask(&stage.text("ModTool has crashed... Purging cache now."));
    if keys.shift || crashed {
        fs::remove_dir_all(&temp).map_err(|error| failed(&temp, &error))?;
        create_dir(&temp)?;
    }
    stage.seed_temp(home, &settings);
    mark_app_running(home).map_err(|error| error.to_string())?;

    stage.show_wait();
    let text_table = settings.effective_game_language(home).cache_file_name();
    if !split && cache_intact(home) {
        // After an update of the program only the lists are renewed; the
        // caches do not depend on them.
        let lists = paths.editor_files_dir();
        if !lists_are_complete(&lists) {
            complete_lists(&lists).map_err(|error| failed(&lists, &error))?;
            // The picker keeps the lists in files of its own.
            for file in fs::read_dir(&temp).into_iter().flatten().flatten() {
                if file.path().extension().is_some_and(|kind| kind == "quick") {
                    let _ = fs::remove_file(file.path());
                }
            }
        }
        if temp.join(text_table).is_file() {
            stage.refresh_collection(home, &settings)?;
        } else {
            // The language was changed: the original shows numbers then.
            stage.create_cache(home, &settings)?;
        }
    } else {
        stage.create_cache(home, &settings)?;
        // 43025-43030
        for (last, guid) in [
            (&mut settings.last_public, "1010362"),
            (&mut settings.last_vehicle, "112084"),
            (&mut settings.last_product, "1010192"),
            (&mut settings.last_farm, "1010330"),
            (&mut settings.last_factory, "1010324"),
            (&mut settings.last_item, "192450"),
        ] {
            guid.clone_into(last);
        }
    }
    stage.load_dictionaries(home)?;
    stage.hide_wait();

    // The installed intro follows the setting (43048).
    let intro_source = resources
        .modtool_dir
        .as_deref()
        .filter(|folder| folder.join("res").join("ModToolLogo").is_dir());
    if let Some(source) = intro_source.filter(|_| mods.is_dir()) {
        warn(apply_intro_setting(&settings, source, &game));
    }
    settings.save(home).map_err(|error| error.to_string())?;
    let build_menus = paths.editor_files_dir().join("_lGlobalBuildMenu");
    copy_folder(&build_menus.join("org"), &build_menus);
    super::game_models::start();
    let lists = paths.editor_files_dir();
    std::thread::spawn(move || modtool_features::triggers::read_ahead(&lists));
    stamp.keep(home);
    Ok(Some(Started {
        welcome: first_run_due(home),
        settings,
        _stage: stage,
    }))
}

/// `CACHEFILES` (61324) at the end of the program. The other caches only
/// change when an object is saved.
pub(crate) fn write_exit_caches(home: &Path) {
    let guids: String = crate::data::guids::used_guids()
        .iter()
        .map(|guid| format!("{guid}\r\n"))
        .collect();
    warn(fs::write(home.join("Temp").join("guids.cache"), guids));
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

/// The windows shown while the program starts.
struct Stage<'a> {
    // Dropped in this order: the later windows own the earlier ones.
    bar: Option<ProgressOverlay>,
    wait: Option<WaitSplash>,
    title: Option<TitleSplash>,
    resources: &'a Resources,
    lang: Lang,
}

impl<'a> Stage<'a> {
    fn new(resources: &'a Resources, settings: &Settings) -> Self {
        Self {
            bar: None,
            wait: None,
            title: None,
            resources,
            lang: settings.language,
        }
    }

    fn text(&self, key: &str) -> String {
        translate(self.lang, key)
    }

    /// `TITLESPLASH` (43308).
    fn show_title(&mut self, picture: &'static str) {
        if self
            .title
            .as_ref()
            .is_some_and(|title| title.picture == picture)
        {
            return;
        }
        if let Some(title) = warn(TitleSplash::open(picture, self.resources)) {
            self.title = Some(title);
        }
    }

    fn title_window(&self) -> HWND {
        self.title
            .as_ref()
            .map_or(std::ptr::null_mut(), |title| title.form.hwnd)
    }

    /// `SHOWINFOMSG` in red, until the user closes it.
    fn message(&self, text: &str) {
        let options = InfoMsgOptions {
            text: text.to_owned(),
            color: COL_RED,
            parent: Some(self.title_window()),
            ..InfoMsgOptions::default()
        };
        run_info_msg(self.title_window(), &options, self.resources);
    }

    fn ask(&self, text: &str) -> bool {
        let options = YesNoOptions {
            text,
            ..YesNoOptions::default()
        };
        yes_no(self.title_window(), self.lang, self.resources, &options) == YesNoResult::Yes
    }

    /// `_PROGRESSON` (63160) and `_PROGRESSSET` (63217).
    fn show_progress(&mut self, main: &str, sub: &str, percent: usize) {
        if self.bar.is_none() {
            let title = self.title_window();
            let mut area: RECT = unsafe { std::mem::zeroed() };
            let known = !title.is_null() && unsafe { GetWindowRect(title, &mut area) } != 0;
            let options = ProgressOptions {
                parent: Some(title),
                position: known.then_some((
                    (area.left + area.right - 460) / 2,
                    (area.top + area.bottom - 87) / 2 + 76,
                )),
                ..ProgressOptions::main(main, sub)
            };
            self.bar = warn(ProgressOverlay::open(&options, self.resources));
        }
        if let Some(bar) = &mut self.bar {
            // An empty text would keep the old one.
            let sub = if sub.is_empty() { " " } else { sub };
            bar.set_progress(percent as i32, main, sub);
        }
    }

    /// `SHOWWAITSPLASH` with the bar of `_PROGRESSONSTART` (42991, 43034).
    fn show_wait(&mut self) {
        let title = self.title_window();
        self.wait = warn(WaitSplash::at_start(title, self.lang, self.resources));
        let (x, y) = editor_origin();
        let owner = self.wait.as_ref().map(|wait| wait.form.hwnd);
        let options = ProgressOptions {
            parent: owner.or(Some(title)),
            position: Some((x + 583, y + 692 - 260)),
            ..ProgressOptions::start()
        };
        self.bar = warn(ProgressOverlay::open(&options, self.resources));
    }

    fn hide_wait(&mut self) {
        self.bar = None;
        self.wait = None;
    }

    /// The three labels of the wait splash and its bar.
    fn wait_status(&mut self, left: &str, middle: &str, right: &str, percent: usize) {
        if let Some(wait) = &self.wait {
            wait.set_texts(&self.text(middle), &self.text(left), right);
        }
        if let Some(bar) = &mut self.bar {
            bar.set_percent(percent as i32);
        }
    }

    fn run<S: Send, T: Send>(
        &mut self,
        work: impl FnOnce(mpsc::Sender<S>) -> T + Send,
        show: impl Fn(&mut Self, S),
    ) -> T {
        run_with_status(work, |status| show(self, status))
    }

    /// [`Self::run`] for the work of `modtool_anno`.
    fn run_steps<T: Send>(
        &mut self,
        work: impl FnOnce() -> T + Send,
        show: impl Fn(&mut Self, Progress),
    ) -> T {
        self.run(
            |sender| {
                let listener = move |step| drop(sender.send(step));
                progress::with_listener(listener, work)
            },
            show,
        )
    }

    // -- the long steps ------------------------------------------------------

    /// The first start copies the shipped files that the original changes in
    /// its own folder.
    fn prepare_home(&mut self, home: &Path) -> Result<(), String> {
        let resources = self.resources;
        let text = self.text("Getting ready...");
        let result = self.run(
            |sender| {
                crate::program::paths::prepare_home(home, resources, |percent| {
                    let _ = sender.send(percent);
                })
            },
            |stage, percent| stage.show_progress(&text, "", percent),
        );
        self.bar = None;
        crate::ui::form::load_user_translations(home);
        result
    }

    /// `RDAEXTRACTFILE` (43862).
    fn extract(&mut self, game: &Path, home: &Path, quality: TextureQuality) -> Result<(), String> {
        let result = self.run(
            |sender| {
                extract::extract_game_files(game, home, quality, &mut |step| {
                    let _ = sender.send(step);
                })
            },
            |stage, step: Step| {
                let main = stage.text(step.main);
                let sub = stage.text(step.sub) + &step.detail;
                stage.show_progress(&main, &sub, step.percent);
            },
        );
        self.bar = None;
        result
    }

    /// `MAKEASSETS` (43808): split the game's assets into `EditorFiles\_tAll`.
    fn split_assets(&mut self, home: &Path, settings: &Settings) -> Result<(), String> {
        let paths = AppPaths::new(home);
        let folder = paths.editor_files_all_dir();
        let source = LocalSource {
            assets: paths.assets_xml(),
            templates: paths.templates_xml(),
            properties: paths.properties_xml(),
            texts: Some(paths.texts_xml(&settings.effective_game_language(home))),
        };
        let mut options = LegacySplitOptions::new(source, &folder);
        options.fix = true;
        options.overwrite = OverwritePolicy::ReplaceOutputRoot;
        options.modtool = Some(ModToolTargets {
            sibling_root: paths.editor_files_dir(),
            // The cache builder writes it afterwards.
            collection_path: None,
        });
        let main = self.text("Extracting XML data...");
        let sub = self.text("Reading assets.xml...");
        self.show_progress(&main, &sub, 0);
        let result = self.run_steps(
            || run_legacy_split(&options),
            |stage, step| {
                let (main, sub) = match step.message.as_str() {
                    "Extracting..." => (
                        "Extracting XML data...",
                        stage.text("Reading assets.xml..."),
                    ),
                    "Merging..." => ("Merging templates and properties...", String::new()),
                    "Formatting..." => ("Formatting XML data...", String::new()),
                    file => ("Completing inheritances...", file.to_owned()),
                };
                let main = stage.text(main);
                stage.show_progress(&main, &sub, 100 * step.current / step.total.max(1));
            },
        );
        self.bar = None;
        result.map_err(|error| error.to_string())?;
        let done = folder.join(SPLIT_DONE);
        fs::write(&done, "done\r\n").map_err(|error| failed(&done, &error))
    }

    /// The standard data of the demand, Docklands and research editors
    /// (42964-42986).
    fn seed_temp(&mut self, home: &Path, settings: &Settings) {
        self.run(|_: mpsc::Sender<()>| seed_temp(home, settings), |_, ()| {});
    }

    /// The cache part of `_STARTUP` (42990-43023).
    fn create_cache(&mut self, home: &Path, settings: &Settings) -> Result<(), String> {
        self.wait_status("", "Cleaning up...", "", 0);
        crate::data::quick_files::clean_up(home);
        if let Some(res) = &self.resources.res_dir {
            copy_folder(&res.join("cache"), &home.join("Temp"));
        }
        let lists = AppPaths::new(home).editor_files_dir();
        complete_lists(&lists).map_err(|error| failed(&lists, &error))?;
        if let Some(shipped) = &self.resources.modtool_dir {
            crate::editors::editor_tools::forget_shipped_triggers(
                &shipped.join("EditorFiles"),
                &lists,
            );
        }
        self.wait_status("", "Creating cache...", "", 0);
        // The file asks for a new copy of the models of all mods (42997).
        let force_model_copy = fs::remove_file(home.join("models")).is_ok();
        let builder = CacheBuilder::new(self.cache_layout(home, settings))
            .language(settings.effective_game_language(home).as_str())
            .options(CacheOptions {
                force_model_copy,
                // A mod does not replace a file of the game.
                before_copy: Some(super::game_models::fetch),
            });
        self.run_cache_builder(&builder)
    }

    /// `CreateCache -c` (43036), unless nothing has changed.
    fn refresh_collection(&mut self, home: &Path, settings: &Settings) -> Result<(), String> {
        self.wait_status("", "Reading text objects...", "", 100);
        if collection_is_current(home) {
            return Ok(());
        }
        let builder =
            CacheBuilder::new(self.cache_layout(home, settings)).mode(CacheMode::CollectionOnly);
        self.run_cache_builder(&builder)
    }

    fn run_cache_builder(&mut self, builder: &CacheBuilder) -> Result<(), String> {
        self.run_steps(
            || {
                let build = builder.build().map_err(|error| error.to_string())?;
                build.write().map_err(|error| error.to_string())
            },
            |stage, step| {
                if step.message != "OK" {
                    let count = format!("{}/{}", step.current, step.total);
                    let percent = 100 * step.current / step.total.max(1);
                    stage.wait_status(&step.owner, &step.message, &count, percent);
                }
            },
        )
        .map(drop)
    }

    /// `res` and `bin\include_texts.txt` are only read: they stay in the
    /// shipped folder.
    fn cache_layout(&self, home: &Path, settings: &Settings) -> CacheLayout {
        let mut layout = CacheLayout::from_app_root(home);
        if let Some(res) = &self.resources.res_dir {
            layout.res_dir = res.clone();
        }
        if let Some(shipped) = &self.resources.modtool_dir {
            layout.include_texts_path = Some(shipped.join("bin").join("include_texts.txt"));
        }
        match settings.game_path.join("mods").is_dir() {
            true => layout.with_anno_dir(&settings.game_path),
            false => layout,
        }
    }

    /// Read what every editor needs (`CREATEDICTIONARIES` 44283).
    fn load_dictionaries(&mut self, home: &Path) -> Result<(), String> {
        self.wait_status("", "Getting ready...", "", 100);
        Resources::forget_texts();
        let collection = home.join("bin").join(crate::data::loader::COLLECTION_FILE);
        // The working copies in the home folder.
        let mut resources = self.resources.clone();
        resources.use_home(true, true);
        let lang = self.lang;
        self.run(
            |_: mpsc::Sender<()>| {
                std::thread::scope(|scope| {
                    scope.spawn(|| resources.load_texts(lang));
                    scope.spawn(|| resources.icon_library());
                    crate::data::loader::load_assets_file(&collection, &mut |_| {}).map(drop)
                })
            },
            |_, ()| {},
        )
        .map_err(|error| error.to_string())
    }
}

/// The saved place of the editor window, if it is still on a screen.
pub(crate) fn saved_origin(settings: &Settings) -> Option<(i32, i32)> {
    let (x, y) = (settings.window_x, settings.window_y);
    // A point in the title bar.
    let title = POINT {
        x: x.saturating_add(200),
        y: y.saturating_add(20),
    };
    let visible = || !unsafe { MonitorFromPoint(title, MONITOR_DEFAULTTONULL) }.is_null();
    (x != -1 && y != -1 && visible()).then_some((x, y))
}

// ---------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------

/// Written last by `MAKEASSETS`.
const SPLIT_DONE: &str = "_done";

/// What the lists were made of: the archives of the game and the mods in it,
/// each file with its size and time. Kept in `bin\\made-of.txt`.
struct Stamp {
    game: String,
    mods: String,
}

enum Changed {
    Nothing,
    Game,
    Mods,
}

impl Stamp {
    const FILE: &str = "made-of.txt";
    const MODS: &str = "[mods]";

    fn of(game: &Path) -> Self {
        let mut archives = String::new();
        let maindata = game.join("maindata");
        let mut names: Vec<_> = fs::read_dir(&maindata)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("rda"))
            })
            .collect();
        names.sort_by_key(fs::DirEntry::file_name);
        for entry in names {
            Self::line(&mut archives, &maindata, &entry.path());
        }
        let mut mods = String::new();
        Self::below(&mut mods, &game.join("mods"), &game.join("mods"));
        Self {
            game: archives,
            mods,
        }
    }

    fn line(text: &mut String, root: &Path, file: &Path) {
        let Ok(data) = fs::metadata(file) else { return };
        let time = data
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |time| time.as_secs());
        let name = file.strip_prefix(root).unwrap_or(file).display();
        text.push_str(&format!("{name}|{}|{time}\n", data.len()));
    }

    /// Every file of the mods, in the order of their names. The intro of the
    /// program itself comes and goes with a setting and is no change.
    fn below(text: &mut String, root: &Path, folder: &Path) {
        let mut all: Vec<_> = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        all.sort_by_key(fs::DirEntry::file_name);
        for entry in all {
            let path = entry.path();
            if folder == root
                && [
                    modtool_features::settings::INTRO_MOD_NAME,
                    modtool_features::settings::INTRO_DISABLED_MOD_NAME,
                    modtool_features::settings::INTRO_SWITCHED_OFF_MOD_NAME,
                ]
                .iter()
                .any(|name| entry.file_name().eq_ignore_ascii_case(name))
            {
                continue;
            }
            if path.is_dir() {
                Self::below(text, root, &path);
            } else {
                Self::line(text, root, &path);
            }
        }
    }

    fn changed_since(&self, home: &Path, assets: &Path) -> Changed {
        let kept = fs::read_to_string(home.join("bin").join(Self::FILE)).ok();
        let Some(kept) = kept else {
            // Lists of a program that kept no such note: the game is newer
            // when one of its archives is newer than what was read from it.
            let time = |path: &Path| fs::metadata(path).and_then(|data| data.modified()).ok();
            let read = time(assets);
            let newest = self
                .game
                .lines()
                .filter_map(|line| line.rsplit('|').next()?.parse::<u64>().ok())
                .max();
            let read = read
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|time| time.as_secs());
            return match (read, newest) {
                (Some(read), Some(newest)) if newest > read => Changed::Game,
                _ => Changed::Nothing,
            };
        };
        let (game, mods) = kept.split_once(Self::MODS).unwrap_or((kept.as_str(), ""));
        if game.trim() != self.game.trim() {
            Changed::Game
        } else if mods.trim() != self.mods.trim() {
            Changed::Mods
        } else {
            Changed::Nothing
        }
    }

    fn keep(&self, home: &Path) {
        let text = format!("{}{}\n{}", self.game, Self::MODS, self.mods);
        let _ = fs::write(home.join("bin").join(Self::FILE), text);
    }
}

/// `CACHEINTACT` (43323). The icon cache holds full paths, so it is also
/// useless after the program folder was moved.
fn cache_intact(home: &Path) -> bool {
    let cache = |name: &str| home.join(format!("Temp/{name}.cache"));
    let moved = || {
        modtool_core::autoit::read_text(cache("icons")).is_ok_and(|icons| {
            icons
                .lines()
                .filter_map(|line| line.split_once("->"))
                .find(|(_, file)| file.ends_with("\\noicon.png"))
                .is_some_and(|(_, file)| !Path::new(file).is_file())
        })
    };
    !first_run_due(home)
        && ["guids", "icons", "inputs", "regions", "outputs"]
            .iter()
            .all(|name| cache(name).is_file())
        && !moved()
}

/// Whether nothing in `_tAll` is newer than the collection made of it.
fn collection_is_current(home: &Path) -> bool {
    let time = |path: &Path| fs::metadata(path).and_then(|data| data.modified()).ok();
    let folder = home.join("EditorFiles").join("_tAll");
    let newest = fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.metadata().ok()?.modified().ok())
        .chain(time(&folder))
        .max()
        .unwrap_or(SystemTime::UNIX_EPOCH);
    time(&home.join("bin").join(crate::data::loader::COLLECTION_FILE))
        .is_some_and(|written| written >= newest)
}

/// Every part is only made when `Temp` does not have it.
fn seed_temp(home: &Path, settings: &Settings) {
    let paths = AppPaths::new(home);
    let (temp, sources) = (paths.temp_dir(), paths.editor_files_dir());
    // The original puts the pictures of the research mod one folder too high,
    // where no icon path points to.
    let pictures = paths.modgraphics_dir().join("data").join("modgraphics");
    let missing = |name: &str| {
        let folder = temp.join(name);
        (!folder.exists() && fs::create_dir_all(&folder).is_ok()).then_some(folder)
    };
    if let Some(population) = missing("Population") {
        copy_folder(&sources.join("Population"), &population);
    }
    if let Some(docklands) = missing("Docklands") {
        let config = DocklandsConfig::new(home)
            .with_source_dir(sources.join("TradeContractFeature"))
            .with_workspace_dir(&docklands)
            .with_editor_files_dir(&sources)
            .with_bonus_mod_docklands(settings.docklands_bonus)
            .with_game_language(settings.game_language.clone());
        let mut controller = DocklandsController::new(config);
        warn(controller.restore_docklands());
        warn(controller.restore_traders());
        warn(controller.restore_triggers());
        copy_folder(&docklands.join("data").join("modgraphics"), &pictures);
    }
    if let Some(research) = missing("Research") {
        let layout = ResearchLayout::new(home, &research).with_editor_files(&sources);
        warn(restore_research(&layout, settings.research_bonus, false));
        copy_folder(&research.join("data").join("modgraphics"), &pictures);
    }
}

/// `DirCopy(source, target, 1)`; a missing source is no error.
fn copy_folder(source: &Path, target: &Path) {
    if source.is_dir() {
        warn(copy_tree(source, target));
    }
}

fn delete_files(folder: &Path, extension: &str) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path: PathBuf = entry.path();
        if path
            .extension()
            .is_some_and(|kind| kind.eq_ignore_ascii_case(extension))
        {
            warn(fs::remove_file(&path));
        }
    }
}

fn create_dir(folder: &Path) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|error| failed(folder, &error))
}

fn failed(path: &Path, error: &std::io::Error) -> String {
    format!("{}: {error}", path.display())
}

/// A failure that does not stop the start.
fn warn<T, E: std::fmt::Display>(result: Result<T, E>) -> Option<T> {
    result.map_err(|error| eprintln!("warning: {error}")).ok()
}
