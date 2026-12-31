//! The configuration (`CREATEABOUTGUI` 65472).

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

use modtool_features::settings::{
    APP_VERSION, AboutToggle, GUID_RELEASED_SUFFIX, Settings, WEBSITE_URL,
    execute_release_unused_guids, execute_underscore_mods, prepare_restart, set_intro,
};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{CBN_SELCHANGE, GetWindowRect};

use crate::program::resources::Resources;
use crate::ui::form::{COL_BACKCOLOR, COL_GREEN, COL_RED, ControlSpec, Lang, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{NativeForm, UiEvent};
use crate::ui::tool_dialog::{EN_CHANGE, ToolDialog, create_form_with, run};

const FORM: &str = "F44";
const USER: &str = "$IUSER";
const BASE_GUID: &str = "$BTNEWBASEGUID";
const CLOSE: &str = "$BTSETTINGSCLOSE";
const EDITOR: &str = "$LBEDITOR";
const TOGGLES: [(&str, AboutToggle); 8] = [
    ("$CHANDLEMAINFACTORY", AboutToggle::AutoHandleMainFactory),
    ("$CINSTALLINTRO", AboutToggle::InstallIntro),
    ("$CMODTOOLFIRST", AboutToggle::ModToolFirst),
    ("$CBACKUPMODS", AboutToggle::BackupMods),
    ("$CAUTOINSTALL", AboutToggle::AutoInstall),
    ("$CMANUALGUID", AboutToggle::ManualGuid),
    ("$CAUTOINSTALLMODELS", AboutToggle::AutoInstallModels),
    ("$CUSE_F_KEYS", AboutToggle::UseFKeys),
];

/// Show the configuration and save it. `true` when the editor has to close
/// because the program starts again (`RELOADAPP` 65744).
pub(crate) fn configure(parent: HWND, lang: Lang, resources: &Resources) -> bool {
    match About::open(parent, lang, resources) {
        Ok(about) => run(about, parent, resources).finish(parent),
        Err(error) => {
            Messages::new(resources, lang, false).error(parent, &error);
            false
        }
    }
}

/// Which files `$BTPURGECACHE`, `$BTPURGECACHE2` and `$BTREEXTRACT` delete.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cleanup {
    Cache,
    CacheAndModels,
    GameData,
}

struct About<'a> {
    form: NativeForm,
    resources: &'a Resources,
    lang: Lang,
    settings: Settings,
    messages: Messages,
    restart: bool,
}

/// What the table of the form cannot know.
fn controls(editor: &str) -> Option<&'static [ControlSpec]> {
    let mut controls = crate::tables::form(FORM)?.controls.to_vec();
    let editor: &'static str = Box::leak(editor.to_owned().into_boxed_str());
    for control in &mut controls {
        match control.instance {
            // The height of a combo box includes its list.
            "F44-I0013" => control.rect.h = 24 + 18 * 8,
            "F44-I0029" => {
                control.var = EDITOR;
                (control.text_en, control.text_de) = (editor, editor);
                (control.tooltip_en, control.tooltip_de) = (editor, editor);
            }
            "F44-I0042" => (control.text_en, control.text_de) = (APP_VERSION, APP_VERSION),
            _ => {}
        }
    }
    Some(Box::leak(controls.into_boxed_slice()))
}

impl<'a> About<'a> {
    fn open(parent: HWND, lang: Lang, resources: &'a Resources) -> Result<Self, String> {
        let settings = Settings::load(&crate::program::paths::home(resources))
            .map_err(|error| error.to_string())?
            .settings;
        let controls = controls(&settings.editor_display_name());
        let form = create_form_with(FORM, controls, parent, lang, resources)?;
        let users: Vec<String> = settings
            .effective_users()
            .into_iter()
            .map(|user| user.name)
            .collect();
        let current = users.iter().position(|name| *name == settings.user_name);
        form.combo_set_items(USER, &users, current);
        if current.is_none() {
            form.set_text(USER, &settings.user_name);
        }
        form.set_text(BASE_GUID, &settings.base_guid_text());
        for (var, toggle) in TOGGLES {
            form.set_checked(var, toggle.get(&settings));
        }
        form.set_topmost(true);
        let mut about = Self {
            form,
            resources,
            lang,
            settings,
            messages: Messages::new(resources, lang, false),
            restart: false,
        };
        about.check_base_guid();
        Ok(about)
    }

