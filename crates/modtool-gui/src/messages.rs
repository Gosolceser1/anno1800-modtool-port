//! Messages and questions of one window: `SHOWINFOMSG` (55416), `SHOWINFO`
//! (55405), `YESNO` (55523), `GETUSERVALUE` (70586), `GETUSERVALUES` (55786)
//! and `QUICKCHOICE` (45681).

use std::collections::VecDeque;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
};

use crate::dialogs::{
    GetUserValueOptions, GetUserValuesOptions, YesNoOptions, get_user_value, get_user_values,
    run_info_msg, yes_no,
};
use crate::editor_tools::{Tools};
use crate::popups::{Choice, Rows};
use crate::form::{COL_RED, Lang, translate};
use crate::infomsg_ui::{InfoMsgOptions, InfoOverlay};
use crate::native::test_popup_ms;
use crate::resources::Resources;

pub struct Messages {
    resources: Resources,
    lang: Lang,
    /// Record only, show nothing (automated runs).
    silent: bool,
    overlay: InfoOverlay,
    history: Vec<String>,
    answers: VecDeque<Option<String>>,
}

impl Messages {
    pub fn new(resources: &Resources, lang: Lang, silent: bool) -> Self {
        Self {
            resources: resources.clone(),
            lang,
            silent,
            overlay: InfoOverlay::new(),
            history: Vec::new(),
            answers: VecDeque::new(),
        }
    }

    pub fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
    }

    /// Everything shown or asked so far, newest last.
    pub fn history(&self) -> &[String] {
        &self.history
    }

    pub fn last(&self) -> Option<&str> {
        self.history.last().map(String::as_str)
    }

    /// Answer the next question or prompt without showing it (tests): `Some`
    /// means Yes or the entered text, `None` means No or Cancel.
    pub fn answer(&mut self, value: Option<&str>) {
        self.answers.push_back(value.map(str::to_owned));
    }

    fn record(&mut self, text: &str) -> String {
        self.overlay.hide();
        let text = translate(self.lang, text);
        self.history.push(text.clone());
        text
    }

    /// Show a message that stays until the next one or [`Self::hide`].
    pub fn busy(&mut self, owner: HWND, text: &str, color: u32) {
        let options = InfoMsgOptions {
            text: self.record(text),
            color,
            forget: true,
            parent: Some(owner),
            ..InfoMsgOptions::default()
        };
        if self.silent
            || !self
                .overlay
                .show(&options, &self.resources)
                .unwrap_or(false)
        {
            return;
        }
        // Paint it now: the work that follows does not handle messages.
        if let Some(message) = self.overlay.current() {
            unsafe {
                RedrawWindow(
                    message.hwnd(),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
                );
            }
        }
    }

    pub fn hide(&mut self) {
        self.overlay.hide();
    }

    /// Show a message for `ms` milliseconds; 0 waits for its OK button.
    pub fn info(&mut self, owner: HWND, text: &str, ms: u32, color: u32) {
        let text = self.record(text);
        if self.silent {
            return;
        }
        let close_ms = match test_popup_ms() {
            Some(limit) if ms == 0 => limit,
            Some(limit) => ms.min(limit),
            None => ms,
        };
        let options = InfoMsgOptions {
            text,
            color,
            close_ms,
            parent: Some(owner),
            ..InfoMsgOptions::default()
        };
        run_info_msg(owner, &options, &self.resources);
    }

    pub fn error(&mut self, owner: HWND, text: &str) {
        self.info(owner, text, 0, COL_RED);
    }

    pub fn ask(&mut self, owner: HWND, header: &str, text: &str) -> bool {
        let text = self.record(text);
        if let Some(answer) = self.answers.pop_front() {
            return answer.is_some();
        }
        if self.silent {
            return true;
        }
        let options = YesNoOptions {
            header: &translate(self.lang, header),
            text: &text,
            close: test_popup_ms().unwrap_or(0) as i32,
            ..YesNoOptions::default()
        };
        yes_no(owner, self.lang, &self.resources, &options).is_yes()
    }

    /// `None` when cancelled or left empty. `clean` runs `CLEANSTRING`.
    pub fn prompt(
        &mut self,
        owner: HWND,
        info: &str,
        default: &str,
        clean: bool,
    ) -> Option<String> {
        self.record(info);
        let value = if let Some(answer) = self.answers.pop_front() {
            answer
        } else if self.silent {
            None
        } else {
            let options = GetUserValueOptions {
                info,
                default,
                clean,
                ..GetUserValueOptions::default()
            };
            get_user_value(owner, self.lang, &self.resources, &options)
                .and_then(|result| result.into_values().into_iter().next())
        };
        value.filter(|value| !value.is_empty())
    }

    /// Ask for a name and a description. A queued answer is `name|description`.
    pub fn prompt_two(
        &mut self,
        owner: HWND,
        info: &str,
        default: &str,
    ) -> Option<(String, String)> {
        self.record(info);
        let values = if let Some(answer) = self.answers.pop_front() {
            answer.map(|answer| match answer.split_once('|') {
                Some((name, description)) => (name.to_owned(), description.to_owned()),
                None => (answer, String::new()),
            })
        } else if self.silent {
            None
        } else {
            let options = GetUserValuesOptions {
                text: info,
                default_name: default,
                clean: false,
                ..GetUserValuesOptions::default()
            };
            get_user_values(owner, self.lang, &self.resources, &options)
        };
        values.filter(|(name, _)| !name.is_empty())
    }

    /// Let the user choose one of `entries`.
    pub(crate) fn choose(
        &mut self,
        tools: &Tools<'_>,
        title: &str,
        subtitle: &str,
        entries: &[String],
    ) -> Option<String> {
        self.record(title);
        if let Some(answer) = self.answers.pop_front() {
            return answer;
        }
        if self.silent {
            return None;
        }
        tools
            .choose(&Choice {
                title: &translate(self.lang, title),
                subtitle: &translate(self.lang, subtitle),
                entries,
                numsel: 1,
                checkboxes: false,
                size: (400, 300),
                sort: true,
                rows: Rows::Names,
            })?
            .into_iter()
            .next()
    }
}
