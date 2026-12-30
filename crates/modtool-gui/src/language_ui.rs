//! The language choice of `$BTSWITCHLANG` (`GUISWITCHLANG` 52936–52954).

use modtool_features::settings::{Settings, prepare_restart};
use modtool_features::translation::GameLanguage;
use windows_sys::Win32::Foundation::HWND;

use crate::choice::{QuickChoice, QuickChoiceParams};
use crate::form::{Lang, translate};
use crate::native::{editor_origin, message_box};
use crate::overlay_ui::{WaitSplash, WaitSplashKind, WaitSplashOptions};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// Let the user choose one of the eleven languages. ModTool then starts again
/// in it (`RELOADAPP` 65744), so the editor has to close when this returns a
/// language. As in the original, changes that were not exported are lost.
pub(crate) fn choose_language(parent: HWND, lang: Lang, resources: &Resources) -> Option<Lang> {
    let names = Lang::ALL.map(|language| language.gui_name().to_owned());
    let choice = QuickChoice::open(
        QuickChoiceParams {
            parent,
            lang,
            title0: &translate(lang, "Choose language"),
            title1: "",
            choices: &names,
            numsel: 1,
            checkboxes: 0,
            width: 300,
            height: 400,
            sort: false,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &GameTexts::default(),
        },
        resources,
    )
    .map_err(|error| eprintln!("warning: {error}"))
    .ok()?;
    let name = choice.run(parent)?;
    let chosen = Lang::ALL
        .into_iter()
        .find(|language| language.gui_name() == name)?;

    let splash = WaitSplash::open(
        WaitSplashOptions {
            kind: WaitSplashKind::ShowWaitSplash2,
            lang,
            parent: Some(parent),
            position: editor_origin(),
            ..Default::default()
        },
        resources,
    );
    let saved = save_language(chosen, resources);
    drop(splash);
    if let Err(error) = saved {
        message_box(parent, &error, crate::app::APP_TITLE, 0x30);
        return None;
    }
    crate::editor_tools::clear_quick_sandbox(resources);
    crate::app::request_in_process_restart();
    Some(chosen)
}

/// `GAMESWITCHLANG` (52955): the texts of the game change with the language.
fn save_language(language: Lang, resources: &Resources) -> Result<(), String> {
    let home = crate::paths::home(resources);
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
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Controls::{
        LVIF_STATE, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_SETITEMSTATE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BM_CLICK, EnumThreadWindows, FindWindowExW, GetWindowRect, KillTimer, PostMessageW,
        SendMessageW, SetTimer,
    };

    unsafe extern "system" fn find_choice(window: HWND, found: LPARAM) -> i32 {
        unsafe {
            let mut rect: RECT = std::mem::zeroed();
            GetWindowRect(window, &mut rect);
            if (rect.right - rect.left, rect.bottom - rect.top) == (300, 400) {
                *(found as *mut HWND) = window;
            }
        }
        1
    }

    /// Select the third language and press OK, as soon as the window is open.
    unsafe extern "system" fn press(_: HWND, _: u32, timer: usize, _: u32) {
        let class = |name: &str| crate::native::wide(name);
        unsafe {
            let mut window: HWND = std::ptr::null_mut();
            EnumThreadWindows(
                GetCurrentThreadId(),
                Some(find_choice),
                &raw mut window as LPARAM,
            );
            if window.is_null() {
                return;
            }
            KillTimer(std::ptr::null_mut(), timer);
            let child = |after: HWND, name: &str| {
                FindWindowExW(window, after, class(name).as_ptr(), std::ptr::null())
            };
            let list = child(std::ptr::null_mut(), "SysListView32");
            let mut item: LVITEMW = std::mem::zeroed();
            item.mask = LVIF_STATE;
            item.state = LVIS_SELECTED | LVIS_FOCUSED;
            item.stateMask = item.state;
            SendMessageW(list, LVM_SETITEMSTATE, 2, &raw mut item as LPARAM);
            PostMessageW(child(std::ptr::null_mut(), "Button"), BM_CLICK, 0, 0);
        }
    }

    #[test]
    fn the_chosen_language_is_saved_and_modtool_starts_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut resources = Resources::discover(None, None, None, None, None);
        resources.workspace_root = Some(dir.path().to_owned());
        let home = crate::paths::home(&resources);
        let unsaved = home.join("Temp").join("farms.quick");
        std::fs::create_dir_all(home.join("Temp")).unwrap();
        std::fs::write(&unsaved, "").unwrap();
        let _ = crate::app::take_in_process_restart();

        unsafe { SetTimer(std::ptr::null_mut(), 0, 200, Some(press)) };
        let chosen = choose_language(std::ptr::null_mut(), Lang::English, &resources);

        assert_eq!(chosen, Some(Lang::French));
        assert!(crate::app::take_in_process_restart());
        assert!(!unsaved.exists());
        let settings = Settings::load(&home).unwrap().settings;
        assert_eq!(settings.language, Lang::French);
        assert_eq!(settings.game_language.as_str(), "french");
    }
}
