//! Choose an object with a percentage (`GETOBJECTPERCENT` 55646) or an object
//! and its replacement (`GETOBJECTREPLACE` 55712).

use windows_sys::Win32::Foundation::HWND;

use crate::editors::object_icon::IconContext;
use crate::ui::control_table::{Table, bookman, popup};
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{Kind, Rect, translate};
use crate::ui::native::{CreateOptions, NativeForm, UiEvent};
use crate::ui::tool_dialog::{ToolDialog, run_blocking};
use crate::windows::quickload::{QuickRequest, quick_load};

const BUTTONS: [&str; 2] = ["$DOBJECT1", "$DOBJECT2"];
const PERCENT: &str = "$DPERCENT";

struct ObjectWindow<'a> {
    form: NativeForm,
    context: IconContext<'a>,
    filter: &'a str,
    guids: [String; 2],
    accepted: bool,
}

/// An object and a number, shown with "%" when `percent_sign`.
pub fn ask_object_percent(
    parent: HWND,
    context: &IconContext<'_>,
    filter: &str,
    (object, percent): (&str, &str),
    percent_sign: bool,
) -> Option<(String, String)> {
    const SIZE: (i32, i32) = (296, 140);
    let font = bookman(10.0, 400);
    let mut table = Table::new("GETOBJECTPERCENT", 55646);
    table.frame(SIZE.0, SIZE.1);
    let rect = Rect::new(16, 12, SIZE.0 - 32, 24);
    table.add(Kind::Label, "", "Pick an object", rect, bookman(12.0, 600));
    let rect = Rect::new(210, 48, if percent_sign { 40 } else { 64 }, 24);
    table
        .text(Kind::Input, PERCENT, percent, rect, font)
        .style_value = 1;
    if percent_sign {
        table.text(Kind::Label, "", "%", Rect::new(250, 48, 24, 24), font);
    }
    let window = ObjectWindow::open(parent, context, filter, table, SIZE, &[object])?;
    window.form.focus_and_select(PERCENT);
    let window = window.run(parent);
    let percent = window.form.text(PERCENT);
    let [object, _] = window.guids;
    (window.accepted && !object.is_empty()).then_some((object, percent))
}

/// An object and what replaces it.
pub fn ask_object_replace(
    parent: HWND,
    context: &IconContext<'_>,
    filter: &str,
    (source, target): (&str, &str),
) -> Option<(String, String)> {
    const SIZE: (i32, i32) = (416, 148);
    let mut table = Table::new("GETOBJECTREPLACE", 55712);
    table.frame(SIZE.0, SIZE.1);
    for (text, x) in [("Replace", 16), ("with", 210)] {
        let rect = Rect::new(x, 20, 190, 24);
        table.add(Kind::Label, "", text, rect, bookman(12.0, 600));
    }
    let objects = [source, target];
    let window = ObjectWindow::open(parent, context, filter, table, SIZE, &objects)?.run(parent);
    let [source, target] = window.guids;
    (window.accepted && !source.is_empty()).then_some((source, target))
}

impl<'a> ObjectWindow<'a> {
    /// Add a button for each object, OK and Cancel, and create the window.
    fn open(
        parent: HWND,
        context: &IconContext<'a>,
        filter: &'a str,
        mut table: Table,
        size: (i32, i32),
        objects: &[&str],
    ) -> Option<Self> {
        let font = bookman(10.0, 400);
        let mut guids = <[String; 2]>::default();
        for (index, guid) in objects.iter().enumerate() {
            let text = match *guid {
                "" => translate(context.lang, "- Select -"),
                guid => context.texts.text_for_id(guid),
            };
            let rect = Rect::new(16 + 194 * index as i32, 48, 190, 24);
            table.text(Kind::Button, BUTTONS[index], &text, rect, font);
            guids[index] = (*guid).to_owned();
        }
        let (middle, y) = (size.0 / 2, size.1 - 40);
        table
            .button_tip("$_OK", "OK", Rect::new(middle - 100, y, 80, 24), font)
            .style_value = 1;
        table.button_tip("$_NO", "Cancel", Rect::new(middle + 20, y, 80, 24), font);
        let options = CreateOptions {
            owner: (!parent.is_null()).then_some(parent),
            hidden: true,
            owner_offset: Some(((1600 - size.0) / 2, (692 - size.1) / 2)),
            ..CreateOptions::default()
        };
        let window = popup("GETOBJECTPERCENT", 55646, size, true);
        let (resources, lang) = (context.resources, context.lang);
        let form = NativeForm::create(&window, table.leak(), &[], resources, lang, options)
            .map_err(|error| eprintln!("warning: object window: {error}"))
            .ok()?;
        Some(Self {
            form,
            context: *context,
            filter,
            guids,
            accepted: false,
        })
    }

