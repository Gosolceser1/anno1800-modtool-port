//! Lists to choose from: `QUICKCHOICE` (45681) and `QUICKFROMDICT` (45428).

use windows_sys::Win32::Foundation::HWND;

use crate::data::packaging::MOD_GUID_BASE;
use crate::editors::object_icon::IconContext;
use crate::ui::control_table::{Table, bookman, popup};
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{COL_BACKCOLOR, COL_MODCOLOR, ControlSpec, FontSpec, Kind, Rect};
use crate::ui::native::{CreateOptions, NativeForm, UiEvent};
use crate::ui::tool_dialog::{NM_CLICK, NM_DBLCLK, ToolDialog, run_blocking};

const LIST: &str = "$QPICKLIST2";
/// From this number on any count of ticked rows is accepted.
const ANY: i32 = 1000;

/// What a row shows about its object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rows {
    /// Name and GUID; objects of mods have their own colour.
    Names,
    /// Like `Names` with `$SINGLE = 1`: the names take the whole width
    /// (45756-45758).
    Single,
    /// `QUICKCHOICE` with `$SHOWREGIONS = 1`: "name (region)", each once.
    Regions,
    /// `QUICKFROMDICT` with `$SHOWREGIONS = 0`: name and GUID.
    Plain,
    /// `QUICKFROMDICT` with `$SHOWREGIONS = 2`: also template and region.
    Templates,
}

#[derive(Debug, Clone, Copy)]
pub struct Choice<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    /// GUIDs, or texts that are shown as they are.
    pub entries: &'a [String],
    /// How many rows must be ticked; any from 1000 on. 0 only shows the list.
    pub numsel: i32,
    pub checkboxes: bool,
    pub size: (i32, i32),
    pub sort: bool,
    pub rows: Rows,
    /// Opened by pressing a label: letting go of the button is the first click.
    pub pressed: bool,
}

impl<'a> Choice<'a> {
    pub fn new(entries: &'a [String]) -> Self {
        Self {
            title: "",
            subtitle: "",
            entries,
            numsel: 1,
            checkboxes: false,
            size: (400, 300),
            sort: true,
            rows: Rows::Names,
            pressed: false,
        }
    }
}

/// Show the list; `None` when cancelled or when nothing was chosen.
pub fn choose(parent: HWND, context: &IconContext<'_>, choice: &Choice<'_>) -> Option<Vec<String>> {
    match ChoiceWindow::open(parent, context, choice) {
        Ok(window) => {
            // Without DESATURATEGUI_ON the editor keeps its colours.
            let blocked = ModalDesaturation::block(parent);
            let chosen = run_blocking(window, parent, blocked).chosen;
            Some(chosen).filter(|chosen| !chosen.is_empty())
        }
        Err(error) => {
            crate::ui::native::message_box(parent, &error, "ModTool", 0x10);
            None
        }
    }
}

