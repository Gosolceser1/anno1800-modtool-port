//! The window of `QUICKLOAD` (46485-46962) and `ENDQUICKLOAD` (46963-46972).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use modtool_features::modmanager::{mod_delete, mod_find};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::{
    EM_SETSEL, LVM_ENSUREVISIBLE, LVM_GETCOUNTPERPAGE, LVM_GETTOPINDEX, LVM_SETVIEW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_SETREDRAW};

use super::controls::{
    DELETE, DELETE_WITH_MOD, EDITORS, FOLDERS, HEIGHT, LIST, SEARCH, VIEWER, WIDTH, controls,
};
use super::lists::{Lists, RESULT_FOLDER, Row, button_texts, contains, find_assets, folders_of};
use super::preview::{self, Strip};
use super::{EDITOR_FILTERS, QuickRequest, memory, remember};
use crate::editors::object_icon::{DEFAULT_BACKDROP, IconContext};
use crate::ui::form::{
    COL_BACKCOLOR, COL_GREEN, COL_YELLOW, LAYERED_COLOR_KEY, WindowSpec, translate,
};
use crate::ui::messages::Messages;
use crate::ui::native::{CreateOptions, NativeForm, UiEvent, WaitCursor};
use crate::ui::tool_dialog::{EN_CHANGE, NM_DBLCLK, ToolDialog};

const ICON_SIZE: u32 = 32;
/// Icons loaded per round of messages, so that scrolling stays smooth.
const ICONS_AT_ONCE: usize = 6;
/// The search starts this long after the last letter.
const SEARCH_DELAY: Duration = Duration::from_millis(300);
const SEARCH_RESULTS: &str = "#_gFilter";
const BUTTON_SELECTED: u32 = 8_450_176;
const BUTTON_MODS: u32 = 15_790_208;
const BUTTON_FOLDER: u32 = 16_777_200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Outcome {
    Cancelled,
    Chosen(Vec<String>),
    /// `$BTSEARCH`: go on with `FILTERXML`.
    XmlSearch,
}

pub(super) struct QuickLoad<'a> {
    form: NativeForm,
    lists: Lists<'a>,
    messages: Messages,
    strip: Option<Strip>,
    show_icon: bool,
    all_assets: bool,
    filter: String,
    tag: i32,
    /// `$G_CURCAT`: chosen editor button, from 0.
    category: usize,
    hide_unsupported: bool,
    /// Rows of the list in the order in which they were added.
    rows: Vec<Row>,
    /// `$LASTSEL`; `None` before the first row was shown.
    shown: Option<String>,
    typed: Option<Instant>,
    searched: String,
    /// Images of the list by file, `None` for files that cannot be read.
    images: HashMap<PathBuf, Option<i32>>,
    with_icon: HashSet<usize>,
    pub outcome: Outcome,
}

