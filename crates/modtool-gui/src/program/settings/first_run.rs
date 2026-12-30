//! Reads the settings; the first start asks for the language, the game folder
//! and the quality of the textures (`INILOAD` 55108).

use std::path::{Path, PathBuf};

use modtool_features::settings::{
    AnnoPathSelection, FirstRunSetup, FirstRunStarted, Settings, TextureQuality,
};

use crate::program::resources::Resources;
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{COL_GREEN, COL_RED, COL_YELLOW, ControlSpec, FontSpec, Lang, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{NativeForm, UiEvent};
use crate::ui::tool_dialog::{EN_CHANGE, ToolDialog, create_form_with, run_blocking};

const FORM: &str = "F16";
const PATH: &str = "$IPATH_LANG";
const BASE_GUID: &str = "$IBASE_LANG";
const USER: &str = "$IUSER";
const START: &str = "$BTSTART_LANG";
const QUALITIES: [(&str, TextureQuality); 6] = [
    ("$RB0", TextureQuality::Best),
    ("$RB1", TextureQuality::VeryGood),
    ("$RB2", TextureQuality::Good),
    ("$RB3", TextureQuality::Average),
    ("$RB4", TextureQuality::Bad),
    ("$RB5", TextureQuality::NoTextures),
];
/// Control, German and English.
const TEXTS: [(&str, &str, &str); 12] = [
    ("$LBTOP", "Sprache wählen", "Language Selector"),
    (USER_LABEL, "Benutzer", "User name"),
    (
        "$LBPATH",
        "Anno 1800 Spiele-Ordner",
        "Anno 1800 game folder",
    ),
    ("$BTEXIT", "Ende", "Exit"),
    ("$LBMODELTITLE1", "3D-Modelle", "3D-Models"),
    ("$LBMODELTITLE2", "Qualität der Texturen", "Texture quality"),
    (
        "$RB0",
        "Am besten, ~20.2 GB, ~5:00 Minuten",
        "Best, ~20.2 GB, ~5:00 minutes",
    ),
    (
        "$RB1",
        "Sehr gut, ~7.5 GB, ~4:00 Minuten",
        "Very good, ~7.5 GB, ~4:00 minutes",
    ),
    (
        "$RB2",
        "Gut, ~4.2 GB, ~3:30 Minuten",
        "Good, ~4.2 GB, ~3:30 minutes",
    ),
    (
        "$RB3",
        "Mäßig, ~3.2 GB, ~3:00 Minuten",
        "Average, ~3.2 GB, ~3:00 minutes",
    ),
    (
        "$RB4",
        "Schlecht, ~3.0 GB, ~2:45 Minuten",
        "Bad, ~3.0 GB, ~2:45 minutes",
    ),
    (
        "$RB5",
        "Keine Texturen, ~1.8 GB, ~2:30 Minuten",
        "No textures, ~1.8 GB, ~2:30 minutes",
    ),
];
const USER_LABEL: &str = "$LBUSER";

/// The settings of `home`. `ask` shows the window although there are some.
/// `None` when the user leaves the program.
pub(crate) fn load_or_ask(
    home: &Path,
    lang: Lang,
    resources: &Resources,
    ask: bool,
) -> Result<Option<(Settings, TextureQuality)>, String> {
    let load = Settings::load(home).map_err(|error| error.to_string())?;
    if !load.report.needs_setup(ask) {
        return Ok(Some((load.settings, TextureQuality::default())));
    }
    let setup = FirstRunSetup::from_load(&load, &super::registry::read_text, &|name| {
        std::env::var(name).ok()
    });
    let window = FirstRun::open(home, lang, resources, load.settings, setup)?;
    let nobody = std::ptr::null_mut();
    let window = run_blocking(window, nobody, ModalDesaturation::block(nobody));
    Ok(window
        .started
        .map(|started| (started.settings, started.texture_quality)))
}

struct FirstRun<'a> {
    form: NativeForm,
    resources: &'a Resources,
    home: PathBuf,
    settings: Settings,
    setup: FirstRunSetup,
    messages: Messages,
    started: Option<FirstRunStarted>,
}

