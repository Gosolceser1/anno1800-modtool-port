//! The program: which editor is open, and changing from one to the next
//! (`_MAINLOOP` 43284, `LOADOBJECT` 72105, `RELOADAPP` 65744).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::HWND;

use crate::form::Lang;
use crate::native::{message_box, wide};
use crate::quick_files::{clear_quick_kind, quick_kind_for_editor};
use crate::resources::Resources;
use crate::session::{
    StartupExitGuard, app_mode_for_editor, editor_for_app_mode, take_auto_install_models,
    take_editor_session,
};
// The ship editor still looks for these here.
pub(crate) use crate::guid_allocator::guid_allocator_from_options;
pub(crate) use crate::mod_export::{
    apply_create_mod_install_defaults, apply_export_modtool_block, attach_export_model,
    base_modtool_data, create_mod_export_status, ensure_export_resources, export_app_root,
    export_layout, model_path_for_guid, modtool_author,
};
pub(crate) use crate::object_picks::{
    PickerSeam, parse_import_guid, pick_import_object_seam, pick_model, pick_quick,
};
pub(crate) use crate::quick_files::{load_startup_quick, quick_workspace, save_form_quick_compat};
pub(crate) use crate::session::remember_editor_session;
pub(crate) use crate::trigger_panel::{
    apply_trigger_target_pick, pick_trigger_target, trigger_target_kind_for_var,
    trigger_target_var_names,
};
pub(crate) use crate::value_prompt::{Prompt, build_prompt};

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

/// Request an in-process restart from [`run`] (the calling editor must quit).
pub(crate) fn request_in_process_restart() {
    IN_PROCESS_RESTART_REQUESTED.store(true, Ordering::SeqCst);
}

/// Consume the in-process restart request.
pub(crate) fn take_in_process_restart() -> bool {
    IN_PROCESS_RESTART_REQUESTED.swap(false, Ordering::SeqCst)
}

/// Apply an F44 [`crate::settings_ui::AboutOutcome`]: when maintenance
/// requested `RELOADAPP`, run the backend `take_restart_request` (INISAVE +
/// remove `Temp/app_running`, `prepare_restart`) and arm the in-process
/// restart; returns `true` when the caller editor must quit and let [`run`]
/// rebuild it. Errors are reported through `notice` and leave the flag clear.
pub(crate) fn apply_about_outcome(
    resources: &Resources,
    outcome: &crate::settings_ui::AboutOutcome,
    mut notice: impl FnMut(&str),
) -> bool {
    crate::save_tools::refresh_base_guid(resources);
    if !outcome.restart_requested {
        return false;
    }
    let app_dir = crate::settings_ui::settings_app_root(resources);
    match crate::settings_ui::take_restart_request(outcome, &app_dir) {
        Ok(Some(_restart)) => {
            request_in_process_restart();
            true
        }
        Ok(None) => false,
        Err(error) => {
            notice(&format!(
                "Could not prepare the in-process restart; continue without restarting: {error}"
            ));
            false
        }
    }
}