impl<'a> QuickLoad<'a> {
    pub fn open(
        parent: HWND,
        icons: &IconContext<'a>,
        request: &QuickRequest<'_>,
    ) -> Result<Self, String> {
        let settings = super::settings(icons.resources);
        let editors = request.filter == "*";
        let category = (request.appmode.clamp(1, 6) - 1) as usize;
        let filter = if editors {
            EDITOR_FILTERS[category]
        } else {
            request.filter
        };
        let tag = remember(|memory| {
            let last = memory.last_tags.entry(filter.to_owned());
            let last = *last.or_insert(request.tag);
            let tag = if request.tag >= 0 { last } else { request.tag }.abs();
            memory.tag.get_or_insert(tag);
            tag
        });

        let strip = if settings.item_preview {
            preview::WIDTH
        } else {
            0
        };
        let window = WindowSpec {
            title: "",
            width: WIDTH + strip,
            height: HEIGHT,
            style: 0x8000_0000,
            exstyle: 0x0008_0000,
            color_key: LAYERED_COLOR_KEY,
            background: COL_BACKCOLOR,
            function: "QUICKLOAD",
            source_line: 46521,
        };
        let specs = controls(editors, request.multi, settings.item_preview);
        let options = CreateOptions {
            owner: (!parent.is_null()).then_some(parent),
            hidden: true,
            owner_offset: Some(((1600 - window.width) / 2, (692 - HEIGHT) / 2)),
            ..CreateOptions::default()
        };
        let form = NativeForm::create(
            &window,
            Box::leak(specs.into_boxed_slice()),
            &[],
            icons.resources,
            icons.lang,
            options,
        )?;
        let lists = Lists::new(super::editor_files(icons.resources, filter), *icons);
        let mut dialog = Self {
            strip: settings.item_preview.then(|| Strip::new(&lists)),
            messages: Messages::new(icons.resources, icons.lang, false),
            form,
            lists,
            show_icon: request.show_icon,
            all_assets: request.all_assets,
            filter: filter.to_owned(),
            tag,
            category,
            hide_unsupported: !request.show_unsupported && super::hide_unsupported(icons.resources),
            rows: Vec::new(),
            shown: None,
            typed: None,
            searched: String::new(),
            images: HashMap::new(),
            with_icon: HashSet::new(),
            outcome: Outcome::Cancelled,
        };
        let form = &dialog.form;
        crate::ui::native::drag_anywhere(form);
        crate::windows::model_viewer::bind_button(form, VIEWER, icons.resources);
        form.set_bk_color_var(EDITORS[category], Some(COL_GREEN));
        icons.control_set_image(form, "$BTSEARCH", "bt_arr_left.png");
        form.listview_enable_icons(LIST, ICON_SIZE);
        dialog.show_search_mode();
        dialog.show_hidden_state();
        dialog.refresh();
        dialog.select_last();
        dialog.show_selected();
        let view = settings.listview_style.max(0) as usize;
        dialog.send(LIST, LVM_SETVIEW, view, 0);
        dialog.form.set_focus_var(SEARCH);
        Ok(dialog)
    }

    fn send(&self, var: &str, message: u32, wparam: usize, lparam: isize) -> isize {
        self.form.hwnd_by_var(var).map_or(0, |hwnd| unsafe {
            SendMessageW(hwnd, message, wparam, lparam)
        })
    }

    fn select_row(&self, row: usize) {
        self.form.listview_select(LIST, row);
        self.send(LIST, LVM_ENSUREVISIBLE, row, 0);
    }

    fn select_last(&self) {
        let last = memory().last_name;
        let row = self.rows.iter().position(|row| row.name == last);
        if !self.rows.is_empty() {
            self.select_row(row.unwrap_or(0));
        }
    }

    fn selected(&self) -> Option<&Row> {
        self.rows.get(self.form.listview_selected(LIST)?)
    }

    fn refresh(&mut self) {
        self.show_folder(&self.filter.clone(), self.tag, "");
    }

    /// `QREFRESHLIST` (46973)
    fn show_folder(&mut self, filter: &str, tag: i32, search: &str) {
        let _cursor = WaitCursor::over(self.form.hwnd);
        self.lists.editor_files = super::editor_files(self.lists.icons.resources, filter);
        let folders = folders_of(&self.lists.editor_files, filter);
        let tag = tag.max(0) as usize;
        let color =
            |index: usize, other: u32| Some(if tag == index { BUTTON_SELECTED } else { other });
        self.form
            .set_bk_color_var(FOLDERS[0], color(0, COL_BACKCOLOR));
        for (index, var) in FOLDERS.into_iter().enumerate().skip(1) {
            let folder = folders.get(index - 1);
            if let Some(folder) = folder {
                let (text, tip) = button_texts(folder, self.lists.icons.lang);
                self.form.set_text(var, &text);
                self.form.update_tip(var, &tip);
                let other = if contains(folder, "MODs") {
                    BUTTON_MODS
                } else {
                    BUTTON_FOLDER
                };
                self.form.set_bk_color_var(var, color(index, other));
            }
            self.form.set_visible_var(var, folder.is_some());
        }

        self.rows = self
            .lists
            .rows(&folders, tag, self.hide_unsupported, search);
        // 47126
        let items = folders.iter().enumerate().any(|(index, folder)| {
            folder.starts_with("_i") && (tag == 0 || tag == index + 1 || tag > folders.len())
        });
        if items {
            self.form.listview_set_column_width(LIST, 2, 0);
        }
        self.fill_list();
    }

