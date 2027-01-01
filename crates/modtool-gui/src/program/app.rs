//! The program: which editor is open, and changing from one to the next
//! (`_MAINLOOP` 43284, `LOADOBJECT` 72105, `RELOADAPP` 65744).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use modtool_features::object_files::names_starting_with;
use windows_sys::Win32::Foundation::HWND;

use crate::data::quick_files;
use crate::program::resources::Resources;
use crate::program::session::{
    StartupExitGuard, app_mode_for_editor, editor_for_app_mode, take_auto_install_models,
    take_editor_session,
};
use crate::ui::form::Lang;
use crate::ui::native::{message_box, wide};

/// Which editor window is active. The original destroys the current GUI and
/// creates the selected editor (`DELETEGUIS`, `CREATEFARMGUI`, ...), so the
/// native port runs one editor loop per selection and switches by dropping the
/// current form and starting the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorKind {
    #[default]
    Product,
    Farm,
    Factory,
    Item,
    Vehicle,
    Public,
    Docklands,
    Research,
    WorldMap,
}

/// Window title (`GUICreate("ModTool", ...)`, 57608).
pub const APP_TITLE: &str = "ModTool";

/// Default product GUID (cotton, `1010253`).
pub const DEFAULT_PRODUCT_GUID: &str = "1010253";

static PENDING_LOAD_GUID: Mutex<Option<String>> = Mutex::new(None);

/// Queue `guid` for the next editor created by [`run`] (cross-editor
/// `LOADOBJECT` handoff; paired with the current editor's `request_editor`).
pub fn request_load_guid(guid: &str) {
    let guid = guid.trim();
    if guid.is_empty() {
        return;
    }
    *PENDING_LOAD_GUID
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(guid.to_owned());
}

/// Take the queued cross-editor load GUID, if any.
pub fn take_pending_load_guid() -> Option<String> {
    PENDING_LOAD_GUID
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

/// Serialize tests that exercise the process-global pending GUID handoff.
#[cfg(test)]
pub(crate) fn lock_pending_load_guid_for_test() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Set by an editor whose F44 About dialog requested `RELOADAPP`
/// (65744–65749). [`run`] consumes it, aborts the current editor loop and
/// restarts the engine in-process (never via `Command`/`ShellExecute` on the
/// legacy executable).
static IN_PROCESS_RESTART_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Tests that look at the restart request take turns: there is only one.
#[cfg(test)]
pub(crate) fn lock_restart_for_test() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Request an in-process restart from [`run`] (the calling editor must quit).
pub(crate) fn request_in_process_restart() {
    IN_PROCESS_RESTART_REQUESTED.store(true, Ordering::SeqCst);
}

/// Consume the in-process restart request.
pub(crate) fn take_in_process_restart() -> bool {
    IN_PROCESS_RESTART_REQUESTED.swap(false, Ordering::SeqCst)
}

/// Template of `guid`: loaded catalog asset (effective template, else declared)
/// or `EditorFiles/_tAll/<guid> [*.xml]` root `<Template>` fallback.
pub(crate) fn template_for_guid(
    loaded: Option<&crate::data::loader::LoadedCatalog>,
    editor_files: Option<&Path>,
    guid: &str,
) -> Option<String> {
    let guid = guid.trim();
    if guid.is_empty() {
        return None;
    }
    if let Some(loaded) = loaded
        && let Some(asset) = loaded
            .catalog
            .assets
            .iter()
            .find(|asset| asset.guid == guid)
    {
        for candidate in [&asset.effective_template, &asset.template] {
            let template = candidate.trim();
            if !template.is_empty() {
                return Some(template.to_owned());
            }
        }
    }
    template_from_tall(editor_files, guid)
}

fn template_from_tall(editor_files: Option<&Path>, guid: &str) -> Option<String> {
    let dir = editor_files?.join("_tAll");
    let mut paths: Vec<PathBuf> = names_starting_with(&dir, &format!("{guid} ["))
        .into_iter()
        .filter(|name| name.ends_with(".xml"))
        .map(|name| dir.join(name))
        .collect();
    modtool_core::files::sort_paths_as_windows(&mut paths);
    for path in paths {
        let Ok(contents) = modtool_core::autoit::read_text(&path) else {
            continue;
        };
        if let Ok(document) = modtool_core::asset_xml::Document::parse(&contents)
            && let Some(root) = document.root_element()
            && let Some(template) = document
                .descendants_named(root, "Template")
                .find_map(|node| document.text_content(node))
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        {
            return Some(template);
        }
        for line in contents.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("<Template>") {
                let value = rest.split("</Template>").next().unwrap_or(rest).trim();
                if !value.is_empty() {
                    return Some(value.to_owned());
                }
            }
        }
    }
    None
}