    /// Save what was changed, and prepare the new start.
    fn finish(mut self, parent: HWND) -> bool {
        let home = crate::program::paths::home(self.resources);
        let saved = if self.restart {
            prepare_restart(&mut self.settings, &home).map(drop)
        } else {
            self.settings.save(&home).map(drop)
        };
        if let Err(error) = &saved {
            self.messages.error(parent, &error.to_string());
        }
        crate::data::save_tools::refresh_base_guid(self.resources);
        let restart = self.restart && saved.is_ok();
        if restart {
            crate::program::app::request_in_process_restart();
        }
        restart
    }

    /// `LANGVALID($BTNEWBASEGUID)` (55038)
    fn check_base_guid(&mut self) {
        let input = self.form.text(BASE_GUID);
        let checked = self.settings.try_set_base_guid_input(&input);
        if checked.truncated {
            self.form.set_text(BASE_GUID, &checked.normalized);
        }
        let color = if checked.valid { COL_GREEN } else { COL_RED };
        self.form.set_bk_color_var(BASE_GUID, Some(color));
        self.form.set_enabled_var(CLOSE, checked.valid);
    }

    fn step_base_guid(&mut self, steps: i32) {
        let value = self.settings.adjust_base_guid(steps);
        self.form.set_text(BASE_GUID, &value.to_string());
        self.check_base_guid();
    }

    /// 65645: every user has a base GUID.
    fn choose_user(&mut self) {
        let chosen = self.settings.select_user(&self.form.text(USER));
        if chosen.selected {
            self.form.set_text(BASE_GUID, &chosen.base_guid.to_string());
            self.check_base_guid();
        }
    }

    fn close(&mut self) -> bool {
        if !self.form.is_enabled_var(CLOSE) {
            return false;
        }
        let user = self.form.text(USER);
        let guid = self.settings.base_guid;
        if let Err(error) = self.settings.update_current_user(&user, guid) {
            self.messages.error(self.form.hwnd, &error.to_string());
        }
        true
    }

    fn toggle(&mut self, var: &str, toggle: AboutToggle) {
        let checked = self.form.is_checked(var);
        let game = crate::program::paths::game_dir(self.resources);
        let result = match toggle {
            // 65676
            AboutToggle::InstallIntro => {
                let source = self.resources.modtool_dir.as_deref();
                let source = source.unwrap_or(Path::new(""));
                set_intro(&mut self.settings, source, &game, checked).map(drop)
            }
            // UNDERSCOREMODS (47997)
            AboutToggle::ModToolFirst => {
                toggle.set(&mut self.settings, checked);
                let home = crate::program::paths::home(self.resources);
                execute_underscore_mods(&home, &game, checked).map(drop)
            }
            _ => {
                toggle.set(&mut self.settings, checked);
                Ok(())
            }
        };
        if let Err(error) = result {
            self.form.set_checked(var, toggle.get(&self.settings));
            self.messages.error(self.form.hwnd, &error.to_string());
        }
    }

    /// `RELEASEUNUSEDGUIDS(2)` (47948)
    fn release_guids(&mut self) {
        let home = crate::program::paths::home(self.resources);
        let game = crate::program::paths::game_dir(self.resources);
        let language = self.settings.effective_game_language(&home);
        let first = self.settings.modtool_first;
        let window = self.form.hwnd;
        match execute_release_unused_guids(&home, &game, first, &language) {
            Ok(outcome) => {
                crate::data::guids::start_session(&outcome, self.settings.base_guid);
                let released = translate(self.lang, GUID_RELEASED_SUFFIX);
                let text = format!("{}{released}", outcome.released_count());
                self.messages.info(window, &text, 0, COL_GREEN);
            }
            Err(error) => self.messages.error(window, &error.to_string()),
        }
    }

    /// 65624 and 65717. `true` when the program starts again.
    fn clean_up(&mut self, cleanup: Cleanup) -> bool {
        let window = self.form.hwnd;
        let question = match cleanup {
            Cleanup::GameData => "Are you sure?",
            _ => "Empty cache, needs restart",
        };
        if !self.messages.ask(window, "", question) {
            return false;
        }
        let cleaned = self.delete_files(cleanup);
        self.messages.hide();
        if let Err(error) = cleaned {
            self.messages.error(window, &error.to_string());
        }
        self.restart = true;
        true
    }