/// Fonts and colours that the table of the form lacks.
fn controls() -> Option<&'static [ControlSpec]> {
    let mut controls = crate::tables::form(FORM)?.controls.to_vec();
    for control in &mut controls {
        let number = control.instance.rsplit_once("-I")?.1.parse().ok()?;
        let (size, weight) = match number {
            10 | 22 => (20.0, 800),
            13..=21 => (12.0, 400),
            23 => (12.0, 200),
            24..=29 => (10.0, 200),
            _ => continue,
        };
        control.font = FontSpec::new(size, weight, "Bookman Old Style");
        match number {
            // $GUI_BKCOLOR_TRANSPARENT
            10 => (control.var, control.fg, control.bg) = ("$LBTOP", COL_YELLOW as i32, -2),
            20 => control.bg = COL_GREEN as i32,
            _ => {}
        }
    }
    Some(Box::leak(controls.into_boxed_slice()))
}

impl<'a> FirstRun<'a> {
    fn open(
        home: &Path,
        lang: Lang,
        resources: &'a Resources,
        settings: Settings,
        setup: FirstRunSetup,
    ) -> Result<Self, String> {
        let form = create_form_with(FORM, controls(), std::ptr::null_mut(), lang, resources)?;
        form.set_text(PATH, &setup.game_path.to_string_lossy());
        form.set_text(USER, &setup.user_name);
        form.set_text(BASE_GUID, &setup.base_guid_input);
        for (var, quality) in QUALITIES {
            form.set_checked(var, quality == setup.texture_quality);
        }
        form.set_topmost(true);
        let mut window = Self {
            form,
            resources,
            home: home.to_owned(),
            messages: Messages::new(resources, setup.language, false),
            settings,
            setup,
            started: None,
        };
        window.show_language();
        window.check();
        Ok(window)
    }

    fn show_language(&self) {
        let german = self.setup.language == Lang::German;
        for (var, de, en) in TEXTS {
            self.form.set_text(var, if german { de } else { en });
        }
        let (de, en) = if german {
            ("bt_ger_big_sel.jpg", "bt_eng_big.jpg")
        } else {
            ("bt_ger_big.jpg", "bt_eng_big_sel.jpg")
        };
        self.form.set_image("$BTGER", self.resources, de);
        self.form.set_image("$BTENG", self.resources, en);
    }

    fn choose_language(&mut self, language: Lang) {
        self.setup.set_ui_language(language);
        self.messages.set_lang(language);
        self.show_language();
    }

    /// `LANGVALID` (55008)
    fn check(&mut self) {
        self.setup.game_path = PathBuf::from(self.form.text(PATH));
        self.setup.base_guid_input = self.form.text(BASE_GUID);
        self.setup.user_name = self.form.text(USER);
        let checked = self.setup.validate();
        if checked.base_guid.truncated {
            self.form.set_text(BASE_GUID, &checked.base_guid.normalized);
        }
        for (var, valid) in [
            (PATH, checked.game_folder_ok),
            (BASE_GUID, checked.base_guid.valid),
        ] {
            let color = if valid { COL_GREEN } else { COL_RED };
            self.form.set_bk_color_var(var, Some(color));
        }
        self.form.set_enabled_var(START, checked.can_start);
    }

    /// `SELECTANNOPATH` (64903)
    fn choose_folder(&mut self, folder: Option<&Path>) {
        let text = match self.setup.select_anno_path(folder) {
            AnnoPathSelection::Cancelled => return,
            AnnoPathSelection::Accepted => self.setup.game_path.to_string_lossy().into_owned(),
            AnnoPathSelection::InvalidFolder => String::new(),
        };
        self.form.set_text(PATH, &text);
        self.check();
    }

    fn start(&mut self) -> bool {
        self.check();
        if !self.form.is_enabled_var(START) {
            return false;
        }
        let started = self.setup.apply(self.settings.clone());
        let saved = started.and_then(|mut started| {
            started.settings.save(&self.home)?;
            Ok(started)
        });
        match saved {
            Ok(started) => self.started = Some(started),
            Err(error) => self.messages.error(self.form.hwnd, &error.to_string()),
        }
        self.started.is_some()
    }