    fn run(self, parent: HWND) -> Self {
        let blocked = ModalDesaturation::fixed(parent, self.context.resources, -50, -10);
        run_blocking(self, parent, blocked)
    }

    fn choose_object(&mut self, index: usize) {
        let request = QuickRequest::new(self.filter, 1);
        if let Some(guid) = quick_load(self.form.hwnd, &self.context, &request).pop() {
            let name = self.context.texts.text_for_id(&guid);
            self.form.set_text(BUTTONS[index], &name);
            self.guids[index] = guid;
        }
    }
}

impl ToolDialog for ObjectWindow<'_> {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Close { .. } | UiEvent::Key { vk: 0x1B, .. } => true,
            UiEvent::Key { vk: 0x0D, .. } => {
                self.accepted = true;
                true
            }
            UiEvent::Command { id, code: 0, .. } => {
                let var = self.form.var_by_control_id(id).unwrap_or_default();
                self.accepted = var == "$_OK";
                if let Some(index) = BUTTONS.iter().position(|button| *button == var) {
                    self.choose_object(index);
                }
                self.accepted || var == "$_NO"
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::texts::GameTexts;
    use crate::program::resources::Resources;
    use crate::test_drive::{ENTER, ESCAPE, then, then_choose, then_click, then_press};
    use crate::ui::form::Lang;

    #[test]
    fn objects_are_chosen_in_the_picker() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = dir.path().join("_pProductsRaw");
        std::fs::create_dir_all(&folder).expect("folder");
        std::fs::write(folder.join("xml.list"), "1 [Fish].xml\r\n2 [Wood].xml\r\n").expect("list");
        let texts = GameTexts::default();
        for (id, text) in [("1", "Fish"), ("2", "Wood")] {
            texts.insert(id, text);
        }
        let mut resources = Resources::default();
        resources.workspace_root = Some(dir.path().to_path_buf());
        resources.editor_files = Some(dir.path().to_path_buf());
        let context = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let pick = |row| then_choose("$QPICKLIST1", row);
        let parent = std::ptr::null_mut();
        let filter = "_pProductsRaw";

        then_click("$DOBJECT1");
        pick(1);
        then(|form| {
            assert_eq!(form.text("$DOBJECT1"), "Wood");
            form.set_text(PERCENT, "25");
            None
        });
        then_click("$_OK");
        let chosen = ask_object_percent(parent, &context, filter, ("", "10"), true);
        assert_eq!(chosen, Some(("2".to_owned(), "25".to_owned())));
        then_press(ENTER);
        let chosen = ask_object_percent(parent, &context, filter, ("", "10"), false);
        assert_eq!(chosen, None, "an object is needed");

        then_click("$DOBJECT2");
        pick(0);
        then_press(ENTER);
        let chosen = ask_object_replace(parent, &context, filter, ("2", ""));
        assert_eq!(chosen, Some(("2".to_owned(), "1".to_owned())));
        for cancel in [|| then_click("$_NO"), || then_press(ESCAPE)] {
            cancel();
            let chosen = ask_object_replace(parent, &context, filter, ("2", "1"));
            assert_eq!(chosen, None);
        }
    }
}