/// `EDITORFROMTEMPLATE` (47306-47338): the editor whose `$__TEMPLATES_*` list
/// holds this template. Any other template opens nowhere, as in the original.
pub(crate) fn template_editor_kind(template: &str) -> Option<EditorKind> {
    const KINDS: [EditorKind; 6] = [
        EditorKind::Product,
        EditorKind::Farm,
        EditorKind::Factory,
        EditorKind::Item,
        EditorKind::Vehicle,
        EditorKind::Public,
    ];
    let editor = crate::windows::quickload::editor_of_template(template.trim())?;
    KINDS.get(editor as usize - 1).copied()
}

/// True when [`run`] should execute the startup orchestration before entering
/// the editor loop: normal interactive launches only; `--skip-startup`, the
/// evidence/test helpers and `--no-load` skip it.
pub(crate) fn startup_due(options: &LaunchOptions) -> bool {
    !options.skip_startup
        && !options.no_load
        && options.auto_close_ms.is_none()
        && !options.exit_after_bind
        && options.dump_report.is_none()
        && options.auto_save.is_none()
}

/// `$BTFINDER` (58597): open the loaded object in the user's text editor.
pub(crate) fn open_external_xml_editor(owner: HWND, resources: &Resources) -> Result<(), String> {
    let home = crate::program::paths::home(resources);
    let path = home.join("Temp/export/current/assets.xml");
    let editor = modtool_features::settings::Settings::load(&home)
        .map(|load| load.settings.editor.trim().to_owned())
        .ok()
        .filter(|editor| !editor.is_empty())
        .unwrap_or_else(|| "notepad.exe".to_owned());
    let operation = wide("open");
    let file = wide(&editor);
    let parameters = wide(&format!("\"{}\"", path.display()));
    let code = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            owner,
            operation.as_ptr(),
            file.as_ptr(),
            parameters.as_ptr(),
            std::ptr::null(),
            1, /* SW_SHOWNORMAL */
        )
    };
    if code as isize > 32 {
        Ok(())
    } else {
        Err(format!("Could not start {editor}"))
    }
}