    /// `true` once the window is finished.
    fn click(&mut self, var: &str) -> bool {
        match var {
            START => return self.start(),
            "$BTEXIT" => return true,
            "$BTGER" => self.choose_language(Lang::German),
            "$BTENG" => self.choose_language(Lang::English),
            "$BTPATH" => {
                let title = translate(self.setup.language, "Point to your Anno 1800 gamefolder");
                let current = self.setup.game_path.clone();
                let folder = crate::ui::file_dialog::pick_folder(self.form.hwnd, &title, &current);
                self.choose_folder(folder.as_deref());
            }
            _ => {
                if let Some((_, quality)) = QUALITIES.into_iter().find(|(name, _)| *name == var) {
                    self.setup.texture_quality = quality;
                }
            }
        }
        false
    }
}

impl ToolDialog for FirstRun<'_> {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    /// Escape does nothing here.
    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Close { .. } => return true,
            UiEvent::Key { vk: 0x0D, .. } => return self.start(),
            UiEvent::Command {
                code: EN_CHANGE, ..
            } => self.check(),
            UiEvent::Command { id, code: 0, .. } => {
                if let Some(var) = self.form.var_by_control_id(id) {
                    return self.click(var);
                }
            }
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn send(window: &mut FirstRun, var: &str, code: u16) -> bool {
        window.handle_event(UiEvent::Command {
            window: window.form.hwnd as isize,
            id: window.form.control_id_for_var(var).expect(var),
            code,
        })
    }

    #[test]
    fn language_folder_user_and_quality_are_saved() {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = dir.path().join("home");
        let game = dir.path().join("game");
        fs::create_dir_all(&home).expect("home");
        fs::create_dir_all(game.join("maindata")).expect("game");
        fs::write(game.join("maindata/data0.rda"), "").expect("archive");
        let resources = Resources::discover(None, None, None, None, None);
        let setup = FirstRunSetup::fresh(&|_: &str, _: &str| None, &|_| None);
        let mut window = FirstRun::open(
            &home,
            Lang::German,
            &resources,
            Settings::default(),
            setup.clone(),
        )
        .expect("window");
        assert_eq!(window.form.text("$LBTOP"), "Sprache wählen");
        assert!(window.form.is_checked("$RB2"));
        send(&mut window, "$BTENG", 0);
        assert_eq!(
            window.form.text("$RB5"),
            "No textures, ~1.8 GB, ~2:30 minutes"
        );
        send(&mut window, "$BTGER", 0);
        assert_eq!(window.form.text("$BTEXIT"), "Ende");
        send(&mut window, "$BTENG", 0);

        // Only a folder with the game and a valid base GUID allow the start.
        window.choose_folder(Some(dir.path()));
        assert_eq!(window.form.text(PATH), "");
        assert!(!window.form.is_enabled_var(START));
        let enter = UiEvent::Key {
            vk: 0x0D,
            ctrl: false,
            window: window.form.hwnd as isize,
        };
        assert!(!window.handle_event(enter));
        window.choose_folder(Some(&game));
        window.choose_folder(None);
        assert_eq!(window.form.text(PATH), game.to_string_lossy());
        assert!(window.form.is_enabled_var(START));
        window.form.set_text(BASE_GUID, "13");
        send(&mut window, BASE_GUID, EN_CHANGE);
        assert!(!window.form.is_enabled_var(START));
        window.form.set_text(BASE_GUID, "15000000009");
        send(&mut window, BASE_GUID, EN_CHANGE);
        assert_eq!(window.form.text(BASE_GUID), "1500000000");
        window.form.set_text(USER, "Tester");
        for (var, quality) in QUALITIES {
            send(&mut window, var, 0);
            assert_eq!(window.setup.texture_quality, quality);
        }
        assert!(send(&mut window, START, 0));
        let started = window.started.take().expect("started");
        assert_eq!(started.texture_quality, TextureQuality::NoTextures);

        // The next start does not ask.
        let (settings, _) = load_or_ask(&home, Lang::German, &resources, false)
            .expect("settings")
            .expect("not left");
        assert_eq!(settings.language, Lang::English);
        assert_eq!(settings.game_path, game);
        assert_eq!(settings.user_name, "Tester");
        assert_eq!(settings.base_guid, 1_500_000_000);

        let mut window =
            FirstRun::open(&home, Lang::German, &resources, settings, setup).expect("window");
        assert!(send(&mut window, "$BTEXIT", 0));
        assert!(window.started.is_none());
    }
}
