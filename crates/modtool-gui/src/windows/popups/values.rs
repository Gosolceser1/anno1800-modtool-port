//! Windows to type something in: `GETUSERVALUE` (70586), `GETUSERVALUES`
//! (55786) and `GET2VAL` (54408).

use std::cell::RefCell;

use modtool_features::translation::{CleanStringMode, clean_string};
use windows_sys::Win32::Foundation::HWND;

use crate::program::resources::Resources;
use crate::ui::control_table::{Table, bookman, popup};
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{COL_YELLOW, ControlSpec, Kind, Lang, Rect};
use crate::ui::native::{CreateOptions, NativeForm, UiEvent};
use crate::ui::tool_dialog::{ToolDialog, run_blocking};

const INPUTS: [&str; 2] = ["$INPUT1", "$INPUT2"];

thread_local! {
    /// `$LASTUSERINPUT`
    static LAST: RefCell<String> = const { RefCell::new(String::new()) };
}

/// What the user typed last; the default of the next question without one.
pub fn last_user_input() -> String {
    LAST.with_borrow(Clone::clone)
}

struct Entry {
    form: NativeForm,
    /// `None`: there is no way to cancel.
    can_cancel: bool,
    /// Turn what was typed into the result; `None` keeps the window open.
    accept: fn(Vec<String>, bool) -> Option<Vec<String>>,
    clean: bool,
    inputs: usize,
    result: Option<Vec<String>>,
}

impl ToolDialog for Entry {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Close { window } if window == self.form.hwnd as isize => self.can_cancel,
            UiEvent::Key { vk: 0x1B, .. } => self.can_cancel,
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

impl Entry {
    fn accept(&mut self) -> bool {
        let typed = INPUTS[..self.inputs]
            .iter()
            .map(|input| self.form.text(input))
            .collect();
        self.result = (self.accept)(typed, self.clean);
        if let Some(first) = self.result.as_ref().and_then(|values| values.first())
            && self.can_cancel
        {
            LAST.set(first.clone());
        }
        self.result.is_some()
    }