/// Command-line options (`--assets`, `--guid`, `--lang`, ...).
#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    /// Editor selected on the command line (`--editor product|farm|factory`).
    pub editor: EditorKind,
    /// Open the editor of the last session instead of `editor`.
    pub last_editor: bool,
    pub assets: Option<PathBuf>,
    pub res: Option<PathBuf>,
    pub editor_files: Option<PathBuf>,
    pub texts: Option<PathBuf>,
    pub modtool_dir: Option<PathBuf>,
    pub lang: Lang,
    pub guid: Option<String>,
    pub manual_guid: bool,
    pub no_load: bool,
    pub x: Option<i32>,
    pub y: Option<i32>,
    /// Test/evidence helper: close the app after this many milliseconds.
    pub auto_close_ms: Option<u64>,
    /// Test/evidence helper: write a native-control inspection report here.
    pub dump_report: Option<PathBuf>,
    /// Test/evidence helper: exit as soon as the catalog has been bound.
    pub exit_after_bind: bool,
    /// Test/evidence helper: Save-As target that bypasses the native file
    /// dialog (the real Save-As dialog is used when this is not set).
    pub auto_save: Option<PathBuf>,
    /// Test/evidence helper: show the shared Extras window after binding.
    pub show_extras: bool,
    /// Test/evidence helper: select an Extras tab page after binding.
    pub extras_tab: Option<usize>,
    /// `--skip-startup`: skip the `_STARTUP` / `INILOAD` orchestration even on
    /// an interactive launch (evidence flags skip it automatically).
    pub skip_startup: bool,
    /// Internal: startup reported `welcome_due`; the first editor opens the
    /// `#welcome` help panel (`SHOWFIRSTRUN`, 54998–55007).
    pub welcome_help: bool,
    /// Creator name for registered new-asset GUID allocation (updated Anno
    /// Mod Loader GUID range registry, e.g. `Vadim` → `2000100000–2000100999`).
    /// `None` keeps the legacy ModTool 5.5 allocation base `1400000000`.
    pub creator: Option<String>,
    /// Anno 1800 GUID range registry markdown (`anno-mods/GuidRanges`
    /// `1800/guids.md`) used together with `--creator`.
    pub guid_registry: Option<PathBuf>,
}

/// Editor that opens when `closed` ends without choosing another one.
///
/// Docklands, Research and the world mapper never change `$APPMODE` (72244-72265,
/// 73773), so closing them brings back the editor they were opened from.
/// Closing a main editor ends the program.
fn editor_after_close(closed: EditorKind, main: Option<EditorKind>) -> Option<EditorKind> {
    match app_mode_for_editor(closed) {
        Some(_) => None,
        None => main,
    }
}