    fn fill_list(&mut self) {
        self.send(LIST, WM_SETREDRAW, 0, 0);
        self.form.listview_clear(LIST);
        self.with_icon.clear();
        for (index, row) in self.rows.iter().enumerate() {
            let cells = [&row.name, &row.guid, &row.region, &row.rarity].map(String::clone);
            self.form.listview_add_row(LIST, &cells);
            if let Some(color) = row.color() {
                self.form.listview_set_row_color(LIST, index, color);
            }
        }
        self.send(LIST, WM_SETREDRAW, 1, 0);
        self.form.repaint(LIST);
        let count = super::objects_text(self.rows.len(), self.lists.icons.lang);
        self.form.set_text("$QLCOUNT", &count);
    }

    /// Give the rows on the screen their icons (`UPDATELVICONS` 43104).
    fn load_visible_icons(&mut self) {
        let first = self.send(LIST, LVM_GETTOPINDEX, 0, 0).max(0) as usize;
        let page = self.send(LIST, LVM_GETCOUNTPERPAGE, 0, 0).max(0) as usize;
        let end = (first + page + 1).min(self.rows.len());
        // After a click on a header the rows are shown in another order.
        let list = self.form.hwnd_by_var(LIST);
        let shown = |position| match list {
            Some(list) => crate::ui::list_order::row_at(list, position),
            None => position,
        };
        let missing: Vec<usize> = (first..end)
            .map(shown)
            .filter(|row| *row < self.rows.len() && !self.with_icon.contains(row))
            .take(ICONS_AT_ONCE)
            .collect();
        for row in missing {
            self.with_icon.insert(row);
            let icons = self.lists.icons;
            let Some(file) = icons.icon_file(&self.rows[row].guid) else {
                continue;
            };
            let form = &self.form;
            let image = *self.images.entry(file).or_insert_with_key(|file| {
                let image = icons.blended(Some(file), "icon_empty.bmp", (ICON_SIZE, ICON_SIZE))?;
                form.listview_add_item_icon_rgba(LIST, &image)
            });
            if let Some(image) = image {
                self.form.listview_set_item_icon_index(LIST, row, image);
            }
        }
    }

    /// Icon, delete buttons and preview of the selected row, once it changed.
    fn show_selected(&mut self) {
        let row = self.selected();
        let guid = row.map(|row| row.guid.clone()).unwrap_or_default();
        if self.shown.as_ref() == Some(&guid) {
            return;
        }
        let is_mod = row.is_some_and(Row::is_mod);
        let icons = self.lists.icons;
        let big = "$SELICON";
        if !(self.show_icon && icons.set_pure_png(&self.form, big, &guid, DEFAULT_BACKDROP)) {
            icons.set_res_png(&self.form, big, "back_button48.bmp");
        }
        for (var, on, off) in [
            (DELETE, "bt_delete.bmp", "bt_delete_d.bmp"),
            (DELETE_WITH_MOD, "bt_kill.bmp", "bt_kill_d.bmp"),
        ] {
            let image = if is_mod { on } else { off };
            self.form.set_image(var, icons.resources, image);
        }
        if let Some(strip) = self.strip.as_ref().filter(|_| !guid.is_empty()) {
            strip.show(&self.form, &self.lists, &guid);
            let mode = self.category + 1;
            crate::windows::model_viewer::show_object(icons.resources, icons.texts, &guid, mode);
        }
        self.shown = Some(guid);
    }

    fn show_search_mode(&self) {
        let (text, color) = if memory().global_search {
            ("Global Search", COL_BACKCOLOR)
        } else {
            ("Local Search", COL_GREEN)
        };
        let text = translate(self.lists.icons.lang, text);
        self.form.set_text("$BTSEARCHMODE", &text);
        self.form.set_bk_color_var(SEARCH, Some(color));
    }

    fn show_hidden_state(&self) {
        let color = if self.hide_unsupported {
            COL_YELLOW
        } else {
            COL_BACKCOLOR
        };
        self.form.set_bk_color_var("$QLCOUNT", Some(color));
    }

    /// Search again for the text that is still in the search field.
    fn search_again(&mut self) {
        self.searched.clear();
        self.search();
    }