    fn delete_files(&mut self, cleanup: Cleanup) -> std::io::Result<()> {
        const ASSETS: [&str; 7] = [
            "EditorFiles/_lEffects",
            "EditorFiles/_lResidents",
            "EditorFiles/FeatureUnlock",
            "EditorFiles/PopulationLevel7",
            "EditorFiles/RewardItemPool",
            "EditorFiles/RewardPool",
            "EditorFiles/_tAll",
        ];
        let home = crate::program::paths::home(self.resources);
        let steps: [(&str, &[&str]); 3] = [
            ("Assets...", &ASSETS),
            ("Triggers...", &["EditorFiles/Trigger"]),
            ("Models...", &["modgraphics", "source_xml"]),
        ];
        if cleanup == Cleanup::GameData {
            crate::program::game_models::stop();
        }
        for (step, folders) in steps {
            if cleanup == Cleanup::GameData {
                let text = format!("{}\r\n{step}", translate(self.lang, "Cleaning up..."));
                self.messages.busy(self.form.hwnd, &text, COL_BACKCOLOR);
                for folder in folders {
                    delete_folder(&home.join(folder))?;
                }
            }
        }
        delete_folder(&home.join("Temp"))?;
        fs::create_dir_all(home.join("Temp"))?;
        if cleanup == Cleanup::CacheAndModels {
            let mut open = fs::OpenOptions::new();
            let mut file = open.append(true).create(true).open(home.join("models"))?;
            file.write_all(b"models\r\n")?;
        }
        Ok(())
    }

    fn show_help(&self) {
        let mut window = RECT::default();
        unsafe { GetWindowRect(self.form.hwnd, &mut window) };
        let place = Some((window.right, window.top - 80));
        crate::windows::help::show_at("#settings", place, self.lang, self.resources);
    }

    /// `true` once the window is finished.
    fn click(&mut self, var: &str) -> bool {
        match var {
            CLOSE => return self.close(),
            "$BTPURGECACHE" => return self.clean_up(Cleanup::Cache),
            "$BTPURGECACHE2" => return self.clean_up(Cleanup::CacheAndModels),
            "$BTREEXTRACT" => return self.clean_up(Cleanup::GameData),
            "$BTBASEGUIDDEC" => self.step_base_guid(-1),
            "$BTBASEGUIDINC" => self.step_base_guid(1),
            "$BTRELEASEGUIDS" => self.release_guids(),
            "$BTWEBSITE" => crate::program::shell::open(WEBSITE_URL),
            "$BTHELPABOUT" => self.show_help(),
            "$BTCHOOSEEDITOR" => {
                if super::choose_editor(self.form.hwnd, self.lang, &mut self.settings) {
                    let name = self.settings.editor_display_name();
                    self.form.set_text(EDITOR, &name);
                    self.form.update_tip(EDITOR, &name);
                }
            }
            _ => {
                if let Some((var, toggle)) = TOGGLES.into_iter().find(|(name, _)| *name == var) {
                    self.toggle(var, toggle);
                }
            }
        }
        false
    }
}

fn delete_folder(folder: &Path) -> std::io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

