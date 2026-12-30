//! Using a window like a person does, for tests.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::ui::native::{NativeForm, UiEvent};
use crate::ui::tool_dialog::{EN_CHANGE, NM_CLICK, NM_DBLCLK, ToolDialog};

pub(crate) const ENTER: u32 = 0x0D;
pub(crate) const ESCAPE: u32 = 0x1B;
pub(crate) const TAB: u32 = 0x09;

type Step = Box<dyn FnOnce(&NativeForm) -> Option<UiEvent>>;

thread_local! {
    static STEPS: RefCell<VecDeque<Step>> = RefCell::default();
}

/// Do something in the next window that waits for the user. Every step is for
/// one round of its messages, so a step can open a window for the next one.
pub(crate) fn then(step: impl FnOnce(&NativeForm) -> Option<UiEvent> + 'static) {
    STEPS.with_borrow_mut(|steps| steps.push_back(Box::new(step)));
}

pub(crate) fn then_click(var: &'static str) {
    then(move |form| Some(click(form, var)));
}

pub(crate) fn then_press(vk: u32) {
    then(move |form| Some(key(form, vk, false)));
}

/// Double click rows of the next QUICKLOAD or QUICKCHOICE window.
pub(crate) fn then_choose(list: &'static str, row: usize) {
    then(move |form| {
        form.listview_select(list, row);
        Some(list_event(form, list, NM_DBLCLK))
    });
}

/// Called by the loop of a waiting window, open since `opened`.
pub(crate) fn next_step(form: &NativeForm, opened: Instant) -> Option<UiEvent> {
    let Some(step) = STEPS.with_borrow_mut(VecDeque::pop_front) else {
        let waits = opened.elapsed() > Duration::from_secs(30);
        assert!(!waits, "a window waits for the user");
        return None;
    };
    step(form)
}

/// The help opens at `chapter`, some time after the click.
pub(crate) fn help_shows(chapter: &str) {
    let start = Instant::now();
    let shown = || crate::windows::help::address().is_some_and(|page| page.ends_with(chapter));
    while !shown() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            crate::windows::help::address()
        );
        crate::ui::native::pump_messages(10);
    }
    crate::windows::help::close();
}

pub(crate) fn click(form: &NativeForm, var: &str) -> UiEvent {
    assert!(form.is_enabled_var(var), "{var} is disabled");
    command(form, var, 0)
}

fn command(form: &NativeForm, var: &str, code: u16) -> UiEvent {
    UiEvent::Command {
        window: form.hwnd as isize,
        id: form
            .control_id_for_var(var)
            .unwrap_or_else(|| panic!("no {var}")),
        code,
    }
}

fn list_event(form: &NativeForm, list: &str, code: u32) -> UiEvent {
    UiEvent::Notify {
        window: form.hwnd as isize,
        id: form.control_id_for_var(list).expect("list"),
        code,
    }
}

fn key(form: &NativeForm, vk: u32, ctrl: bool) -> UiEvent {
    let window = form.hwnd as isize;
    UiEvent::Key { vk, ctrl, window }
}

/// The same for a window that a test holds. `true` when it is finished.
pub(crate) trait Drive: ToolDialog {
    fn click_on(&mut self, var: &str) -> bool {
        let event = click(self.form(), var);
        self.handle_event(event)
    }

    fn press(&mut self, vk: u32) -> bool {
        let event = key(self.form(), vk, false);
        self.handle_event(event)
    }

    fn press_ctrl(&mut self, letter: u8) -> bool {
        let event = key(self.form(), letter.into(), true);
        self.handle_event(event)
    }

    fn changed(&mut self, var: &str, code: u16) -> bool {
        let event = command(self.form(), var, code);
        self.handle_event(event)
    }

    fn type_in(&mut self, var: &str, text: &str) {
        self.form().set_text(var, text);
        assert!(!self.changed(var, EN_CHANGE));
    }

    fn list_event(&mut self, var: &str, code: u32) -> bool {
        let event = list_event(self.form(), var, code);
        self.handle_event(event)
    }

    fn click_row(&mut self, list: &str, row: usize) -> bool {
        self.form().listview_select(list, row);
        self.list_event(list, NM_CLICK)
    }

    fn double_click(&mut self, list: &str, row: usize) -> bool {
        self.form().listview_select(list, row);
        self.list_event(list, NM_DBLCLK)
    }

    fn right_click(&mut self) -> bool {
        let window = self.form().hwnd as isize;
        let target = window;
        self.handle_event(UiEvent::ContextMenu { window, target })
    }

    fn close_window(&mut self) -> bool {
        let window = self.form().hwnd as isize;
        self.handle_event(UiEvent::Close { window })
    }
}

impl<D: ToolDialog> Drive for D {}