    fn search(&mut self) {
        self.typed = None;
        let text = self.form.text(SEARCH);
        if text.chars().count() <= 1 || text == self.searched {
            return;
        }
        self.searched.clone_from(&text);
        if memory().global_search {
            let icons = self.lists.icons;
            let results = super::editor_files(icons.resources, RESULT_FOLDER);
            let mut found = find_assets(&self.lists.library(), icons.texts, &text, "");
            super::keep_editable(&mut found, &self.lists, self.all_assets);
            if let Err(error) = super::write_results(&results, icons.texts, &found) {
                let text = format!("{}: {error}", results.display());
                self.messages.error(self.form.hwnd, &text);
            }
            self.show_folder(SEARCH_RESULTS, 0, &text);
            if !self.rows.is_empty() {
                self.form.listview_select(LIST, 0);
            }
        } else {
            self.refresh();
            self.rows.retain(|row| contains(&row.name, &text));
            self.fill_list();
        }
        self.form.set_focus_var(SEARCH);
    }

    fn choose_editor(&mut self, index: usize) {
        let tag = remember(|memory| {
            memory.category_tags[self.category] = self.tag;
            memory.category_tags[index]
        });
        self.form
            .set_bk_color_var(EDITORS[self.category], Some(COL_BACKCOLOR));
        self.form.set_bk_color_var(EDITORS[index], Some(COL_GREEN));
        self.filter = EDITOR_FILTERS[index].to_owned();
        self.category = index;
        self.tag = tag;
        self.refresh();
        self.form.set_focus_var(SEARCH);
        self.search_again();
    }

    fn choose_folder(&mut self, tag: usize) {
        let is_mods = contains(&self.form.text(FOLDERS[tag]), "MODs");
        self.tag = tag as i32;
        remember(|memory| {
            memory.last_tags.insert(self.filter.clone(), self.tag);
            if memory.tag.replace(self.tag) != Some(self.tag) {
                memory.prefer_mods = is_mods;
            }
        });
        self.refresh();
        self.search_again();
        self.form.set_focus_var(SEARCH);
    }

    fn clear_search(&mut self) {
        self.form.set_text(SEARCH, "");
        self.searched.clear();
        self.refresh();
        self.form.set_focus_var(SEARCH);
    }

    fn toggle_viewer(&mut self) {
        let guid = self.shown.clone().unwrap_or_default();
        let IconContext {
            lang,
            resources,
            texts,
            ..
        } = self.lists.icons;
        crate::windows::model_viewer::toggle(lang, resources, texts, &guid, self.category + 1);
        self.refresh();
    }

    /// `$Q_BT_DELETE_SELECTED` and `$Q_BT_DELETE_SELECTED_WITH_MOD` (46852)
    fn delete(&mut self, with_mod: bool) {
        let window = self.form.hwnd;
        let Some(row) = self.selected().filter(|row| row.is_mod()).cloned() else {
            let text = "You cannot delete originals.";
            return self.messages.info(window, text, 0, COL_BACKCOLOR);
        };
        let question = if with_mod {
            "Really delete mod AND folders?"
        } else {
            "Really delete mod from library?"
        };
        if !self.messages.ask(window, "", question) {
            return;
        }
        let selected = self.form.listview_selected(LIST).unwrap_or(0);
        let resources = self.lists.icons.resources;
        let new_mods = crate::program::paths::new_mods_dir(resources);
        let folders = mod_find(&new_mods, &row.guid);
        match mod_delete(&self.lists.library(), None, &row.guid, false) {
            Ok(report) if !report.deleted_editor_files.is_empty() => {
                self.lists.forget_mods();
                self.refresh();
                if !self.rows.is_empty() {
                    self.select_row(selected.min(self.rows.len() - 1));
                }
            }
            Ok(_) => self
                .messages
                .info(window, "No mods found.", 0, COL_BACKCOLOR),
            Err(error) => self.messages.error(window, &error.to_string()),
        }
        if !with_mod {
            return;
        }
        let game_mods = crate::program::paths::game_mods_dir(resources);
        // The original names a folder that stays only in its debug mode, and says
        // "Success." in any case (46885-46888).
        let mut all_gone = true;
        for name in folders {
            for folder in [new_mods.join(&name), game_mods.join(&name)] {
                if folder.is_dir()
                    && let Err(error) = std::fs::remove_dir_all(&folder)
                {
                    all_gone = false;
                    let text = translate(self.lists.icons.lang, "Could not delete: ");
                    let text = format!("{text}\r\n{}\r\n{error}", folder.display());
                    self.messages.error(window, &text);
                }
            }
        }
        if all_gone {
            self.messages.info(window, "Success.", 800, COL_GREEN);
        }
    }