fn controls(choice: &Choice<'_>) -> &'static [ControlSpec] {
    let (width, height) = choice.size;
    let mut table = Table::new("QUICKCHOICE", 45681);
    table.frame(width, height);
    let rect = Rect::new(16, 8, width - 32, 24);
    let title = table.heading("$QTITLE0", choice.title, rect, bookman(12.0, 800));
    (title.fg, title.bg) = (4_219_008, -2);
    let rect = Rect::new(16, 28, width - 32, 16);
    let title = table.heading("$QTITLE1", choice.subtitle, rect, bookman(10.0, 800));
    (title.fg, title.bg) = (0, -2);
    let columns = match choice.rows {
        Rows::Templates => "Name|GUID|Template|Region",
        _ => "Name|GUID",
    };
    let list = table.add(
        Kind::ListView,
        LIST,
        columns,
        Rect::new(16, 56, width - 32, height - 108),
        FontSpec::new(9.0, 400, "Segoe UI"),
    );
    // LVS_REPORT, LVS_SHOWSELALWAYS and LVS_SORTASCENDING
    list.style_value = if choice.sort { 0x19 } else { 0x9 };
    list.bg = COL_BACKCOLOR as i32;
    let font = bookman(10.0, 200);
    let y = height - 40;
    if only_shows(choice) {
        // The original has a second button "Close" outside of the window.
        table.button_tip(
            "$CANCEL",
            "OK",
            Rect::new((width - 64) / 2, y, 64, 24),
            font,
        );
    } else {
        let rect = Rect::new((width - 160) / 2, y, 64, 24);
        let ok = table.button_tip("$OK", "OK", rect, font);
        ok.style_value = 1;
        ok.enabled = false;
        table.button_tip(
            "$CANCEL",
            "Cancel",
            Rect::new(width / 2 + 16, y, 64, 24),
            font,
        );
    }
    table.leak()
}

fn only_shows(choice: &Choice<'_>) -> bool {
    let from_dict = matches!(choice.rows, Rows::Plain | Rows::Templates);
    choice.numsel == 0 || choice.numsel < 0 && !from_dict
}

struct ChoiceWindow {
    form: NativeForm,
    numsel: i32,
    checkboxes: bool,
    /// `QUICKCHOICE` enables "OK" with the first click into the window.
    clicked: bool,
    only_shows: bool,
    chosen: Vec<String>,
}

impl ChoiceWindow {
    fn open(parent: HWND, context: &IconContext<'_>, choice: &Choice<'_>) -> Result<Self, String> {
        let (width, height) = choice.size;
        let options = CreateOptions {
            owner: (!parent.is_null()).then_some(parent),
            hidden: true,
            owner_offset: Some(((1600 - width) / 2, (692 - height) / 2)),
            ..CreateOptions::default()
        };
        let form = NativeForm::create(
            &popup("QUICKCHOICE", 45681, choice.size, false),
            controls(choice),
            &[],
            context.resources,
            context.lang,
            options,
        )?;
        if choice.checkboxes {
            form.listview_enable_checkboxes(LIST);
        }
        let inner = width - 32;
        let columns = match choice.rows {
            Rows::Templates => vec![inner / 3, inner * 2 / 9, inner * 2 / 9, inner * 2 / 9],
            Rows::Single => vec![inner, 80],
            _ => vec![inner - 80, 80],
        };
        for (column, width) in columns.into_iter().enumerate() {
            form.listview_set_column_width(LIST, column, width);
        }
        fill(&form, context, choice);
        form.set_focus_var(LIST);
        Ok(Self {
            form,
            numsel: choice.numsel,
            checkboxes: choice.checkboxes,
            clicked: choice.pressed || matches!(choice.rows, Rows::Plain | Rows::Templates),
            only_shows: only_shows(choice),
            chosen: Vec::new(),
        })
    }

    /// The ticked rows, or the selected ones without boxes to tick.
    fn marked(&self) -> Vec<String> {
        let rows = if self.checkboxes {
            (0..self.form.listview_count(LIST))
                .filter(|&row| self.form.listview_is_checked(LIST, row))
                .collect()
        } else {
            self.form.listview_selected_rows(LIST)
        };
        rows.into_iter()
            .map(|row| self.form.listview_cell(LIST, row, 1))
            .collect()
    }

    fn can_accept(&self) -> bool {
        self.clicked
            && (!self.checkboxes || self.numsel >= ANY || self.marked().len() as i32 == self.numsel)
    }

    fn accept(&mut self) -> bool {
        if self.only_shows {
            return true;
        }
        if !self.can_accept() {
            return false;
        }
        self.chosen = self.marked();
        true
    }
}

fn fill(form: &NativeForm, context: &IconContext<'_>, choice: &Choice<'_>) {
    let mut shown: Vec<String> = Vec::new();
    for entry in choice.entries.iter().filter(|entry| !entry.is_empty()) {
        let name = context.texts.text_for_id(entry);
        let cells = match choice.rows {
            Rows::Names | Rows::Single | Rows::Plain => vec![name, entry.clone()],
            Rows::Regions => {
                let name = format!("{name} ({})", context.mod_regions_of(entry).join(";"));
                if shown.contains(&name) {
                    continue;
                }
                shown.push(name.clone());
                vec![name, entry.clone()]
            }
            Rows::Templates => {
                let (template, region) =
                    (context.shown_template(entry), context.shown_regions(entry));
                vec![name, entry.clone(), template, region]
            }
        };
        form.listview_add_row(LIST, &cells);
    }
    if matches!(choice.rows, Rows::Plain | Rows::Templates) {
        return;
    }
    for row in 0..form.listview_count(LIST) {
        let guid = modtool_core::autoit::autoit_int(&form.listview_cell(LIST, row, 1));
        if guid >= i64::from(MOD_GUID_BASE) {
            form.listview_set_row_color(LIST, row, COL_MODCOLOR);
        }
    }
}

impl ToolDialog for ChoiceWindow {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            // A right click cancels, too.
            UiEvent::Close { .. } | UiEvent::ContextMenu { .. } => true,
            UiEvent::Key { vk: 0x1B, .. } => true,
            UiEvent::Key { vk: 0x0D, .. } => self.accept(),
            UiEvent::MouseUp { .. } => {
                self.clicked = true;
                false
            }
            UiEvent::Notify { id, code, .. } => {
                let on_list = self.form.var_by_control_id(id) == Some(LIST);
                self.clicked |= on_list && matches!(code, NM_CLICK | NM_DBLCLK);
                on_list && code == NM_DBLCLK && !self.checkboxes && self.accept()
            }
            UiEvent::Command { id, code: 0, .. } => match self.form.var_by_control_id(id) {
                Some("$OK") => self.accept(),
                Some("$CANCEL") => true,
                _ => false,
            },
            _ => false,
        }
    }

    fn idle(&mut self) {
        if !self.only_shows {
            self.form.set_enabled_var("$OK", self.can_accept());
        }
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_LBUTTONUP};

    use super::*;
    use crate::data::texts::GameTexts;
    use crate::program::resources::Resources;
    use crate::test_drive::{Drive, ENTER, ESCAPE};
    use crate::ui::form::Lang;

    fn with_window(choice: &Choice<'_>, test: impl FnOnce(&mut ChoiceWindow)) {
        let texts = GameTexts::default();
        for (id, text) in [("1", "Wood"), ("2", "Fish"), ("1400000001", "New")] {
            texts.insert(id, text);
        }
        let context = IconContext {
            loaded: None,
            resources: &Resources::default(),
            texts: &texts,
            lang: Lang::English,
        };
        let window = ChoiceWindow::open(std::ptr::null_mut(), &context, choice);
        test(&mut window.expect("window"));
    }

    fn entries() -> Vec<String> {
        ["1", "2", "1400000001"].map(str::to_owned).to_vec()
    }

    #[test]
    fn letting_go_of_a_pressed_label_enables_ok() {
        let entries = entries();
        let choice = Choice {
            pressed: true,
            ..Choice::new(&entries)
        };
        with_window(&choice, |window| {
            window.idle();
            assert!(window.form.is_enabled_var("$OK"));
        });
    }

    #[test]
    fn a_selected_row_is_returned() {
        let entries = entries();
        with_window(&Choice::new(&entries), |window| {
            let names: Vec<String> = (0..3)
                .map(|row| window.form.listview_cell(LIST, row, 0))
                .collect();
            assert_eq!(names, ["Fish", "New", "Wood"]);
            let color = |row| window.form.listview_row_color(LIST, row);
            assert_eq!(color(1), Some(COL_MODCOLOR));
            assert_ne!(color(0), Some(COL_MODCOLOR));
            window.form.listview_select(LIST, 2);
            window.idle();
            assert!(!window.form.is_enabled_var("$OK") && !window.press(ENTER));
            assert!(!window.click_row(LIST, 2));
            window.idle();
            assert!(window.click_on("$OK"));
            assert_eq!(window.chosen, ["1"]);
            assert!(window.double_click(LIST, 0));
            assert_eq!(window.chosen, ["2"]);
            window.form.listview_select(LIST, 1);
            assert!(window.press(ENTER));
            assert_eq!(window.chosen, ["1400000001"]);
        });
        with_window(&Choice::new(&entries), |window| {
            assert!(window.click_on("$CANCEL") && window.press(ESCAPE));
            assert!(window.right_click() && window.close_window());
            assert!(window.chosen.is_empty());
        });
    }

    #[test]
    fn the_right_number_of_rows_must_be_ticked() {
        let entries = entries();
        let choice = Choice {
            numsel: 2,
            checkboxes: true,
            sort: false,
            ..Choice::new(&entries)
        };
        with_window(&choice, |window| {
            window.form.listview_set_checked(LIST, 0, true);
            window.click_row(LIST, 0);
            window.idle();
            assert!(!window.form.is_enabled_var("$OK"));
            assert!(!window.press(ENTER) && !window.double_click(LIST, 0));
            window.form.listview_set_checked(LIST, 2, true);
            window.idle();
            assert!(window.click_on("$OK"));
            assert_eq!(window.chosen, ["1", "1400000001"]);
        });
    }

    #[test]
    fn a_click_beside_the_list_enables_ok() {
        let entries = entries();
        let choice = Choice {
            numsel: ANY,
            checkboxes: true,
            ..Choice::new(&entries)
        };
        with_window(&choice, |window| {
            unsafe { SendMessageW(window.form.hwnd, WM_LBUTTONUP, 0, 0) };
            let events = crate::ui::native::drain_events();
            for event in events {
                assert!(!window.handle_event(event));
            }
            window.idle();
            assert!(window.click_on("$OK") && window.chosen.is_empty());
        });
    }

    /// "Influence Cost Type" (66804): the names take the whole width.
    #[test]
    fn a_list_of_names_only_uses_the_whole_width() {
        let entries = entries();
        for (rows, width) in [(Rows::Single, 168), (Rows::Names, 88)] {
            let choice = Choice {
                rows,
                size: (200, 500),
                ..Choice::new(&entries)
            };
            with_window(&choice, |window| {
                assert_eq!(window.form.listview_column_width(LIST, 0), width);
                assert_eq!(window.form.listview_column_width(LIST, 1), 80);
            });
        }
    }

    #[test]
    fn a_list_to_look_at_has_one_button() {
        let entries = entries();
        for (rows, numsel, single) in [
            (Rows::Names, -1, true),
            (Rows::Plain, 0, true),
            (Rows::Templates, -1, false),
        ] {
            let choice = Choice {
                numsel,
                rows,
                ..Choice::new(&entries)
            };
            with_window(&choice, |window| {
                window.idle();
                assert_eq!(window.form.hwnd_by_var("$OK").is_none(), single);
                assert_ne!(window.form.is_enabled_var("$OK"), single);
                assert!(window.click_on("$CANCEL") && window.press(ESCAPE));
                assert!(window.chosen.is_empty());
            });
        }
    }
}
