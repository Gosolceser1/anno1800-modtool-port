//! `FILEDLG` (45616): choose a file of one folder or type a new name.

use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;

use crate::program::resources::Resources;
use crate::ui::control_table::{Table, bookman, popup};
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{COL_BACKCOLOR, COL_GREEN, COL_RED, COL_YELLOW, Kind, Lang, Rect, translate};
use crate::ui::native::{CreateOptions, NativeForm, UiEvent};
use crate::ui::tool_dialog::{NM_CLICK, NM_DBLCLK, ToolDialog, run_blocking, selected_names};

const INPUT: &str = "$INPUT";
const LIST: &str = "$LIST";

struct FileWindow {
    form: NativeForm,
    folder: PathBuf,
    /// Without the dot.
    extension: &'static str,
    chosen: Option<PathBuf>,
}

/// `title` is translated. The original's `$MUST_EXIST` has no effect.
pub fn choose_file(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    title: &str,
    folder: &Path,
    extension: &'static str,
) -> Option<PathBuf> {
    match FileWindow::open(parent, lang, resources, title, folder, extension) {
        Ok(window) => run_blocking(window, parent, ModalDesaturation::block(parent)).chosen,
        Err(error) => {
            eprintln!("warning: FILEDLG: {error}");
            None
        }
    }
}

impl FileWindow {
    fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        title: &str,
        folder: &Path,
        extension: &'static str,
    ) -> Result<Self, String> {
        const SIZE: (i32, i32) = (400, 350);
        const WIDTH: i32 = SIZE.0 - 32;
        let background = COL_BACKCOLOR as i32;
        let mut table = Table::new("FILEDLG", 45616);
        table.frame(SIZE.0, SIZE.1);
        let title = translate(lang, title);
        let rect = Rect::new(16, 16, WIDTH, 24);
        table
            .text(Kind::Label, "", &title, rect, bookman(12.0, 800))
            .bg = background;
        let font = bookman(11.0, 200);
        let rect = Rect::new(16, 44, WIDTH, 24);
        table.text(Kind::Input, INPUT, "", rect, font).bg = background;
        let rect = Rect::new(16, 72, WIDTH, SIZE.1 - 128);
        let list = table.text(Kind::ListView, LIST, "", rect, font);
        // $LVS_LIST
        (list.bg, list.style_value) = (background, 3);
        for (var, caption, x, color) in [
            ("$BT_OK", "OK", 16, COL_GREEN),
            ("$BT_DELETE", "Delete", 160, COL_YELLOW),
            ("$BT_CANCEL", "Cancel", SIZE.0 - 96, COL_RED),
        ] {
            let rect = Rect::new(x, SIZE.1 - 40, 80, 24);
            table.button(var, caption, rect, font).bg = color as i32;
        }
        let options = CreateOptions {
            owner: (!parent.is_null()).then_some(parent),
            hidden: true,
            owner_offset: Some(((1600 - SIZE.0) / 2, (692 - SIZE.1) / 2)),
            ..CreateOptions::default()
        };
        let window = popup("FILEDLG", 45616, SIZE, false);
        let form = NativeForm::create(&window, table.leak(), &[], resources, lang, options)?;
        let window = Self {
            form,
            folder: folder.to_owned(),
            extension,
            chosen: None,
        };
        window.fill();
        Ok(window)
    }

    /// `REFRESHWORKSPACES` (45609)
    fn fill(&self) {
        self.form.listview_clear(LIST);
        let mut names: Vec<String> = std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                let extension = path.extension().and_then(|extension| extension.to_str());
                path.is_file()
                    && extension.is_some_and(|found| found.eq_ignore_ascii_case(self.extension))
            })
            .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
            .collect();
        names.sort_by_cached_key(|name| modtool_core::files::windows_order_key(name));
        for name in names {
            self.form.listview_add_row(LIST, &[name]);
        }
    }

    fn selected(&self) -> Option<String> {
        selected_names(&self.form, LIST).into_iter().next()
    }

    fn accept(&mut self, name: &str) -> bool {
        if name.is_empty() {
            return false;
        }
        self.chosen = Some(self.folder.join(name));
        true
    }

    fn delete(&self) {
        let Some(name) = self.selected() else {
            return;
        };
        if let Err(error) = std::fs::remove_file(self.folder.join(&name)) {
            eprintln!("warning: {name}: {error}");
        }
        self.fill();
    }
}

impl ToolDialog for FileWindow {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Close { .. } | UiEvent::Key { vk: 0x1B, .. } => true,
            UiEvent::Notify { id, code, .. } if self.form.var_by_control_id(id) == Some(LIST) => {
                let Some(name) = self.selected() else {
                    return false;
                };
                if code == NM_CLICK {
                    self.form.set_text(INPUT, &name);
                }
                code == NM_DBLCLK && self.accept(&name)
            }
            UiEvent::Command { id, code: 0, .. } => match self.form.var_by_control_id(id) {
                Some("$BT_OK") => {
                    let name = self.form.text(INPUT);
                    self.accept(&name)
                }
                Some("$BT_DELETE") => {
                    self.delete();
                    false
                }
                Some("$BT_CANCEL") => true,
                _ => false,
            },
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_drive::{Drive, ESCAPE};

    #[test]
    fn file_dialog_lists_files_in_windows_order() {
        let dir = tempfile::tempdir().expect("tempdir");
        let names = [
            "-m.wsp", "1.wsp", "a.wsp", "B1.wsp", "b10.wsp", "b9.wsp", "k.wsp", "_u.wsp",
        ];
        for name in names {
            std::fs::write(dir.path().join(name), "").expect("write");
        }
        let window = FileWindow::open(
            std::ptr::null_mut(),
            Lang::English,
            &Resources::default(),
            "Save workspace",
            dir.path(),
            "wsp",
        )
        .expect("window");
        let rows: Vec<String> = (0..window.form.listview_count(LIST))
            .map(|row| window.form.listview_cell(LIST, row, 0))
            .collect();
        assert_eq!(rows, names);
    }

    #[test]
    fn a_file_is_chosen_typed_or_deleted() {
        let dir = tempfile::tempdir().expect("tempdir");
        for name in ["b.wsp", "A.WSP", "other.txt"] {
            std::fs::write(dir.path().join(name), "").expect("write");
        }
        let mut window = FileWindow::open(
            std::ptr::null_mut(),
            Lang::English,
            &Resources::default(),
            "Save workspace",
            dir.path(),
            "wsp",
        )
        .expect("window");
        let rows = |window: &FileWindow| -> Vec<String> {
            (0..window.form.listview_count(LIST))
                .map(|row| window.form.listview_cell(LIST, row, 0))
                .collect()
        };
        assert_eq!(rows(&window), ["A.WSP", "b.wsp"]);
        assert!(!window.click_on("$BT_OK"), "no name");
        assert!(!window.click_row(LIST, 1));
        assert_eq!(window.form.text(INPUT), "b.wsp");
        assert!(window.double_click(LIST, 1));
        assert_eq!(window.chosen.take(), Some(dir.path().join("b.wsp")));
        assert!(!window.click_on("$BT_DELETE"));
        assert_eq!(rows(&window), ["A.WSP"]);
        window.type_in(INPUT, "new.wsp");
        assert!(window.click_on("$BT_CANCEL") && window.press(ESCAPE));
        assert_eq!(window.chosen, None);
        assert!(window.click_on("$BT_OK"));
        assert_eq!(window.chosen, Some(dir.path().join("new.wsp")));
    }
}