/// Run the native application. Returns once the user closes the window.
///
/// Selecting another editor in the sidebar (or F1/F2/F3) drops the current
/// form and starts the selected editor, mirroring the original's
/// `DELETEGUIS` + `CREATE*GUI` switch.
pub fn run(options: LaunchOptions) -> Result<(), String> {
    let mut options = options;
    if let Some(origin) = options.x.take().zip(options.y.take()) {
        crate::ui::native::set_editor_origin(origin);
    }
    let _ = take_editor_session();
    let _ = take_in_process_restart();
    let _ = take_auto_install_models();
    let _history = crate::windows::history::CloseOnExit;
    let _portraits = crate::editors::live_portrait::EndOnExit;
    let mut exit_guard: Option<StartupExitGuard> = None;
    let mut first_editor = true;
    let mut old_editor: OldEditor = None;
    let mut main_editor: Option<EditorKind> = None;
    'run: loop {
        let resources = Resources::discover(
            options.assets.as_deref(),
            options.res.as_deref(),
            options.editor_files.as_deref(),
            options.texts.as_deref(),
            options.modtool_dir.as_deref(),
        );
        let home = crate::program::paths::home(&resources);
        keep_warnings(&home);
        crate::program::game_files::start(&resources);
        let mut started = None;
        if startup_due(&options) {
            let keys = crate::program::startup::StartupKeys::pressed();
            started =
                match crate::program::startup::run_startup(&home, &resources, options.lang, keys) {
                    Ok(Some(started)) => Some(started),
                    Ok(None) => return Ok(()),
                    Err(error) => {
                        message_box(
                            std::ptr::null_mut(),
                            &format!("Startup failed: {error}"),
                            APP_TITLE,
                            0x30,
                        );
                        return Err(error);
                    }
                };
        } else if crate::program::paths::uses_home() {
            crate::program::paths::prepare_home(&home, &resources, |_| {})?;
            crate::ui::form::load_user_translations(&home);
        }
        if let Some(started) = &started {
            options.lang = started.settings.language;
            if std::mem::take(&mut options.last_editor) {
                options.editor = editor_for_app_mode(started.settings.app_mode);
            }
            if options.x.is_none() || options.y.is_none() {
                (options.x, options.y) =
                    crate::program::startup::saved_origin(&started.settings).unzip();
            }
            options.welcome_help |= first_editor && started.welcome;
            crate::windows::history::restore(&home);
            // Start-up wrote Temp/app_running (42987): every exit path below
            // must save the settings and remove it.
            exit_guard = Some(StartupExitGuard::new(
                home,
                resources.clone(),
                options.lang,
                options.editor,
            ));
        } else if !first_editor {
            // Restart without start-up (test launches): the language may have
            // changed.
            if let Ok(load) = modtool_features::settings::Settings::load(&home) {
                options.lang = load.settings.language;
            }
        }
        if crate::program::paths::uses_home() {
            crate::data::save_tools::start_session(&resources);
        }
        crate::program::loading_screen::show(
            options.editor,
            old_window(&old_editor),
            options.lang,
            &resources,
        );
        drop(old_editor.take());
        // Closes the title splash.
        drop(started);
        loop {
            if options.guid.is_some() && crate::program::paths::uses_home() {
                let home = Resources::discover(
                    options.assets.as_deref(),
                    options.res.as_deref(),
                    options.editor_files.as_deref(),
                    options.texts.as_deref(),
                    options.modtool_dir.as_deref(),
                );
                quick_files::clear(&quick_files::temp_folder(&home, None), Some(options.editor));
            }
            let mut editor_options = options.clone();
            editor_options.welcome_help = first_editor && options.welcome_help;
            first_editor = false;
            let kind = editor_options.editor;
            let (editor, next) = run_editor(editor_options)?;
            let session = take_editor_session();
            let window = session.map_or(0, |session| session.window);
            old_editor = Some((editor, window));
            if let Some(session) = session
                && let Some(guard) = exit_guard.as_mut()
            {
                guard.observe_session(session);
            }
            if app_mode_for_editor(kind).is_some() {
                main_editor = Some(kind);
            }
            if take_in_process_restart() {
                // `RELOADAPP` (65744): the start-up runs again and opens the
                // last main editor (`$APPMODE`).
                let _ = take_pending_load_guid();
                options.editor = main_editor.unwrap_or(options.editor);
                options.guid = None;
                options.welcome_help = false;
                if let Some(mut guard) = exit_guard.take() {
                    guard.restart = true;
                }
                crate::windows::history::close();
                // It is in the old language (52970).
                crate::windows::help::close();
                continue 'run;
            }
            let next = next.or_else(|| {
                let test_launch = options.exit_after_bind || options.auto_close_ms.is_some();
                (!test_launch)
                    .then(|| editor_after_close(options.editor, main_editor))
                    .flatten()
            });
            match next {
                Some(editor) => {
                    if let Some(guard) = exit_guard.as_mut() {
                        guard.set_editor(editor);
                    }
                    options.editor = editor;
                    options.guid = take_pending_load_guid();
                    crate::program::loading_screen::show(
                        editor,
                        old_window(&old_editor),
                        options.lang,
                        &resources,
                    );
                    drop(old_editor.take());
                }
                None => {
                    let _ = take_pending_load_guid();
                    return Ok(());
                }
            }
        }
    }
}

/// An editor that was left, with its window: it stays on the screen until the
/// loading window covers it.
type OldEditor = Option<(Box<dyn std::any::Any>, isize)>;

fn old_window(editor: &OldEditor) -> HWND {
    editor.as_ref().map_or(0, |(_, window)| *window) as HWND
}

type Left = (Box<dyn std::any::Any>, Option<EditorKind>);