    fn accept(&mut self) -> bool {
        let chosen: Vec<&Row> = self
            .form
            .listview_selected_rows(LIST)
            .into_iter()
            .filter_map(|row| self.rows.get(row))
            .collect();
        let Some(first) = chosen.first() else {
            return false;
        };
        remember(|memory| memory.last_name.clone_from(&first.name));
        self.outcome = Outcome::Chosen(chosen.iter().map(|row| row.guid.clone()).collect());
        true
    }

    fn command(&mut self, var: &str) -> bool {
        match var {
            "$OK" => return self.accept(),
            "$CANCEL" => return true,
            "$BTSEARCH" => {
                self.outcome = Outcome::XmlSearch;
                return true;
            }
            "$BTSEARCHMODE" => {
                remember(|memory| memory.global_search = !memory.global_search);
                self.show_search_mode();
                self.form.set_focus_var(SEARCH);
                self.search_again();
            }
            "$BTCLEAR" => self.clear_search(),
            "$QLCOUNT" => {
                self.hide_unsupported = !self.hide_unsupported;
                remember(|memory| memory.hide_unsupported = Some(self.hide_unsupported));
                self.show_hidden_state();
                self.refresh();
                self.form.set_focus_var(SEARCH);
            }
            VIEWER => self.toggle_viewer(),
            DELETE => self.delete(false),
            DELETE_WITH_MOD => self.delete(true),
            _ => {
                if let Some(index) = EDITORS.iter().position(|editor| *editor == var) {
                    self.choose_editor(index);
                } else if let Some(tag) = FOLDERS.iter().position(|folder| *folder == var) {
                    self.choose_folder(tag);
                }
            }
        }
        false
    }

    /// Shortcuts, also those of `CHECKKEYBOARD` (52160).
    fn key(&mut self, vk: u32, ctrl: bool) -> bool {
        const VK_TAB: u32 = 0x09;
        const VK_RETURN: u32 = 0x0D;
        const VK_ESCAPE: u32 = 0x1B;
        const VK_F1: u32 = 0x70;
        const VK_F7: u32 = 0x76;
        const KEY_F: u32 = b'F' as u32;
        match vk {
            VK_RETURN => return self.accept(),
            VK_ESCAPE if self.form.text(SEARCH).is_empty() => return true,
            VK_ESCAPE => self.clear_search(),
            VK_TAB => self.form.set_focus_var(SEARCH),
            VK_F1..VK_F7 => {
                let index = (vk - VK_F1) as usize;
                if self.filter == EDITOR_FILTERS[self.category] {
                    self.choose_editor(index);
                }
            }
            VK_F7 => self.toggle_viewer(),
            KEY_F if ctrl => {
                self.form.set_focus_var(SEARCH);
                self.send(SEARCH, EM_SETSEL, 0, -1);
            }
            _ => {}
        }
        false
    }
}

