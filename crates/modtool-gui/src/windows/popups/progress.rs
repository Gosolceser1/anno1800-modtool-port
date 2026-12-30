//! Progress windows: `_PROGRESSON` (63160) and `_PROGRESSONSTART` (63187).

use std::sync::mpsc;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, GetDC, ReleaseDC,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, SetForegroundWindow, WS_EX_TOPMOST};

use crate::program::resources::Resources;
use crate::ui::form::{COL_BACKCOLOR, Lang};
use crate::ui::native::{CreateOptions, NativeForm, editor_origin, rgb_to_colorref};

/// The done part of the bar.
const FILL: u32 = 0x0073_9458;
const TEXTS: [&str; 2] = ["$PROGMAINTEXT", "$PROGSUBTEXT"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressKind {
    /// With two lines of text, above all windows.
    Main,
    /// Only a bar.
    Start,
}

#[derive(Debug, Clone)]
pub struct ProgressOptions {
    pub kind: ProgressKind,
    pub main_text: String,
    pub sub_text: String,
    /// Blocked while the window is open.
    pub parent: Option<HWND>,
    /// Without one the middle of the editor.
    pub position: Option<(i32, i32)>,
}

impl ProgressOptions {
    pub fn main(main_text: impl Into<String>, sub_text: impl Into<String>) -> Self {
        Self {
            kind: ProgressKind::Main,
            main_text: main_text.into(),
            sub_text: sub_text.into(),
            parent: None,
            position: None,
        }
    }

    pub fn start() -> Self {
        Self {
            kind: ProgressKind::Start,
            ..Self::main("", "")
        }
    }
}

/// Run `work` on another thread, so the windows stay alive, and pass the newest
/// status it sends to `show`.
pub(crate) fn run_with_status<S: Send, T: Send>(
    work: impl FnOnce(mpsc::Sender<S>) -> T + Send,
    mut show: impl FnMut(S),
) -> T {
    let (sender, status) = mpsc::channel();
    std::thread::scope(|scope| {
        let worker = scope.spawn(move || work(sender));
        while !worker.is_finished() {
            crate::ui::native::pump_messages(20);
            crate::ui::native::drain_events();
            if let Some(newest) = status.try_iter().last() {
                show(newest);
            }
        }
        worker
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// An open progress window; it closes when it is dropped.
pub struct ProgressOverlay {
    pub form: NativeForm,
    pub kind: ProgressKind,
    pub percent: i32,
    texts: [String; 2],
    /// The parent that is blocked.
    parent: Option<HWND>,
}

impl ProgressOverlay {
    pub fn open(options: &ProgressOptions, resources: &Resources) -> Result<Self, String> {
        let id = match options.kind {
            ProgressKind::Main => "F38",
            ProgressKind::Start => "F39",
        };
        let table = crate::tables::form(id).ok_or("progress window")?;
        let mut window = table.window;
        window.color_key = 0x00FF_00FF;
        window.background = COL_BACKCOLOR;
        if options.kind == ProgressKind::Main {
            window.exstyle |= WS_EX_TOPMOST;
        }
        let origin = editor_origin();
        let middle = (
            origin.0 + (1600 - window.width) / 2,
            origin.1 + (692 - window.height) / 2 - 46,
        );
        let parent = options
            .parent
            .filter(|&parent| !parent.is_null() && unsafe { IsWindow(parent) } != 0);
        let create = CreateOptions {
            position: Some(options.position.unwrap_or(middle)),
            owner: parent,
            hidden: true,
            ..CreateOptions::default()
        };
        let form = NativeForm::create(
            &window,
            table.controls,
            &[],
            resources,
            Lang::English,
            create,
        )?;
        let mut progress = Self {
            form,
            kind: options.kind,
            percent: 0,
            texts: Default::default(),
            parent,
        };
        progress.set_texts([&options.main_text, &options.sub_text]);
        progress.form.show();
        if let Some(parent) = parent {
            unsafe { EnableWindow(parent, 0) };
        }
        Ok(progress)
    }

    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    /// The two lines of text.
    pub fn texts(&self) -> &[String; 2] {
        &self.texts
    }

    /// An empty text keeps the old one.
    fn set_texts(&mut self, texts: [&str; 2]) {
        if self.kind == ProgressKind::Start {
            return;
        }
        for (index, text) in texts.into_iter().enumerate() {
            if !text.is_empty() && text != self.texts[index] {
                text.clone_into(&mut self.texts[index]);
                self.form.set_text(TEXTS[index], text);
                self.form.update_tip(TEXTS[index], text);
            }
        }
    }

    /// `_PROGRESSSET` (63217)
    pub fn set_progress(&mut self, percent: i32, main_text: &str, sub_text: &str) {
        self.set_texts([main_text, sub_text]);
        self.set_percent(percent);
    }

    /// `_PROGRESSSETSTART` (63207)
    pub fn set_percent(&mut self, percent: i32) {
        self.percent = percent.clamp(0, 100);
        let (x, y, width, height) = match self.kind {
            ProgressKind::Main => (13, 60, 434, 12),
            ProgressKind::Start => (1, 1, 428, 6),
        };
        let done = self.percent * width / 100;
        let Some(picture) = self.form.hwnd_by_var("$HPIC") else {
            return;
        };
        unsafe {
            let context = GetDC(picture);
            for (from, to, color) in [(0, done, FILL), (done, width, COL_BACKCOLOR)] {
                let area = RECT {
                    left: x + from,
                    top: y,
                    right: x + to,
                    bottom: y + height,
                };
                let brush = CreateSolidBrush(rgb_to_colorref(color));
                FillRect(context, &area, brush);
                DeleteObject(brush);
            }
            ReleaseDC(picture, context);
        }
    }
}

/// `_PROGRESSOFF` (63237)
impl Drop for ProgressOverlay {
    fn drop(&mut self) {
        self.form.hide();
        if let Some(parent) = self
            .parent
            .filter(|&parent| unsafe { IsWindow(parent) } != 0)
        {
            unsafe {
                EnableWindow(parent, 1);
                SetForegroundWindow(parent);
            }
        }
    }
}
