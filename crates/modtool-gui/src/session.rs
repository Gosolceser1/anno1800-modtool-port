//! Settings and marker files of one program run: the first-run help, and
//! `EXITAPP` (61313) with `INISAVE` (55055) at the end.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use windows_sys::Win32::Foundation::HWND;

use modtool_features::settings::{self, AppMode, ExitPlan, Settings};

use crate::app::EditorKind;
use crate::form::{Lang, translate};
use crate::mod_export::is_shipped_app_dir;
use crate::native::pump_messages;
use crate::resources::Resources;

/// `SHOWFIRSTRUN` (54998–55007 / 43059–43064): when `no_welcome` is missing or
/// stale, `settings_ui::welcome_if_due` writes the marker and returns the
/// `#welcome` help target.
pub(crate) fn welcome_anchor_if_due_at(app_dir: &Path, lang: Lang) -> Option<String> {
    match crate::settings_ui::welcome_if_due(app_dir, lang) {
        Ok(Some(outcome)) => outcome
            .target
            .fragment()
            .or_else(|| Some("#welcome".to_owned())),
        Ok(None) => None,
        Err(error) => {
            eprintln!("warning: welcome marker failed: {error}");
            None
        }
    }
}

pub(crate) fn welcome_anchor_if_due(resources: &Resources, lang: Lang) -> Option<String> {
    welcome_anchor_if_due_at(&crate::settings_ui::settings_app_root(resources), lang)
}

/// Map a main editor to its persisted `appmode` (`INISAVE` 55061). The
/// Docklands/Research/WorldMap editors have no legacy `$APPMODE_*` value and
/// keep the loaded value.
pub(crate) fn app_mode_for_editor(kind: EditorKind) -> Option<AppMode> {
    match kind {
        EditorKind::Product => Some(AppMode::Product),
        EditorKind::Farm => Some(AppMode::Farm),
        EditorKind::Factory => Some(AppMode::Factory),
        EditorKind::Item => Some(AppMode::Item),
        EditorKind::Vehicle => Some(AppMode::Vehicle),
        EditorKind::Public => Some(AppMode::Public),
        EditorKind::Docklands | EditorKind::Research | EditorKind::WorldMap => None,
    }
}

/// The editor to open for the saved `appmode` (`_MAINLOOP` 43284).
pub(crate) fn editor_for_app_mode(mode: AppMode) -> EditorKind {
    [
        EditorKind::Farm,
        EditorKind::Factory,
        EditorKind::Item,
        EditorKind::Vehicle,
        EditorKind::Public,
    ]
    .into_iter()
    .find(|&editor| app_mode_for_editor(editor) == Some(mode))
    .unwrap_or(EditorKind::Product)
}

/// `EXITAPP` (61313–61323) session close for launches where
/// `startup::run_startup` ran: reload `AssetEditor.ini`, persist the session
/// values (`lang_gui` from the active UI language, `lang` when the UI language
/// changed, `appmode` from the active editor, and the live window origin
/// tracked like `WM_MOVE` 66033–66040), then call `prepare_exit` (INISAVE
/// 55055–55107 + `Temp/app_running` deletion 61318).
///
/// The 924-byte observed exit snapshot (`AssetEditor.ini-final`) differs from
/// the 923-byte startup shape in `lang_gui=0`/`lang=english`/`appmode=6`/
/// `screenX=2633`/`screenY=73`/`autoinstallmodels=1`; this helper propagates
/// the first five from the live session, while `autoinstallmodels` and
/// `last_*` stay whatever the loaded INI / export flow saved (CREATEMOD's
/// model checkbox and per-editor last-GUID tracking are not wired into these
/// exports). Paths inside the shipped `ModTool_5.5/` tree are refused.
pub(crate) fn finish_startup_session(
    app_dir: &Path,
    resources: &Resources,
    lang: Lang,
    editor: EditorKind,
    (window_x, window_y): (i32, i32),
) -> Result<ExitPlan, String> {
    if is_shipped_app_dir(app_dir, resources) {
        return Err(format!(
            "refusing to write exit configuration into the read-only shipped ModTool tree: {}",
            app_dir.display()
        ));
    }
    let load = Settings::load(app_dir).map_err(|error| {
        format!(
            "cannot load AssetEditor.ini from {}: {error}",
            app_dir.display()
        )
    })?;
    let mut settings = load.settings;
    if let Some(value) = take_auto_install_models() {
        settings.auto_install_models = value;
    }
    let language = lang;
    let language_changed = settings.language != language;
    settings.language = language;
    if language_changed {
        // GUISWITCHLANG (52947–52948) switches both UI and game language.
        settings.game_language =
            modtool_features::translation::GameLanguage::from_language(language);
    }
    if let Some(mode) = app_mode_for_editor(editor) {
        settings.app_mode = mode;
    }
    settings.window_x = window_x;
    settings.window_y = window_y;
    settings::prepare_exit(&mut settings, app_dir).map_err(|error| {
        // Even when INISAVE fails, never leave the crash marker behind.
        let _ = settings::clear_app_running(app_dir);
        format!("exit cleanup failed for {}: {error}", app_dir.display())
    })
}

