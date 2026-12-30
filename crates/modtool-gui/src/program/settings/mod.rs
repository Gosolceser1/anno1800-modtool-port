//! The windows that change `AssetEditor.ini` and the start of a game.
//!
//! * [`about`] - configuration (`CREATEABOUTGUI` 65472)
//! * [`start_options`] - money, regions and ships of a new game
//!   (`CREATEGLOBALGUI` 65044)
//! * [`first_run`] - language, game folder and textures (`INILOAD` 55108)

mod about;
mod first_run;
mod registry;
mod start_options;

use std::path::Path;

use modtool_features::settings::Settings;
use windows_sys::Win32::Foundation::HWND;

use crate::program::resources::Resources;
use crate::ui::form::{Lang, translate};

pub(crate) use about::configure;
pub(crate) use first_run::load_or_ask;
pub(crate) use start_options::edit_start_options;

/// 52396 and 65620: the program that shows the XML of an object. `false` when
/// the user cancels.
fn choose_editor(owner: HWND, lang: Lang, settings: &mut Settings) -> bool {
    let current = Path::new(&settings.editor);
    let chosen = crate::ui::file_dialog::pick_file(
        owner,
        &translate(lang, "Choose your text editor"),
        "Executable (*.exe)\0*.exe\0(*.cmd)\0*.cmd\0(*.bat)\0*.bat\0",
        current.parent().unwrap_or(Path::new("")),
        &settings.editor,
    );
    chosen.is_some_and(|path| settings.set_editor_if_exists(&path))
}

/// Right click on `$BTFINDER` (52395).
pub(crate) fn choose_text_editor(owner: HWND, lang: Lang, resources: &Resources) {
    let home = crate::program::paths::home(resources);
    let saved = Settings::load(&home).and_then(|load| {
        let mut settings = load.settings;
        if choose_editor(owner, lang, &mut settings) {
            settings.save(&home)?;
        }
        Ok(())
    });
    if let Err(error) = saved {
        eprintln!("warning: {error}");
    }
}
