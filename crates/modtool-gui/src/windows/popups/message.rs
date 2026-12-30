//! Messages and yes/no questions: `SHOWINFOMSG` (55416) and `YESNO` (55523).

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, WS_EX_TOPMOST};

use crate::program::resources::Resources;
use crate::ui::control_table::{Table, bookman, popup};
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{COL_BACKCOLOR, COL_GREEN, COL_RED, COL_YELLOW, Kind, Lang, Rect};
use crate::ui::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, editor_origin, pump_messages,
};
use crate::ui::text_size::string_size;
use crate::ui::tool_dialog::{ToolDialog, run_blocking};

/// Arguments of `SHOWINFOMSG`.
#[derive(Debug, Clone)]
pub struct InfoMsgOptions {
    pub header: String,
    pub text: String,
    /// Closes by itself after this time; 0 waits for the OK button.
    pub close_ms: u32,
    pub color: u32,
    /// Stays until [`InfoMsg`] is dropped; no OK button.
    pub forget: bool,
    pub parent: Option<HWND>,
}

impl Default for InfoMsgOptions {
    fn default() -> Self {
        Self {
            header: String::new(),
            text: String::new(),
            close_ms: 0,
            color: COL_BACKCOLOR,
            forget: false,
            parent: None,
        }
    }
}

/// Font size of a message and the size of its text (`_STRINGSIZE`).
fn text_layout(text: &str) -> (f32, (i32, i32)) {
    // Short texts are larger.
    let (size, weight) = if text.encode_utf16().count() < 24 {
        (18.0, 600)
    } else {
        (12.0, 200)
    };
    let area = string_size(text, size, weight, "Bookman Old Style", 384);
    (size, area)
}

/// Frame and header line; returns where the text starts.
fn frame(table: &mut Table, header: &str, (width, height): (i32, i32)) -> i32 {
    if header.is_empty() {
        table.frame(width, height);
        return 20;
    }
    table.window_frame(width, height);
    let rect = Rect::new(16, 4, width - 16, 36);
    let label = table.text(Kind::Label, "", header, rect, bookman(20.0, 600));
    (label.fg, label.bg) = (COL_YELLOW as i32, -2);
    56
}