    fn run(self, parent: HWND) -> Option<Vec<String>> {
        self.form.focus_and_select(INPUTS[0]);
        run_blocking(self, parent, ModalDesaturation::block(parent)).result
    }
}

fn cleaned(values: Vec<String>, clean: bool) -> Vec<String> {
    let clean_value = |value: String| match clean {
        true => clean_string(&value, CleanStringMode::Lower),
        false => value,
    };
    values.into_iter().map(clean_value).collect()
}

/// The first value may not be empty.
fn needs_first(values: Vec<String>, clean: bool) -> Option<Vec<String>> {
    Some(cleaned(values, clean)).filter(|values| !values[0].is_empty())
}

fn form(
    (function, line): (&'static str, u32),
    size: (i32, i32),
    controls: &'static [ControlSpec],
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> Result<NativeForm, String> {
    let options = CreateOptions {
        owner: (!parent.is_null()).then_some(parent),
        hidden: true,
        owner_offset: Some(((1600 - size.0) / 2, (692 - size.1) / 2)),
        ..CreateOptions::default()
    };
    let window = popup(function, line, size, true);
    NativeForm::create(&window, controls, &[], resources, lang, options)
}

/// OK and Cancel; Enter presses OK.
fn buttons(table: &mut Table, ok: Rect, cancel: Rect) {
    table
        .button_tip("$_OK", "OK", ok, bookman(10.0, 400))
        .style_value = 1;
    table.button_tip("$_NO", "Cancel", cancel, bookman(10.0, 400));
}

fn default_text(default: &str) -> String {
    match default {
        "" => last_user_input(),
        default => default.to_owned(),
    }
}

fn warn<T>(result: Result<T, String>) -> Option<T> {
    result
        .map_err(|error| eprintln!("warning: input window: {error}"))
        .ok()
}

/// One value; `None` when cancelled. `clean` runs `CLEANSTRING`.
pub fn ask_value(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    info: &str,
    default: &str,
    clean: bool,
    centred: bool,
) -> Option<String> {
    let entry = value_window(parent, lang, resources, &[(info, default)], &[], centred);
    let entry = Entry {
        clean,
        accept: needs_first,
        ..warn(entry)?
    };
    entry.run(parent)?.pop()
}

/// Two values next to each other; the second is chosen from `list`.
pub fn ask_value_with_list(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    values: [(&str, &str); 2],
    list: &[String],
) -> Option<(String, String)> {
    let entry = value_window(parent, lang, resources, &values, list, false);
    let mut values = warn(entry)?.run(parent)?;
    let second = values.pop()?;
    Some((values.pop()?, second))
}

/// The window of `GETUSERVALUE`.
fn value_window(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    values: &[(&str, &str)],
    list: &[String],
    centred: bool,
) -> Result<Entry, String> {
    const SIZE: (i32, i32) = (300, 110);
    let font = bookman(10.0, 400);
    let width = (SIZE.0 - 16) / values.len() as i32;
    let mut table = Table::new("GETUSERVALUE", 70586);
    table.frame(SIZE.0, SIZE.1);
    for (index, (info, default)) in values.iter().enumerate() {
        let x = 8 + index as i32 * width;
        let info = crate::ui::form::translate(lang, info);
        table.heading("", &info, Rect::new(x, 16, width, 24), font);
        let rect = Rect::new(x, 36, width, 24);
        if index == 1 {
            let combo = table.text(Kind::Combo, INPUTS[index], "", rect, font);
            // $CBS_DROPDOWNLIST
            combo.style_value = 3;
        } else {
            let text = default_text(default);
            let input = table.text(Kind::Input, INPUTS[index], &text, rect, font);
            input.style_value = if centred { 1 } else { -1 };
        }
    }
    let x = (SIZE.0 - 68) / 3;
    let ok = Rect::new(x, 70, 68, 24);
    buttons(&mut table, ok, Rect::new(2 * x, 70, 68, 24));
    let form = form(
        ("GETUSERVALUE", 70586),
        SIZE,
        table.leak(),
        parent,
        lang,
        resources,
    )?;
    if let Some((_, default)) = values.get(1) {
        let mut items = vec![(*default).to_owned()];
        items.extend(list.iter().filter(|item| !item.is_empty()).cloned());
        let mut seen = Vec::new();
        items.retain(|item| {
            let new = !seen.contains(item);
            seen.push(item.clone());
            new
        });
        form.combo_set_items(INPUTS[1], &items, Some(0));
    }
    Ok(Entry {
        form,
        can_cancel: true,
        accept: |values, _| Some(values),
        clean: false,
        inputs: values.len(),
        result: None,
    })
}

/// A name and a description (`GETUSERVALUES`).
pub fn ask_name_and_description(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    info: &str,
    (name, description): (&str, &str),
    clean: bool,
) -> Option<(String, String)> {
    const SIZE: (i32, i32) = (300, 210);
    let font = bookman(10.0, 400);
    let mut table = Table::new("GETUSERVALUES", 55786);
    table.frame(SIZE.0, SIZE.1);
    let info = crate::ui::form::translate(lang, info);
    table.heading("", &info, Rect::new(8, 12, 284, 24), font);
    let name = default_text(name);
    table.text(
        Kind::Input,
        INPUTS[0],
        &name,
        Rect::new(8, 32, 284, 24),
        font,
    );
    let label = crate::ui::form::translate(lang, "Description");
    table.heading("", &label, Rect::new(8, 70, 284, 24), font);
    let rect = Rect::new(8, 90, 284, 70);
    // $ES_MULTILINE
    table
        .text(Kind::Edit, INPUTS[1], description, rect, font)
        .style_value = 4;
    let ok = Rect::new(20, 170, 68, 20);
    buttons(&mut table, ok, Rect::new(212, 170, 68, 20));
    let form = form(
        ("GETUSERVALUES", 55786),
        SIZE,
        table.leak(),
        parent,
        lang,
        resources,
    );
    let entry = Entry {
        form: warn(form)?,
        can_cancel: true,
        accept: needs_first,
        clean,
        inputs: 2,
        result: None,
    };
    let mut values = entry.run(parent)?;
    let description = values.pop()?;
    Some((values.pop()?, description))
}

/// The size of a model that is not known (`GET2VAL`): width and height. It
/// cannot be cancelled.
pub fn ask_model_size(parent: HWND, lang: Lang, resources: &Resources) -> Option<(String, String)> {
    const SIZE: (i32, i32) = (220, 200);
    let font = bookman(10.0, 400);
    let mut table = Table::new("GET2VAL", 54408);
    table.window_frame(SIZE.0, SIZE.1);
    let title = Rect::new(16, 4, SIZE.0 - 108, 36);
    let title = table.add(Kind::Label, "", "Model", title, bookman(20.0, 800));
    (title.fg, title.bg) = (COL_YELLOW as i32, -2);
    let text = |key: &str| crate::ui::form::translate(lang, key);
    let rect = Rect::new(16, 48, 186, 24);
    let unknown = text("Unknown model size");
    table.heading("", &unknown, rect, bookman(12.0, 800)).fg = 128;
    table.heading("", &text("Please enter:"), Rect::new(16, 72, 186, 24), font);
    for (input, label, x) in [(INPUTS[0], "Width", 16), (INPUTS[1], "Height", 126)] {
        let label = table.heading("", &text(label), Rect::new(x, 100, 60, 21), font);
        // $SS_CENTERIMAGE
        label.style_value |= 0x200;
        let input = table.text(Kind::Input, input, "3", Rect::new(x, 118, 60, 21), font);
        input.style_value = 1;
    }
    table
        .button_tip("$_OK", "OK", Rect::new(72, 160, 80, 24), font)
        .style_value = 1;
    let form = form(
        ("GET2VAL", 54408),
        SIZE,
        table.leak(),
        parent,
        lang,
        resources,
    );
    let entry = Entry {
        form: warn(form)?,
        can_cancel: false,
        accept: |values, _| Some(values),
        clean: false,
        inputs: 2,
        result: None,
    };
    let mut values = entry.run(parent)?;
    let height = values.pop()?;
    Some((values.pop()?, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_drive::{Drive, ENTER, ESCAPE, then, then_click, then_press};

    #[test]
    fn a_value_is_cleaned_and_remembered() {
        LAST.set(String::new());
        let resources = Resources::default();
        let open = |values: &[(&str, &str)], list: &[String]| {
            let parent = std::ptr::null_mut();
            value_window(parent, Lang::English, &resources, values, list, false).expect("window")
        };
        let mut entry = Entry {
            clean: true,
            accept: needs_first,
            ..open(&[("Name", "")], &[])
        };
        assert!(!entry.press(ENTER), "an empty value is not accepted");
        entry.form.set_text(INPUTS[0], "My Mod");
        assert!(entry.click_on("$_NO") && entry.press(ESCAPE) && entry.close_window());
        assert_eq!(entry.result, None);
        assert!(entry.click_on("$_OK"));
        let cleaned = clean_string("My Mod", CleanStringMode::Lower);
        assert_eq!(entry.result, Some(vec![cleaned.clone()]));
        assert_eq!(open(&[("Name", "")], &[]).form.text(INPUTS[0]), cleaned);

        let list = ["", "Text", "Number"].map(str::to_owned);
        let mut entry = open(&[("Name", "a"), ("Type", "Number")], &list);
        assert!(entry.accept());
        assert_eq!(entry.result, Some(vec!["a".into(), "Number".into()]));
    }

    #[test]
    fn a_name_with_a_description_and_a_model_size() {
        let resources = Resources::default();
        let parent = std::ptr::null_mut();
        let ask = || {
            let texts = ("Mill", "Old");
            ask_name_and_description(parent, Lang::English, &resources, "Name", texts, false)
        };
        then(|form| {
            assert_eq!(form.text(INPUTS[1]), "Old");
            form.set_text(INPUTS[1], "New");
            None
        });
        then_click("$_OK");
        assert_eq!(ask(), Some(("Mill".to_owned(), "New".to_owned())));
        then_click("$_NO");
        assert_eq!(ask(), None);
        then_press(ESCAPE);
        assert_eq!(ask(), None);

        then_press(ESCAPE);
        then(|form| {
            form.set_text(INPUTS[1], "5");
            None
        });
        then_click("$_OK");
        let size = ask_model_size(parent, Lang::English, &resources);
        assert_eq!(
            size,
            Some(("3".to_owned(), "5".to_owned())),
            "Esc does nothing"
        );
    }
}
