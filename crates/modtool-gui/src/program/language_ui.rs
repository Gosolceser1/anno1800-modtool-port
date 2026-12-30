//! The language choice of `$BTSWITCHLANG` (`GUISWITCHLANG` 52936–52954).

use modtool_features::settings::{Settings, prepare_restart};
use modtool_features::translation::GameLanguage;
use windows_sys::Win32::Foundation::HWND;

use crate::data::texts::GameTexts;
use crate::editors::object_icon::IconContext;
use crate::program::resources::Resources;
use crate::program::splash::WaitSplash;
use crate::ui::form::{Lang, translate};
use crate::ui::native::message_box;
use crate::windows::popups::{Choice, choose};

/// Let the user choose one of the eleven languages. ModTool then starts again
/// in it (`RELOADAPP` 65744), so the editor has to close when this returns a
/// language. As in the original, changes that were not exported are lost.
pub(crate) fn choose_language(parent: HWND, lang: Lang, resources: &Resources) -> Option<Lang> {
    let names = Lang::ALL.map(|language| language.gui_name().to_owned());
    let context = IconContext {
        loaded: None,
        resources,
        texts: &GameTexts::default(),
        lang,
    };
    let choice = Choice {
        title: &translate(lang, "Choose language"),
        size: (300, 400),
        sort: false,
        pressed: true,
        ..Choice::new(&names)
    };
    let name = choose(parent, &context, &choice)?.pop()?;
    let chosen = Lang::ALL
        .into_iter()
        .find(|language| language.gui_name() == name)?;

    let splash = WaitSplash::at_restart(parent, lang, resources);
    let saved = save_language(chosen, resources);
    drop(splash);
    if let Err(error) = saved {
        message_box(parent, &error, crate::program::app::APP_TITLE, 0x30);
        return None;
    }
    crate::data::quick_files::clear(
        &crate::data::quick_files::temp_folder(resources, None),
        None,
    );
    crate::program::app::request_in_process_restart();
    Some(chosen)
}

/// `GAMESWITCHLANG` (52955): the texts of the game change with the language.
fn save_language(language: Lang, resources: &Resources) -> Result<(), String> {
    let home = crate::program::paths::home(resources);
    let mut settings = Settings::load(&home)
        .map_err(|error| error.to_string())?
        .settings;
    settings.language = language;
    settings.game_language = GameLanguage::from_language(language);
    prepare_restart(&mut settings, &home)
        .map(drop)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_drive::{then, then_click};
    use crate::ui::native::UiEvent;

    #[test]
    fn the_chosen_language_is_saved_and_modtool_starts_again() {
        let _turn = crate::program::app::lock_restart_for_test();
        let dir = tempfile::tempdir().unwrap();
        let mut resources = Resources::discover(None, None, None, None, None);
        resources.workspace_root = Some(dir.path().to_owned());
        let home = crate::program::paths::home(&resources);
        let unsaved = home.join("Temp").join("farms.quick");
        std::fs::create_dir_all(home.join("Temp")).unwrap();
        std::fs::write(&unsaved, "").unwrap();
        let _ = crate::program::app::take_in_process_restart();

        then(|form| {
            form.listview_select("$QPICKLIST2", 2);
            let window = form.hwnd as isize;
            Some(UiEvent::MouseUp { window })
        });
        then_click("$OK");
        let chosen = choose_language(std::ptr::null_mut(), Lang::English, &resources);

        assert_eq!(chosen, Some(Lang::French));
        assert!(crate::program::app::take_in_process_restart());
        assert!(!unsaved.exists());
        let settings = Settings::load(&home).unwrap().settings;
        assert_eq!(settings.language, Lang::French);
        assert_eq!(settings.game_language.as_str(), "french");
    }
}