/// Opens an editor; returns it with the next one when it is left.
fn run_editor(options: LaunchOptions) -> Result<Left, String> {
    fn run<E: 'static>(mut editor: E, run_loop: fn(&mut E) -> Option<EditorKind>) -> Left {
        let next = run_loop(&mut editor);
        (Box::new(editor), next)
    }
    use crate::editors::building::BuildingApp;
    use crate::editors::product::ProductApp;
    let kind = options.editor;
    use EditorKind::{Factory, Farm, Item, Product, Public, Vehicle};
    let appmode = match kind {
        Product => Some(crate::editors::mouse::PRODUCT),
        Farm => Some(crate::editors::mouse::FARM),
        Factory => Some(crate::editors::mouse::FACTORY),
        Item => Some(crate::editors::mouse::ITEM),
        Vehicle => Some(crate::editors::mouse::VEHICLE),
        Public => Some(crate::editors::mouse::PUBLIC),
        _ => None,
    };
    if let Some(appmode) = appmode {
        crate::windows::quickload::set_appmode(appmode);
    }
    match kind {
        Farm | Factory | Vehicle | Public => crate::windows::model_viewer::set_visible(true),
        Product | Item => crate::windows::model_viewer::set_visible(false),
        _ => {}
    }
    Ok(match kind {
        EditorKind::Product => run(ProductApp::new(options)?, ProductApp::run_loop),
        EditorKind::Farm | EditorKind::Factory => {
            let kind = match kind {
                EditorKind::Farm => crate::editors::building::BuildingKind::Farm,
                _ => crate::editors::building::BuildingKind::Factory,
            };
            run(BuildingApp::new(options, kind)?, BuildingApp::run_loop)
        }
        EditorKind::Item => {
            use crate::editors::item::ItemApp as Editor;
            run(Editor::new(options)?, Editor::run_loop)
        }
        EditorKind::Vehicle => {
            use crate::editors::vehicle::VehicleApp as Editor;
            run(Editor::new(options)?, Editor::run_loop)
        }
        EditorKind::Public => {
            use crate::editors::public::PublicApp as Editor;
            run(Editor::new(options)?, Editor::run_loop)
        }
        EditorKind::Docklands => {
            use crate::editors::docklands_app::DocklandsApp as Editor;
            run(Editor::new(options)?, Editor::run_loop)
        }
        EditorKind::Research => {
            use crate::editors::research_app::ResearchApp as Editor;
            run(Editor::new(options)?, Editor::run_loop)
        }
        EditorKind::WorldMap => {
            use crate::editors::worldmap_app::WorldMapApp as Editor;
            run(Editor::new(options)?, Editor::run_loop)
        }
    })
}