/// Template of `guid`: loaded catalog asset (effective template, else declared)
/// or `EditorFiles/_tAll/<guid> [*.xml]` root `<Template>` fallback.
pub(crate) fn template_for_guid(
    loaded: Option<&crate::loader::LoadedCatalog>,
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
    let entries = fs::read_dir(&dir).ok()?;
    let prefix = format!("{guid} [");
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&prefix) && name.ends_with(".xml"))
        })
        .collect();
    paths.sort();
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
    let template = template.trim();
    crate::quickload::EDITOR_TEMPLATES
        .iter()
        .position(|list| {
            list.iter()
                .any(|entry| entry.eq_ignore_ascii_case(template))
        })
        .map(|index| KINDS[index])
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
    let home = crate::paths::home(resources);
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
        crate::native::set_editor_origin(origin);
    }
    let _ = take_editor_session();
    let _ = take_in_process_restart();
    let _ = take_auto_install_models();
    let _history = crate::history_side::CloseOnExit;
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
        let home = crate::paths::home(&resources);
        let mut started = None;
        if startup_due(&options) {
            let keys = crate::startup::StartupKeys::pressed();
            started = match crate::startup::run_startup(&home, &resources, options.lang, keys) {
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
        } else if crate::paths::uses_home() {
            crate::paths::prepare_home(&home, &resources, |_| {})?;
            crate::form::load_user_translations(&home);
        }
        if let Some(started) = &started {
            options.lang = started.settings.language;
            if std::mem::take(&mut options.last_editor) {
                options.editor = editor_for_app_mode(started.settings.app_mode);
            }
            if options.x.is_none() || options.y.is_none() {
                (options.x, options.y) = crate::startup::saved_origin(&started.settings).unzip();
            }
            options.welcome_help |= first_editor && started.welcome;
            crate::history_side::restore(&home);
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
        if crate::paths::uses_home() {
            crate::save_tools::start_session(&resources);
        }
        crate::loading_screen::show(
            options.editor,
            old_window(&old_editor),
            options.lang,
            &resources,
        );
        drop(old_editor.take());
        // Closes the title splash.
        drop(started);
        loop {
            if options.guid.is_some()
                && crate::paths::uses_home()
                && let Some(kind) = quick_kind_for_editor(options.editor)
            {
                let home = Resources::discover(
                    options.assets.as_deref(),
                    options.res.as_deref(),
                    options.editor_files.as_deref(),
                    options.texts.as_deref(),
                    options.modtool_dir.as_deref(),
                );
                let _ = clear_quick_kind(&quick_workspace(&home, None), kind);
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
                crate::history_side::close();
                // It is in the old language (52970).
                crate::help::close();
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
                    crate::loading_screen::show(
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
    use crate::building::BuildingApp;
    use crate::product::ProductApp;
    let kind = options.editor;
    use EditorKind::{Factory, Farm, Item, Product, Public, Vehicle};
    match kind {
        Farm | Factory | Vehicle | Public => crate::model_viewer::set_visible(true),
        Product | Item => crate::model_viewer::set_visible(false),
        _ => {}
    }
    Ok(match kind {
        EditorKind::Product => run(ProductApp::new(options)?, ProductApp::run_loop),
        EditorKind::Farm | EditorKind::Factory => {
            let kind = match kind {
                EditorKind::Farm => crate::building::BuildingKind::Farm,
                _ => crate::building::BuildingKind::Factory,
            };
            run(BuildingApp::new(options, kind)?, BuildingApp::run_loop)
        }
        EditorKind::Item => {
            use crate::item::ItemApp as Editor;
            run(Editor::new(options)?, Editor::run_loop)
        }
        EditorKind::Vehicle => {
            use crate::vehicle_app::VehicleApp as Editor;
            run(Editor::new(options)?, Editor::run_loop)
        }
        EditorKind::Public => {
            use crate::public::PublicApp as Editor;
            run(Editor::new(options)?, Editor::run_loop)
        }
        EditorKind::Docklands => {
            use crate::docklands_app::DocklandsApp as Editor;
            run(Editor::new(options)?, Editor::run_loop)
        }
        EditorKind::Research => {
            use crate::research_app::ResearchApp as Editor;
            run(Editor::new(options)?, Editor::run_loop)
        }
        EditorKind::WorldMap => {
            use crate::worldmap_app::WorldMapApp as Editor;
            run(Editor::new(options)?, Editor::run_loop)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::welcome_anchor_if_due_at;

    #[test]
    fn template_editor_kind_and_import_text_parsing_follow_source_mapping() {
        assert_eq!(template_editor_kind("Product"), Some(EditorKind::Product));
        for template in ["FarmBuilding", "farmbuilding_arctic", "FreeAreaBuilding"] {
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
        assert_eq!(
            parse_import_guid("Cotton->1010253").as_deref(),
            Some("1010253")
        );
        assert_eq!(parse_import_guid("1010253").as_deref(), Some("1010253"));
        assert_eq!(
            parse_import_guid("A->B;1010253").as_deref(),
            Some("1010253")
        );
        assert_eq!(parse_import_guid("   "), None);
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
    fn apply_about_outcome_arms_in_process_restart_and_prepares_restart_plan() {
        use modtool_features::settings::{Settings, mark_app_running};
        let dir = tempfile::tempdir().expect("tempdir");
        let workspace = dir.path().join("ws");
        let mut resources = Resources::default();
        resources.workspace_root = Some(workspace);
        let app_dir = crate::settings_ui::settings_app_root(&resources);
        fs::create_dir_all(app_dir.join("Temp")).expect("temp dir");
        mark_app_running(&app_dir).expect("mark running");
        assert!(app_dir.join("Temp/app_running").is_file());
        let outcome = crate::settings_ui::AboutOutcome {
            settings: Settings::default(),
            close_reason: crate::settings_ui::AboutClose::Restart,
            requests: Vec::new(),
            handled_requests: Vec::new(),
            notices: Vec::new(),
            maintenance: None,
            underscore: None,
            released_guids: None,
            restart_requested: true,
            saved: None,
        };
        let _ = take_in_process_restart();
        let mut notices: Vec<String> = Vec::new();
        assert!(apply_about_outcome(&resources, &outcome, |notice| {
            notices.push(notice.to_owned());
        }));
        assert!(notices.is_empty(), "{notices:?}");
        assert!(take_in_process_restart(), "run() is asked to restart");
        assert!(!take_in_process_restart(), "flag is consumed once");
        assert!(!app_dir.join("Temp/app_running").exists());
        assert!(app_dir.join("AssetEditor.ini").is_file());
    }
}
