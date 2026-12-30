//! `GETUSERGUID` (55898): type a GUID for a new object.

use std::time::{Duration, Instant};

use modtool_features::guid::{GUID_MAX, GUID_MIN};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, GetSystemMetrics, WS_POPUP, WS_THICKFRAME,
};

use crate::program::resources::Resources;
use crate::ui::control_table::{Table, bookman, popup};
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{Kind, Lang, Rect, translate};
use crate::ui::native::{CreateOptions, NativeForm, UiEvent, drain_events, pump_messages};
use crate::ui::tool_dialog::{ToolDialog, run_blocking};

const TEXT: &str = "$DTEXT";
const INPUT: &str = "$DUSERINPUT";

struct GuidWindow {
    form: NativeForm,
    lang: Lang,
    text: String,
    guid: Option<u32>,
}

/// `text` is translated; `suggested` is shown first.
pub fn ask_guid(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    text: &str,
    suggested: &str,
) -> Option<u32> {
    let font = bookman(10.0, 400);
    let text = translate(lang, text);
    let mut table = Table::new("GETUSERGUID", 55898);
    table.heading(TEXT, &text, Rect::new(8, 8, 184, 24), font);
    let rect = Rect::new(8, 36, 184, 24);
    table.text(Kind::Input, INPUT, suggested, rect, font);
    table
        .button_tip("$_OK", "OK", Rect::new(20, 74, 67, 20), font)
        .style_value = 1;
    table.button_tip("$_NO", "Cancel", Rect::new(119, 74, 67, 20), font);
    // 200 x 104 without the border ($WS_SIZEBOX).
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: 200,
        bottom: 104,
    };
    unsafe { AdjustWindowRectEx(&mut frame, WS_POPUP | WS_THICKFRAME, 0, 0) };
    let size = (frame.right - frame.left, frame.bottom - frame.top);
    let mut window = popup("GETUSERGUID", 55898, size, false);
    window.style |= 0x0004_0000;
    window.background = 14_737_568;
    let screen = unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) };
    let options = CreateOptions {
        position: Some((screen.0 / 2 - 100, screen.1 / 2 - 54)),
        owner: (!parent.is_null()).then_some(parent),
        hidden: true,
        ..CreateOptions::default()
    };
    let form = NativeForm::create(&window, table.leak(), &[], resources, lang, options)
        .map_err(|error| eprintln!("warning: GETUSERGUID: {error}"))
        .ok()?;
    form.focus_and_select(INPUT);
    let window = GuidWindow {
        form,
        lang,
        text,
        guid: None,
    };
    run_blocking(window, parent, ModalDesaturation::block(parent)).guid
}

impl GuidWindow {
    fn accept(&mut self) -> bool {
        let typed = self.form.text(INPUT).trim().parse().ok();
        self.guid = typed.filter(|guid| (GUID_MIN..=GUID_MAX).contains(guid));
        if self.guid.is_none() {
            self.form.set_text(TEXT, &translate(self.lang, "invalid"));
            let end = Instant::now() + Duration::from_millis(750);
            while Instant::now() < end && pump_messages(15) {
                drain_events();
            }
            self.form.set_text(TEXT, &self.text);
        }
        self.guid.is_some()
    }
}

impl ToolDialog for GuidWindow {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Close { .. } | UiEvent::ContextMenu { .. } => true,
            // OK is the default button.
            UiEvent::Key { vk: 0x0D, .. } => self.accept(),
            UiEvent::Command { id, code: 0, .. } => match self.form.var_by_control_id(id) {
                Some("$_OK") => self.accept(),
                Some("$_NO") => true,
                _ => false,
            },
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_drive::{ENTER, then, then_click, then_press};

    #[test]
    fn only_a_valid_guid_is_accepted() {
        let resources = Resources::default();
        let ask = |suggested: &str| {
            let parent = std::ptr::null_mut();
            ask_guid(parent, Lang::English, &resources, "GUID", suggested)
        };
        then(|form| {
            assert_eq!(form.text(INPUT), "12");
            Some(crate::test_drive::click(form, "$_OK"))
        });
        then(|form| {
            assert_eq!(form.text(TEXT), "GUID");
            form.set_text(INPUT, &GUID_MIN.to_string());
            None
        });
        then_click("$_OK");
        assert_eq!(ask("12"), Some(GUID_MIN));
        then_press(ENTER);
        assert_eq!(ask(&GUID_MAX.to_string()), Some(GUID_MAX));
        then_click("$_NO");
        assert_eq!(ask("1500000000"), None);
        then(|form| {
            let (window, target) = (form.hwnd as isize, 0);
            Some(UiEvent::ContextMenu { window, target })
        });
        assert_eq!(ask("1500000000"), None);
    }
}