/// Started without a console, the warnings of the program would be lost:
/// they go to `warnings.log` of the home folder, new at every start.
fn keep_warnings(home: &std::path::Path) {
    use std::os::windows::io::IntoRawHandle;
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, SetStdHandle};
    let current = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
    if !current.is_null() && current != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
        return;
    }
    let log = home.join("warnings.log");
    if let Ok(file) = std::fs::File::create(&log) {
        // The handle stays open until the program ends.
        unsafe { SetStdHandle(STD_ERROR_HANDLE, file.into_raw_handle().cast()) };
        // Without a console nobody would see why the program ended.
        crate::program::crash::tell_of_a_crash(log);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::session::welcome_anchor_if_due_at;

    #[test]
    fn templates_open_their_editor() {
        assert_eq!(template_editor_kind("Product"), Some(EditorKind::Product));
        for template in [
            "FarmBuilding",
            "farmbuilding_arctic",
            "FreeAreaBuilding",
            "FarmBuilding_Electrifiable",
        ] {
            assert_eq!(
                template_editor_kind(template),
                Some(EditorKind::Farm),
                "{template}"
            );
        }
        for template in [
            "FactoryBuilding7",
            "SlotFactoryBuilding7",
            "PostBoxBuildingWithDepot",
        ] {
            assert_eq!(
                template_editor_kind(template),
                Some(EditorKind::Factory),
                "{template}"
            );
        }
        for template in [
            "GuildhouseItem",
            "HarborOfficeItem",
            "CultureItem",
            "ShipSpecialist",
            "TownhallItem",
            "ItemSpecialAction",
            "CultureBuff",
        ] {
            assert_eq!(
                template_editor_kind(template),
                Some(EditorKind::Item),
                "{template}"
            );
        }
        for template in [
            "TradeShip",
            "AirShip",
            "WarShip",
            "TradeShipPermit",
            "DivingBellShip",
        ] {
            assert_eq!(
                template_editor_kind(template),
                Some(EditorKind::Vehicle),
                "{template}"
            );
        }
        for template in [
            "Guildhouse",
            "Warehouse",
            "PowerplantBuilding",
            "PublicServiceBuilding",
            "CityInstitutionBuilding",
            "HarborDepot",
            "Shipyard",
            "Heater_Arctic",
            "Market",
            "DocklandMain",
            "CultureBuildingColony",
        ] {
            assert_eq!(
                template_editor_kind(template),
                Some(EditorKind::Public),
                "{template}"
            );
        }
        assert_eq!(template_editor_kind("Text"), None);
        assert_eq!(template_editor_kind("UnknownBuilding"), None);
        assert_eq!(
            template_editor_kind("HeavyFactoryBuilding"),
            Some(EditorKind::Factory)
        );
        assert_eq!(
            template_editor_kind("HeavyFreeAreaBuilding"),
            Some(EditorKind::Farm)
        );
        assert_eq!(template_editor_kind("ProductList"), None);
        assert_eq!(template_editor_kind(""), None);
    }

    #[test]
    fn startup_due_skips_evidence_and_skip_startup_launches() {
        let base = LaunchOptions::default();
        assert!(startup_due(&base));
        let mut options = base.clone();
        options.skip_startup = true;
        assert!(!startup_due(&options));
        let mut options = base.clone();
        options.auto_close_ms = Some(1);
        assert!(!startup_due(&options));
        let mut options = base.clone();
        options.exit_after_bind = true;
        assert!(!startup_due(&options));
        let mut options = base.clone();
        options.dump_report = Some(PathBuf::from("report.txt"));
        assert!(!startup_due(&options));
        let mut options = base.clone();
        options.auto_save = Some(PathBuf::from("out.xml"));
        assert!(!startup_due(&options));
        let mut options = base;
        options.no_load = true;
        assert!(!startup_due(&options));

        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(
            welcome_anchor_if_due_at(dir.path(), Lang::English).as_deref(),
            Some("#welcome")
        );
        assert!(dir.path().join("no_welcome").is_file());
        assert_eq!(welcome_anchor_if_due_at(dir.path(), Lang::English), None);
    }

    #[test]
    fn closing_a_side_window_returns_to_the_main_editor() {
        for side in [
            EditorKind::Docklands,
            EditorKind::Research,
            EditorKind::WorldMap,
        ] {
            assert_eq!(
                editor_after_close(side, Some(EditorKind::Farm)),
                Some(EditorKind::Farm)
            );
            assert_eq!(editor_after_close(side, None), None);
        }
        assert_eq!(
            editor_after_close(EditorKind::Farm, Some(EditorKind::Farm)),
            None
        );
    }

    #[test]
    fn template_from_tall_takes_first_file_in_windows_order() {
        let dir = tempfile::tempdir().expect("tempdir");
        let all = dir.path().join("_tAll");
        std::fs::create_dir_all(&all).expect("_tAll");
        std::fs::write(
            all.join("100 [a].xml"),
            "<Asset><Template>A</Template></Asset>",
        )
        .expect("write");
        std::fs::write(
            all.join("100 [_u].xml"),
            "<Asset><Template>U</Template></Asset>",
        )
        .expect("write");
        assert_eq!(
            template_from_tall(Some(dir.path()), "100").as_deref(),
            Some("A")
        );
    }
}