fn create(
    table: Table,
    function: (&'static str, u32),
    size: (i32, i32),
    y: i32,
    parent: Option<HWND>,
    resources: &Resources,
    lang: Lang,
) -> Result<NativeForm, String> {
    let mut window = popup(function.0, function.1, size, true);
    window.exstyle |= WS_EX_TOPMOST;
    let origin = editor_origin();
    let options = CreateOptions {
        position: Some((origin.0 + (1600 - size.0) / 2, origin.1 + y)),
        owner: parent.filter(|&parent| !parent.is_null() && unsafe { IsWindow(parent) } != 0),
        hidden: true,
        ..CreateOptions::default()
    };
    NativeForm::create(&window, table.leak(), &[], resources, lang, options)
}

/// The window of `SHOWINFOMSG`.
pub struct InfoMsg {
    pub form: NativeForm,
    pub text: String,
    pub color: u32,
    pub opened: Instant,
    pub close_ms: Option<u32>,
    forget: bool,
    closed: bool,
}

impl InfoMsg {
    pub fn open(options: &InfoMsgOptions, resources: &Resources) -> Result<Self, String> {
        let text = match options.text.as_str() {
            "" => "Something went wrong",
            text => text,
        };
        let (font, area) = text_layout(text);
        let waits = options.close_ms == 0 && !options.forget;
        let width = (area.0 + 32).max(400);
        let full_height = area.1 + if waits { 140 } else { 80 };
        let height = full_height - if options.header.is_empty() { 40 } else { 0 };

        let mut table = Table::new("SHOWINFOMSG", 55416);
        let y = frame(&mut table, &options.header, (width, height));
        for (offset, color, background) in [(2, options.color as i32, -3), (0, 0, -2)] {
            let rect = Rect::new(16 + offset, y + offset, width - 32, area.1);
            let label = table.text(Kind::Label, "", text, rect, bookman(font, 400));
            label.style_value = 1;
            (label.fg, label.bg) = (color, background);
        }
        if waits {
            let rect = Rect::new(width / 2 - 40, height - 40, 80, 24);
            let ok = table.button_tip("$_CANCEL", "OK", rect, bookman(11.0, 700));
            ok.bg = options.color as i32;
        }
        let form = create(
            table,
            ("SHOWINFOMSG", 55416),
            (width, height),
            (692 - full_height) / 2,
            options.parent,
            resources,
            Lang::English,
        )?;
        form.show();
        Ok(Self {
            form,
            text: text.to_owned(),
            color: options.color,
            opened: Instant::now(),
            close_ms: (options.close_ms > 0).then_some(options.close_ms),
            forget: options.forget,
            closed: false,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    pub fn is_visible(&self) -> bool {
        !self.closed && self.form.is_visible()
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// It has an OK button.
    pub fn is_modal(&self) -> bool {
        self.close_ms.is_none() && !self.forget
    }

    /// Close the window when its time is over; returns whether it is closed.
    pub fn tick_at(&mut self, now: Instant) -> bool {
        let over = |ms: u32| now.duration_since(self.opened) >= Duration::from_millis(ms.into());
        if self.close_ms.is_some_and(over) {
            self.close();
        }
        self.closed
    }

    pub fn tick(&mut self) -> bool {
        self.tick_at(Instant::now())
    }

    pub fn close(&mut self) {
        self.form.hide();
        self.closed = true;
    }
}

impl ToolDialog for InfoMsg {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        let closes = match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } => {
                window == self.form.hwnd as isize
            }
            _ if !self.is_modal() => false,
            UiEvent::ContextMenu { window, .. } => window == self.form.hwnd as isize,
            UiEvent::Key { vk, .. } => vk == 0x1B,
            UiEvent::Command { id, code: 0, .. } => {
                self.form.var_by_control_id(id) == Some("$_CANCEL")
            }
            _ => false,
        };
        if closes {
            self.close();
        }
        closes
    }
}

/// `SHOWINFOMSG` as in the original: returns when the message is gone.
pub fn run_info_msg(parent: HWND, options: &InfoMsgOptions, resources: &Resources) {
    match InfoMsg::open(options, resources) {
        Ok(message) if message.is_modal() => {
            run_blocking(message, parent, ModalDesaturation::block(parent));
        }
        Ok(mut message) => {
            let _blocked = ModalDesaturation::block(parent);
            while !message.tick() && pump_messages(10) {
                drain_events();
            }
        }
        Err(error) => eprintln!("warning: SHOWINFOMSG: {error}"),
    }
}

/// Arguments of `YESNO`.
#[derive(Debug, Clone, Copy, Default)]
pub struct YesNoOptions<'a> {
    pub header: &'a str,
    pub text: &'a str,
    /// Also show a button "Cancel" (`$MODE = 0`).
    pub cancel: bool,
    /// Close with [`YesNoResult::Cancel`] after this time; 0 waits.
    pub close_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YesNoResult {
    Cancel,
    Yes,
    No,
}

struct Question {
    form: NativeForm,
    answer: YesNoResult,
}

impl Question {
    fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &YesNoOptions<'_>,
    ) -> Result<Self, String> {
        const WIDTH: i32 = 400;
        let text = match options.text {
            "" => "This is a question",
            text => text,
        };
        let (font, area) = text_layout(text);
        let full_height = area.1 + 140;
        let height = full_height - if options.header.is_empty() { 40 } else { 0 };
        let mut table = Table::new("YESNO", 55523);
        let y = frame(&mut table, options.header, (WIDTH, height));
        let rect = Rect::new(8, y, WIDTH - 16, area.1);
        let label = table.text(Kind::Label, "", text, rect, bookman(font, 400));
        label.style_value = 1;
        (label.fg, label.bg) = (0, -2);
        let buttons = [
            (
                "$_YES",
                "Yes",
                COL_GREEN,
                if options.cancel { 40 } else { 80 },
            ),
            (
                "$_NO",
                "No",
                COL_RED,
                if options.cancel { 160 } else { 240 },
            ),
            ("$_CANCEL", "Cancel", COL_YELLOW, 280),
        ];
        let shown = match (options.close_ms, options.cancel) {
            (0, true) => 3,
            (0, false) => 2,
            _ => 0,
        };
        for (var, caption, color, x) in buttons.into_iter().take(shown) {
            let rect = Rect::new(x, height - 40, 80, 24);
            table.button_tip(var, caption, rect, bookman(11.0, 700)).bg = color as i32;
        }
        let form = create(
            table,
            ("YESNO", 55523),
            (WIDTH, height),
            (692 - full_height) / 2,
            Some(parent),
            resources,
            lang,
        )?;
        Ok(Self {
            form,
            answer: YesNoResult::Cancel,
        })
    }
}

impl ToolDialog for Question {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        self.answer = match event {
            UiEvent::Close { window } if window == self.form.hwnd as isize => YesNoResult::Cancel,
            UiEvent::ContextMenu { .. } => YesNoResult::Cancel,
            // Esc, Enter, Y, J and N
            UiEvent::Key { vk: 0x1B, .. } => YesNoResult::Cancel,
            UiEvent::Key {
                vk: 0x0D | 0x59 | 0x4A,
                ..
            } => YesNoResult::Yes,
            UiEvent::Key { vk: 0x4E, .. } => YesNoResult::No,
            UiEvent::Command { id, code: 0, .. } => match self.form.var_by_control_id(id) {
                Some("$_YES") => YesNoResult::Yes,
                Some("$_NO") => YesNoResult::No,
                Some("$_CANCEL") => YesNoResult::Cancel,
                _ => return false,
            },
            _ => return false,
        };
        true
    }
}

