//! The small windows that ask for something: yes or no, a value, a GUID.
//!
//! Different from the original in all of them: the captions of the buttons can
//! be read (`$BS_BITMAP` hid them), Enter confirms and Esc cancels, and the
//! close button cancels instead of being ignored.

mod guid;
mod names;
mod two_values;
mod used_guids;
mod value;
mod yes_no;

pub use guid::*;
pub use names::*;
pub use two_values::*;
pub use used_guids::*;
pub use value::*;
pub use yes_no::*;

use std::cell::RefCell;
use std::time::{Duration, Instant};

use modtool_features::translation::{CleanStringMode, clean_string};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, GetSystemMetrics, IsWindow, SendMessageW, SetForegroundWindow,
};

use crate::form::{
    Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translate, translation_de,
};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, wide};
use crate::resources::Resources;
use crate::text_size::string_size;

/// `$G_LVFONT` (38671).
const BOOKMAN: &str = "Bookman Old Style";
/// AutoIt's default dialog font when no `GUISetFont` call applies.
const SHELL: &str = "MS Shell Dlg";

/// `$COL_BACKCOLOR` (38611).
const BACKCOLOR: i32 = 14_340_007;
/// `$COL_YELLOW` (38609).
const YELLOW: i32 = 15_843_084;
/// `$COL_GREEN` (38605).
const GREEN: i32 = 10_547_360;
/// `$COL_RED` (38603).
const RED: i32 = 15_769_760;
/// Colour key `16711935` for `_WinAPI_SetLayeredWindowAttributes` (54428,
/// 55557, 55805).
const COLOR_KEY: u32 = 0x00FF_00FF;
/// Background of `GETUSERGUID` (`GUISetBkColor(14737568, ...)`, 55912).
const USER_GUID_BACKCOLOR: u32 = 0x00E0_E0A0;
/// `$GUI_WS_EX_PARENTDRAG` (drag handle pictures / label style flag).
const PARENTDRAG_EXSTYLE: i32 = 0x0010_0000;

/// `$G_BASEGUID` (38957): first GUID handed out by `GETFREEGUID`.
pub const LEGACY_GUID_BASE: &str = "1400000000";
/// `$G_GUID_MIN` (38600).
pub const GUID_MIN: u64 = 1_400_000_000;
/// `$G_GUID_MAX` (38601).
pub const GUID_MAX: u64 = 2_100_000_000;
/// `Sleep(750)` while `GETUSERGUID` shows `"invalid"` (55934).
pub const INVALID_MESSAGE_MS: u64 = 750;
/// File size constants of the AutoIt geometry.
const SHELL_W: i32 = 1600;
const SHELL_H: i32 = 692;
const GET2VAL_W: i32 = 220;
const GET2VAL_H: i32 = 200;
const YESNO_W: i32 = 400;
const USERVALUES_H: i32 = 210;
const USERVALUE_H: i32 = 110;
const USERGUID_W: i32 = 200;
const USERGUID_H: i32 = 104;
/// `$WIDTH` floor for `GETUSERVALUES` (keeps OK at x=20 and Cancel at
/// `$WIDTH-88` from overlapping; source callers pass 300).
const MIN_USERVALUES_WIDTH: i32 = 180;
/// `$WIDTH` floor for `GETUSERVALUE` (keeps OK at x=68 and Cancel at x=136
/// from overlapping at 272 px and the split inputs positive; source callers
/// pass 300).
pub const MIN_USERVALUE_WIDTH: i32 = 272;

const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_Y: u32 = 0x59;
const VK_J: u32 = 0x4A;
const VK_N: u32 = 0x4E;

const SS_CENTER: i32 = 1;

fn leak(text: impl Into<String>) -> &'static str {
    Box::leak(text.into().into_boxed_str())
}

/// Leak one resolved string for both the English and German `ControlSpec`
/// slots (used for caller-provided text that was already translated for the
/// current language).
fn leak_both(text: impl Into<String>) -> (&'static str, &'static str) {
    let leaked = leak(text);
    (leaked, leaked)
}

/// English source key + original `trans_ger.xml` translation for a fixed
/// caption (`GUI_TRANSLATE` string); `NativeForm` picks the slot by language.
fn text_pair(key: &str) -> (&'static str, &'static str) {
    let english = leak(key.to_owned());
    let german = translation_de(key).unwrap_or(english);
    (english, german)
}

/// Template for a runtime `ControlSpec` (neutral defaults; every builder
/// overrides the fields that differ from the AutoIt call).
fn base_spec(function: &'static str, font: FontSpec) -> ControlSpec {
    ControlSpec {
        instance: "",
        line: 0,
        function,
        kind: Kind::Label,
        var: "",
        text_key: "",
        text_en: "",
        text_de: "",
        rect: Rect::new(0, 0, 0, 0),
        style_value: -1,
        style_expr: "",
        exstyle_value: -1,
        exstyle_expr: "",
        parent: "",
        image: "",
        images: &[],
        dynamic_image: false,
        tooltip_key: "",
        tooltip_en: "",
        tooltip_de: "",
        font,
        fg: -1,
        bg: -3,
        visible: true,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    }
}

fn live_parent(parent: HWND) -> Option<HWND> {
    if !parent.is_null() && unsafe { IsWindow(parent) != 0 } {
        Some(parent)
    } else {
        None
    }
}

/// Start a blocking modal loop: drop stale notifications, disable the parent
/// (when alive), show/foreground the dialog. Returns whether the parent was
/// disabled and must be re-enabled by [`end_modal`].
fn begin_modal(form: &NativeForm, parent: HWND) -> bool {
    let _ = drain_events();
    let alive = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
    if alive {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    form.show();
    form.foreground();
    alive
}

/// `GUISwitch($PARENT)` + `WinActivate($PARENT)` (54441, 55642–55643,
/// 55841–55842, 55940–55941): re-enable and foreground the owner. Called
/// after the dialog window has been destroyed.
fn end_modal(parent: HWND, parent_alive: bool) {
    if parent_alive {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
        }
    }
}

#[cfg(test)]
mod tests;