impl ToolDialog for QuickLoad<'_> {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Close { .. } => true,
            UiEvent::Key { vk, ctrl, .. } => self.key(vk, ctrl),
            UiEvent::Notify { id, code, .. } => {
                code == NM_DBLCLK && self.form.var_by_control_id(id) == Some(LIST) && self.accept()
            }
            UiEvent::Command { id, code, .. } => match self.form.var_by_control_id(id) {
                Some(SEARCH) => {
                    if code == EN_CHANGE {
                        self.typed = Some(Instant::now());
                    }
                    false
                }
                Some(var) if code == 0 => self.command(var),
                _ => false,
            },
            _ => false,
        }
    }

    fn idle(&mut self) {
        if self
            .typed
            .is_some_and(|typed| typed.elapsed() > SEARCH_DELAY)
        {
            self.search();
        }
        self.show_selected();
        self.load_visible_icons();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::texts::GameTexts;
    use crate::program::resources::Resources;
    use crate::test_drive::{Drive, ENTER, ESCAPE, TAB};
    use crate::ui::form::Lang;

    fn write(folder: &std::path::Path, name: &str, text: &str) {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        std::fs::write(path, text).expect("file");
    }

    /// A picker inside the item editor: "Import" of its XML search offers the
    /// items, not the products.
    #[test]
    fn import_offers_the_lists_of_the_open_editor() {
        let dir = tempfile::tempdir().expect("tempdir");
        let files = dir.path().join("EditorFiles");
        write(&files, "_pProductsBasics/xml.list", "1 [Fish].xml\r\n");
        write(&files, "_iItemsVehicle/xml.list", "7 [Sail].xml\r\n");
        let texts = GameTexts::default();
        texts.insert("1", "Fish");
        texts.insert("7", "Sail");
        let mut resources = Resources::default();
        resources.workspace_root = Some(dir.path().to_path_buf());
        resources.editor_files = Some(files);
        let icons = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let before = super::super::memory().appmode;
        super::super::set_appmode(crate::editors::mouse::ITEM);
        let request = super::super::import_of_the_open_editor();
        super::super::set_appmode(before);
        assert_eq!(request.appmode, 4);
        let mut dialog = QuickLoad::open(std::ptr::null_mut(), &icons, &request).expect("window");
        dialog.click_on(FOLDERS[0]);
        let names: Vec<_> = dialog.rows.iter().map(|row| row.name.clone()).collect();
        assert_eq!(names, ["Sail"]);
    }

    /// After a click on a header the icons go to the rows on the screen.
    #[test]
    fn icons_follow_the_order_on_the_screen() {
        let dir = tempfile::tempdir().expect("tempdir");
        let files = dir.path().join("EditorFiles");
        let list: String = (1..=200)
            .map(|guid| format!("{guid} [A{guid}].xml\r\n"))
            .collect();
        write(&files, "_pProductsBasics/xml.list", &list);
        let texts = GameTexts::default();
        let mut resources = Resources::default();
        resources.workspace_root = Some(dir.path().to_path_buf());
        resources.editor_files = Some(files);
        let icons = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let request = QuickRequest::import(1);
        let mut dialog = QuickLoad::open(std::ptr::null_mut(), &icons, &request).expect("window");
        dialog.click_on(FOLDERS[1]);
        assert_eq!(dialog.rows.len(), 200);
        let list = dialog.form.hwnd_by_var(LIST).expect("list");
        // GUID, largest first: the last row is on top now.
        crate::ui::list_order::header_clicked(list, 1);
        if crate::ui::list_order::row_at(list, 0) == 0 {
            crate::ui::list_order::header_clicked(list, 1);
        }
        let top = crate::ui::list_order::row_at(list, 0);
        assert_ne!(top, 0, "the list is sorted");
        dialog.with_icon.clear();
        dialog.load_visible_icons();
        assert!(dialog.with_icon.contains(&top), "{:?}", dialog.with_icon);
        assert!(!dialog.with_icon.contains(&0), "row 0 is at the bottom");
    }

    #[test]
    fn choosing_folders_searching_and_accepting() {
        let dir = tempfile::tempdir().expect("tempdir");
        let files = dir.path().join("EditorFiles");
        let products = "1 [Fish].xml\r\n2 [Wood].xml\r\n";
        write(&files, "_pProductsBasics/xml.list", products);
        write(&files, "_pProductsMODs/1 [Fish_MOD].xml", "");
        write(&files, "_tAll/1 [Fish_MOD].xml", "");
        write(&files, "_tFarmsAll/xml.list", "");
        write(&files, "_tFarmsModerate/xml.list", "3 [Fishery].xml\r\n");
        let texts = GameTexts::default();
        for (id, text) in [("1", "Fish"), ("2", "Wood"), ("3", "Fishery")] {
            texts.insert(id, text);
        }
        let mut resources = Resources::default();
        resources.workspace_root = Some(dir.path().to_path_buf());
        resources.editor_files = Some(files.clone());
        let icons = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let request = QuickRequest::import(1);
        let mut dialog = QuickLoad::open(std::ptr::null_mut(), &icons, &request).expect("window");
        let names = |dialog: &QuickLoad<'_>| -> Vec<String> {
            dialog.rows.iter().map(|row| row.name.clone()).collect()
        };
        assert_eq!(names(&dialog), ["Fish (MOD)"], "folder 2");
        dialog.click_on(FOLDERS[1]);
        assert_eq!(names(&dialog), ["Fish", "Wood"]);
        assert_eq!(dialog.form.text("$QLCOUNT"), "2 Objects");
        assert!(!memory().prefer_mods);
        dialog.click_on(FOLDERS[2]);
        assert!(memory().prefer_mods);

        dialog.click_on(FOLDERS[1]);
        dialog.click_on("$BTSEARCHMODE");
        dialog.form.set_text(SEARCH, "oo");
        dialog.search();
        assert_eq!(names(&dialog), ["Wood"], "local search");
        assert!(!dialog.press(ESCAPE), "Esc clears the text first");
        assert_eq!(names(&dialog), ["Fish", "Wood"]);
        dialog.click_on("$BTSEARCHMODE");

        dialog.click_on(FOLDERS[2]);
        dialog.select_row(0);
        dialog.messages.answer(Some("yes"));
        dialog.click_on(DELETE);
        assert!(!files.join("_tAll/1 [Fish_MOD].xml").exists());
        assert_eq!(names(&dialog), [""; 0]);

        assert!(!dialog.press(0x71));
        assert_eq!(names(&dialog), ["Fishery"], "F2 shows the farms");
        dialog.select_row(0);
        assert!(dialog.press(ENTER));
        assert_eq!(dialog.outcome, Outcome::Chosen(vec!["3".to_owned()]));
        assert_eq!(memory().last_name, "Fishery");
    }

    #[test]
    fn every_button_and_key_works() {
        let dir = tempfile::tempdir().expect("tempdir");
        let files = dir.path().join("EditorFiles");
        let folders = [
            "_pProductsRaw",
            "_tFarmsModerate",
            "_tFactoriesModerate",
            "_iItemsGuildhouse",
            "_sShipsTrade",
            "_tPublicModerate",
        ];
        for (index, folder) in folders.into_iter().enumerate() {
            let guid = index + 1;
            write(
                &files,
                &format!("{folder}/xml.list"),
                &format!("{guid} [A].xml"),
            );
        }
        let mut resources = Resources::default();
        resources.workspace_root = Some(dir.path().to_path_buf());
        resources.editor_files = Some(files.clone());
        let texts = GameTexts::default();
        let icons = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let request = QuickRequest {
            show_unsupported: true,
            ..QuickRequest::import(1)
        };
        let open = || QuickLoad::open(std::ptr::null_mut(), &icons, &request).expect("window");
        let mut dialog = open();
        dialog.command(FOLDERS[0]);
        let guids = |dialog: &QuickLoad<'_>| -> Vec<String> {
            dialog.rows.iter().map(|row| row.guid.clone()).collect()
        };
        for (index, editor) in EDITORS.into_iter().enumerate() {
            let guid = (index + 1).to_string();
            assert!(!dialog.click_on(editor));
            dialog.click_on(FOLDERS[0]);
            assert_eq!(guids(&dialog), [guid.as_str()], "{editor}");
            dialog.press(0x70 + (index as u32 + 1) % 6);
            assert_eq!(dialog.category, (index + 1) % 6, "function key");
        }

        let hidden = dialog.hide_unsupported;
        dialog.click_on("$QLCOUNT");
        assert_eq!(dialog.hide_unsupported, !hidden);
        dialog.click_on("$QLCOUNT");
        assert_eq!(dialog.hide_unsupported, hidden);

        let global = memory().global_search;
        dialog.click_on("$BTSEARCHMODE");
        assert_ne!(memory().global_search, global);
        dialog.click_on("$BTSEARCHMODE");
        dialog.type_in(SEARCH, "1");
        assert!(dialog.typed.is_some(), "the search starts later");
        dialog.press_ctrl(b'F');
        dialog.press(TAB);
        dialog.click_on("$BTCLEAR");
        assert_eq!(dialog.form.text(SEARCH), "");

        for viewer in [
            |dialog: &mut QuickLoad<'_>| dialog.press(0x76),
            |dialog: &mut QuickLoad<'_>| dialog.click_on(VIEWER),
        ] {
            assert!(!viewer(&mut dialog));
            assert!(crate::windows::model_viewer::is_open());
            assert!(!viewer(&mut dialog));
            assert!(!crate::windows::model_viewer::is_open());
        }

        dialog.form.listview_clear(LIST);
        assert!(
            !dialog.press(ENTER) && !dialog.click_on("$OK"),
            "nothing is selected"
        );
        dialog.refresh();
        assert!(dialog.click_on("$CANCEL") && dialog.close_window() && dialog.press(ESCAPE));
        assert_eq!(dialog.outcome, Outcome::Cancelled);
        assert!(dialog.click_on("$BTSEARCH"));
        assert_eq!(dialog.outcome, Outcome::XmlSearch);
        let first = vec![dialog.rows[0].guid.clone()];
        dialog.select_row(0);
        assert!(dialog.click_on("$OK"));
        assert_eq!(dialog.outcome, Outcome::Chosen(first.clone()));
        let mut dialog = open();
        assert!(dialog.double_click(LIST, 0));
        assert!(matches!(dialog.outcome, Outcome::Chosen(_)));
    }

    #[test]
    fn a_mod_is_deleted_with_its_folders() {
        let dir = tempfile::tempdir().expect("tempdir");
        let files = dir.path().join("EditorFiles");
        write(&files, "_pProductsMODs/1 [Fish_MOD].xml", "");
        write(&files, "_tAll/1 [Fish_MOD].xml", "");
        let mut resources = Resources::default();
        resources.workspace_root = Some(dir.path().to_path_buf());
        resources.editor_files = Some(files.clone());
        let ours = crate::program::paths::new_mods_dir(&resources).join("1 Fish");
        let installed = crate::program::paths::game_mods_dir(&resources).join("1 Fish");
        for folder in [&ours, &installed] {
            let xml = "<ModOps><ModOp><Asset><Values><Standard><GUID>1</GUID></Standard>\
                       </Values></Asset></ModOp></ModOps>";
            let file = modtool_features::modmanager::assets_xml_in(folder);
            write(folder, &file.to_string_lossy(), xml);
        }
        let texts = GameTexts::default();
        let icons = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let request = QuickRequest::new("#_pProducts", -1);
        let mut dialog = QuickLoad::open(std::ptr::null_mut(), &icons, &request).expect("window");
        dialog.select_row(0);
        dialog.messages.answer(None);
        dialog.click_on(DELETE_WITH_MOD);
        assert_eq!(dialog.rows.len(), 1, "No keeps everything");
        dialog.messages.answer(Some("yes"));
        dialog.click_on(DELETE_WITH_MOD);
        assert!(dialog.rows.is_empty());
        assert!(!files.join("_tAll/1 [Fish_MOD].xml").exists());
        assert!(!ours.exists() && !installed.exists());
        assert_eq!(dialog.messages.last(), Some("Success."));
    }

    /// A folder that is in use stays; the user is told which, and is not told "Success.".
    #[test]
    fn a_folder_that_cannot_be_deleted_is_named() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let files = dir.path().join("EditorFiles");
        write(&files, "_pProductsMODs/1 [Fish_MOD].xml", "");
        write(&files, "_tAll/1 [Fish_MOD].xml", "");
        let mut resources = Resources::default();
        resources.workspace_root = Some(dir.path().to_path_buf());
        resources.editor_files = Some(files.clone());
        let ours = crate::program::paths::new_mods_dir(&resources).join("1 Fish");
        let xml = "<ModOps><ModOp><Asset><Values><Standard><GUID>1</GUID></Standard>\
                   </Values></Asset></ModOp></ModOps>";
        let file = modtool_features::modmanager::assets_xml_in(&ours);
        write(&ours, &file.to_string_lossy(), xml);
        write(&ours, "banner.png", "picture");
        // Another program has a file of the mod open and shares it with nobody.
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(ours.join("banner.png"))
            .expect("a file of the mod");
        let texts = GameTexts::default();
        let icons = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let request = QuickRequest::new("#_pProducts", -1);
        let mut dialog = QuickLoad::open(std::ptr::null_mut(), &icons, &request).expect("window");
        dialog.select_row(0);
        dialog.messages.answer(Some("yes"));
        dialog.click_on(DELETE_WITH_MOD);
        assert!(ours.exists(), "the folder is in use");
        let history = dialog.messages.history().join("\n");
        assert!(history.contains("Could not delete: "), "{history}");
        assert!(history.contains("1 Fish"), "{history}");
        assert!(!history.contains("Success."), "{history}");
        drop(held);
    }
}