impl ToolDialog for About<'_> {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    /// Escape does nothing here.
    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Close { .. } => {
                self.close();
                true
            }
            UiEvent::Command { id, code, .. } => {
                let var = self.form.var_by_control_id(id);
                match (var, code) {
                    (Some(BASE_GUID), EN_CHANGE) => self.check_base_guid(),
                    (Some(USER), code) if u32::from(code) == CBN_SELCHANGE => self.choose_user(),
                    (Some(var), 0) => return self.click(var),
                    _ => {}
                }
                false
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_drive::Drive;

    /// What "Re-extract data" deletes besides `Temp` (65624).
    const GAME_DATA: [&str; 10] = [
        "EditorFiles/_lEffects",
        "EditorFiles/_lResidents",
        "EditorFiles/FeatureUnlock",
        "EditorFiles/PopulationLevel7",
        "EditorFiles/RewardItemPool",
        "EditorFiles/RewardPool",
        "EditorFiles/_tAll",
        "EditorFiles/Trigger",
        "modgraphics",
        "source_xml",
    ];

    #[test]
    fn every_control_changes_the_configuration() {
        let _turn = crate::program::app::lock_restart_for_test();
        let dir = tempfile::tempdir().expect("tempdir");
        let mut resources = Resources::discover(None, None, None, None, None);
        resources.workspace_root = Some(dir.path().to_owned());
        let home = crate::program::paths::home(&resources);
        let mods = crate::program::paths::game_mods_dir(&resources);
        for folder in [
            home.join("Temp"),
            home.join("EditorFiles/_pProductsAll"),
            home.join("new_mods"),
            mods.clone(),
        ]
        .into_iter()
        .chain(GAME_DATA.map(|folder| home.join(folder)))
        {
            fs::create_dir_all(folder).expect("folder");
        }
        let page = home.join("html").join(Lang::English.suffix());
        fs::create_dir_all(&page).expect("folder");
        fs::write(page.join("modtool.htm"), "<html></html>").expect("page");
        let open = || {
            let mut about =
                About::open(std::ptr::null_mut(), Lang::English, &resources).expect("window");
            about.messages = Messages::new(&resources, Lang::English, true);
            about
        };
        let mut about = open();

        // The base GUID: steps, a wrong and a too long number.
        about.click_on("$BTBASEGUIDINC");
        about.click_on("$BTBASEGUIDINC");
        about.click_on("$BTBASEGUIDDEC");
        assert_eq!(about.form.text(BASE_GUID), "1400001000");
        about.form.set_text(BASE_GUID, "123");
        about.changed(BASE_GUID, EN_CHANGE);
        assert!(!about.form.is_enabled_var(CLOSE));
        about.form.set_text(BASE_GUID, "15000000001");
        about.changed(BASE_GUID, EN_CHANGE);
        assert_eq!(about.form.text(BASE_GUID), "1500000000");
        assert!(about.form.is_enabled_var(CLOSE));

        // A new user keeps the number, a known one brings his own.
        about.form.set_text(USER, "Second");
        about.changed(USER, CBN_SELCHANGE as u16);
        about.step_base_guid(1);
        about.form.combo_select(USER, 0);
        about.changed(USER, CBN_SELCHANGE as u16);
        assert_eq!(about.form.text(BASE_GUID), "1500000000");
        assert_eq!(about.settings.users.len(), 2);

        for (var, toggle) in TOGGLES {
            let before = toggle.get(&about.settings);
            about.form.set_checked(var, !before);
            about.click_on(var);
            assert_eq!(toggle.get(&about.settings), !before, "{var}");
        }
        about.click_on("$BTRELEASEGUIDS");
        assert_eq!(about.messages.last(), Some("0 GUIDs released."));
        about.click_on("$BTWEBSITE");
        about.click_on("$BTHELPABOUT");
        crate::test_drive::help_shows("#settings");

        about.messages.answer(None);
        assert!(!about.click_on("$BTPURGECACHE"));
        assert!(about.click_on(CLOSE));
        assert!(!about.finish(std::ptr::null_mut()));
        let saved = Settings::load(&home).expect("settings").settings;
        assert_eq!(saved.base_guid, 1_500_000_000);
        assert_eq!(saved.users.len(), 2);

        // Cleaning up starts the program again.
        for (button, kept) in [
            ("$BTPURGECACHE", true),
            ("$BTPURGECACHE2", true),
            ("$BTREEXTRACT", false),
        ] {
            fs::write(home.join("Temp/names.cache"), "x").expect("write");
            let mut about = open();
            assert!(about.click_on(button));
            assert!(about.finish(std::ptr::null_mut()));
            assert!(crate::program::app::take_in_process_restart());
            assert_eq!(fs::read_dir(home.join("Temp")).expect("Temp").count(), 0);
            for folder in GAME_DATA {
                assert_eq!(home.join(folder).exists(), kept, "{button} {folder}");
            }
            assert!(home.join("new_mods").exists());
            assert!(home.join("EditorFiles/_pProductsAll").exists());
        }
        assert_eq!(
            fs::read_to_string(home.join("models")).unwrap(),
            "models\r\n"
        );
    }
}