/// Last F14 `$G_AUTOINSTALLMODELS` committed by Save (`CreateModResult`),
/// persisted into the exit INI by [`finish_startup_session`].
pub(crate) static AUTO_INSTALL_MODELS_STATE: Mutex<Option<bool>> = Mutex::new(None);

/// Record the F14 dialog's committed `auto_install_models` checkbox.
pub(crate) fn remember_auto_install_models(value: bool) {
    if let Ok(mut guard) = AUTO_INSTALL_MODELS_STATE.lock() {
        *guard = Some(value);
    }
}

pub(crate) fn take_auto_install_models() -> Option<bool> {
    AUTO_INSTALL_MODELS_STATE
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SessionObservation {
    pub(crate) window: isize,
    lang: Lang,
}

pub(crate) static SESSION_OBSERVATION: Mutex<Option<SessionObservation>> = Mutex::new(None);

/// The window and language of an editor that is closing.
pub(crate) fn remember_editor_session(window: HWND, lang: Lang) {
    if let Ok(mut guard) = SESSION_OBSERVATION.lock() {
        *guard = Some(SessionObservation {
            window: window as isize,
            lang,
        });
    }
}

pub(crate) fn take_editor_session() -> Option<SessionObservation> {
    SESSION_OBSERVATION
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
}

/// RAII guard for launches where `startup::run_startup` ran: on every exit
/// path from [`run`] (normal close, editor switch error, `?` failure) it saves
/// the exit INI and removes `Temp/app_running` via [`finish_startup_session`].
pub(crate) struct StartupExitGuard {
    app_dir: PathBuf,
    resources: Resources,
    lang: Lang,
    editor: EditorKind,
    /// `RELOADAPP` (65744) starts again without writing the caches.
    pub(crate) restart: bool,
    armed: bool,
}

impl StartupExitGuard {
    pub(crate) fn new(
        app_dir: PathBuf,
        resources: Resources,
        lang: Lang,
        editor: EditorKind,
    ) -> Self {
        Self {
            app_dir,
            resources,
            lang,
            editor,
            restart: false,
            armed: true,
        }
    }

    pub(crate) fn observe_session(&mut self, session: SessionObservation) {
        self.lang = session.lang;
    }

    pub(crate) fn set_editor(&mut self, editor: EditorKind) {
        self.editor = editor;
    }

    /// `CACHEFILES` (61324), called by `EXITAPP` after the editor is gone.
    fn write_caches(&self) {
        let options = crate::infomsg_ui::InfoMsgOptions {
            text: translate(self.lang, "Writing cache..."),
            color: crate::infomsg_ui::COL_BLUE,
            forget: true,
            ..Default::default()
        };
        let _message = crate::infomsg_ui::show_info_msg(&options, &self.resources);
        let _ = pump_messages(0);
        crate::history_side::store(&self.app_dir);
        crate::startup::write_exit_caches(&self.app_dir);
    }
}

impl Drop for StartupExitGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        self.armed = false;
        match finish_startup_session(
            &self.app_dir,
            &self.resources,
            self.lang,
            self.editor,
            crate::native::editor_origin(),
        ) {
            Ok(plan) if plan.write_caches && !self.restart => self.write_caches(),
            Ok(_) => {}
            Err(error) => eprintln!("warning: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finish_startup_session_saves_exit_ini_clears_marker_and_refuses_shipped_tree() {
        use modtool_features::settings::{AppMode, Settings, clear_app_running, mark_app_running};
        use modtool_features::translation::Language;

        let dir = tempfile::tempdir().expect("tempdir");
        let app = dir.path().join("app");
        let mut startup = Settings {
            language: Language::German,
            game_language: Language::German.game_language(),
            app_mode: AppMode::Product,
            window_x: 2587,
            window_y: 27,
            auto_install_models: true,
            ..Settings::default()
        };
        startup.save(&app).expect("save startup ini");
        mark_app_running(&app).expect("mark running");
        assert!(app.join("Temp/app_running").is_file());

        let resources = Resources::default();
        let plan = finish_startup_session(
            &app,
            &resources,
            Lang::English,
            EditorKind::Public,
            (2633, 73),
        )
        .expect("finish startup session");
        assert!(plan.running_marker_removed);
        assert!(!app.join("Temp/app_running").exists());
        assert!(!clear_app_running(&app).expect("second clear is a no-op"));
        let load = Settings::load(&app).expect("load exit ini");
        assert_eq!(load.settings.language, Language::English);
        assert_eq!(load.settings.game_language.as_str(), "english");
        assert_eq!(load.settings.app_mode, AppMode::Public);
        assert_eq!((load.settings.window_x, load.settings.window_y), (2633, 73));
        assert!(load.settings.auto_install_models);
        let text = fs::read_to_string(app.join("AssetEditor.ini")).expect("read exit ini");
        for line in [
            "lang_gui=0",
            "lang=english",
            "appmode=6",
            "screenX=2633",
            "screenY=73",
            "autoinstallmodels=1",
        ] {
            assert!(
                text.contains(&format!("{line}\r\n")),
                "missing {line}: {text}"
            );
        }

        // The RAII guard performs the same cleanup on drop (including error and
        // normal returns in `run`). Without a UI language change the separately
        // configured game language is preserved.
        let mut configured = load.settings.clone();
        configured.language = Language::German;
        configured.game_language =
            modtool_features::translation::GameLanguage::new("french").expect("game language");
        configured.app_mode = AppMode::Product;
        configured.save(&app).expect("save second startup ini");
        mark_app_running(&app).expect("mark running again");
        {
            let _guard = StartupExitGuard::new(
                app.clone(),
                Resources::default(),
                Lang::German,
                EditorKind::Item,
            );
        }
        assert!(!app.join("Temp/app_running").exists());
        let load = Settings::load(&app).expect("load guard exit ini");
        assert_eq!(load.settings.app_mode, AppMode::Item);
        assert_eq!(load.settings.language, Language::German);
        assert_eq!(load.settings.game_language.as_str(), "french");

        // Any path inside the read-only shipped ModTool_5.5/ tree is refused
        // and the marker is not touched.
        let workspace = dir.path().join("workspace");
        let shipped_app = workspace.join("ModTool_5.5").join("ModTool");
        fs::create_dir_all(shipped_app.join("Temp")).expect("create shipped-like dir");
        fs::write(shipped_app.join("Temp/app_running"), b"marker").expect("write marker");
        fs::write(shipped_app.join("AssetEditor.ini"), b"lang_gui=1\r\n").expect("write ini");
        let mut shipped_resources = Resources::default();
        shipped_resources.workspace_root = Some(workspace.clone());
        let error = finish_startup_session(
            &shipped_app,
            &shipped_resources,
            Lang::English,
            EditorKind::Public,
            (1, 2),
        )
        .expect_err("shipped tree refused");
        assert!(error.contains("read-only shipped ModTool tree"), "{error}");
        assert_eq!(
            fs::read(shipped_app.join("AssetEditor.ini")).expect("ini untouched"),
            b"lang_gui=1\r\n"
        );
        assert!(shipped_app.join("Temp/app_running").is_file());
        assert_eq!(app_mode_for_editor(EditorKind::Farm), Some(AppMode::Farm));
        assert_eq!(
            app_mode_for_editor(EditorKind::Factory),
            Some(AppMode::Factory)
        );
        assert_eq!(
            app_mode_for_editor(EditorKind::Vehicle),
            Some(AppMode::Vehicle)
        );
        assert_eq!(app_mode_for_editor(EditorKind::Docklands), None);
    }
}