pub fn yes_no(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &YesNoOptions<'_>,
) -> YesNoResult {
    let blocked = ModalDesaturation::block(parent);
    match Question::open(parent, lang, resources, options) {
        Ok(question) if options.close_ms == 0 => run_blocking(question, parent, blocked).answer,
        Ok(question) => {
            question.form.show();
            let end = Instant::now() + Duration::from_millis(options.close_ms.into());
            while Instant::now() < end && pump_messages(10) {
                drain_events();
            }
            YesNoResult::Cancel
        }
        Err(error) => {
            eprintln!("warning: YESNO: {error}");
            YesNoResult::Cancel
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ptr::null_mut;

    use super::*;
    use crate::test_drive::{Drive, ESCAPE};

    fn size(form: &NativeForm) -> (i32, i32) {
        use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::GetWindowRect};
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetWindowRect(form.hwnd, &mut rect) };
        (rect.right - rect.left, rect.bottom - rect.top)
    }

    #[test]
    fn a_message_waits_only_when_it_has_a_button() {
        let open = |close_ms, forget| {
            let options = InfoMsgOptions {
                text: "Success.".to_owned(),
                color: COL_GREEN,
                close_ms,
                forget,
                ..InfoMsgOptions::default()
            };
            InfoMsg::open(&options, &Resources::default()).expect("message")
        };
        let mut waits = open(0, false);
        assert!(waits.form.hwnd_by_var("$_CANCEL").is_some());
        assert!(!waits.tick_at(waits.opened + Duration::from_secs(60)));
        assert!(waits.press(ESCAPE) && waits.right_click() && waits.close_window());
        assert!(waits.click_on("$_CANCEL"));
        assert!(!waits.is_visible());

        let mut timed = open(800, false);
        assert!(timed.form.hwnd_by_var("$_CANCEL").is_none());
        assert_eq!(size(&timed.form).1, size(&waits.form).1 - 60);
        assert!(!timed.press(ESCAPE) && !timed.right_click());
        assert!(!timed.tick_at(timed.opened + Duration::from_millis(799)));
        assert!(timed.tick_at(timed.opened + Duration::from_millis(800)));

        let mut stays = open(0, true);
        assert!(stays.form.hwnd_by_var("$_CANCEL").is_none());
        assert!(!stays.tick_at(stays.opened + Duration::from_secs(60)));
    }

    #[test]
    fn a_question_is_answered() {
        let options = YesNoOptions {
            text: "Delete?",
            ..YesNoOptions::default()
        };
        let mut question =
            Question::open(null_mut(), Lang::German, &Resources::default(), &options)
                .expect("question");
        assert_eq!(question.form.text("$_YES"), "Ja");
        assert!(question.form.hwnd_by_var("$_CANCEL").is_none());
        for (vk, answer) in [
            (0x1B, YesNoResult::Cancel),
            (0x0D, YesNoResult::Yes),
            (0x59, YesNoResult::Yes),
            (0x4A, YesNoResult::Yes),
            (0x4E, YesNoResult::No),
        ] {
            assert!(question.press(vk));
            assert_eq!(question.answer, answer);
        }
        assert!(question.click_on("$_YES"));
        assert_eq!(question.answer, YesNoResult::Yes);
        assert!(question.right_click());
        assert_eq!(question.answer, YesNoResult::Cancel);
        let options = YesNoOptions {
            cancel: true,
            ..options
        };
        let mut question =
            Question::open(null_mut(), Lang::English, &Resources::default(), &options)
                .expect("question");
        for (var, answer) in [
            ("$_YES", YesNoResult::Yes),
            ("$_NO", YesNoResult::No),
            ("$_CANCEL", YesNoResult::Cancel),
        ] {
            assert!(question.click_on(var));
            assert_eq!(question.answer, answer);
        }
    }
}
