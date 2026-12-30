//! Ignore mods (`CREATEIGNOREGUI`, 58370, form F27): switches the mods in the
//! game folder on and off, and chooses which of them the construction menu of
//! the editors leaves out.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_features::modmanager::list_child_dirs;
use windows_sys::Win32::Foundation::HWND;

use crate::app::APP_TITLE;
use crate::form::{COL_RED, Lang};
use crate::html_ui::{HtmlPanel, close_info_box, dispatch_info_box, show_info_box};
use crate::messages::Messages;
use crate::native::{NativeForm, UiEvent, message_box};
use crate::resources::Resources;
use crate::tool_dialog::{ListRow, ToolDialog, create_form, fill_list, run, selected_names};

const LIST: &str = "$LIGNORELIST";

/// `$G_IGNORE_ARR`: the ignored mods, one folder name per line in
/// `Temp\\ignore.cache` (44432).
pub fn load_ignore_cache(path: &Path) -> Vec<String> {
    let bytes = fs::read(path).unwrap_or_default();
    let mut names: Vec<String> = Vec::new();
    for line in String::from_utf8_lossy(&bytes).lines() {
        let name = line.trim_start_matches('\u{feff}').trim();
        let known = names.iter().any(|known| known.eq_ignore_ascii_case(name));
        if !name.is_empty() && !known {
            names.push(name.to_owned());
        }
    }
    names
}

fn save_ignore_cache(path: &Path, names: &[String]) -> Result<(), String> {
    let text: String = names.iter().map(|name| format!("{name}\r\n")).collect();
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(path, text))
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

pub struct IgnoreModsDialog {
    pub form: NativeForm,
    pub messages: Messages,
    /// The window was closed with OK.
    pub accepted: bool,
    /// `mods` folder of the game.
    mods: PathBuf,
    cache: PathBuf,
    resources: Resources,
    lang: Lang,
    help: Option<HtmlPanel>,
}

impl IgnoreModsDialog {
    /// `silent` records messages instead of showing them (tests).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        mods: PathBuf,
        cache: PathBuf,
        silent: bool,
    ) -> Result<Self, String> {
        let form = create_form("F27", parent, lang, resources)?;
        form.listview_enable_checkboxes(LIST);
        form.listview_set_column_width(LIST, 0, 372);
        form.listview_set_column_width(LIST, 1, 436);
        let ignored = load_ignore_cache(&cache);
        let dialog = Self {
            form,
            messages: Messages::new(resources, lang, silent),
            accepted: false,
            mods,
            cache,
            resources: resources.clone(),
            lang,
            help: None,
        };
        dialog.fill(&ignored);
        Ok(dialog)
    }

    /// `REREADIGNOREGUI` (58204): all mods of the game, the switched-off ones
    /// red, the ones in `ignored` ticked.
    fn fill(&self, ignored: &[String]) {
        let mut folders = list_child_dirs(&self.mods);
        folders.retain(|name| !name.starts_with('.'));
        let rows: Vec<ListRow> = folders
            .into_iter()
            .map(|name| {
                let own = self.mods.join(&name).join("modtool.tag").is_file();
                let color = name.starts_with('-').then_some(COL_RED);
                let origin = if own { "ModTool" } else { "Alien" };
                ListRow {
                    cells: vec![name, origin.to_owned()],
                    icon: None,
                    color,
                }
            })
            .collect();
        fill_list(&self.form, &self.resources, LIST, &rows);
        for row in 0..self.form.listview_count(LIST) {
            let name = self.form.listview_cell(LIST, row, 0);
            if ignored.iter().any(|known| known.eq_ignore_ascii_case(&name)) {
                self.form.listview_set_checked(LIST, row, true);
            }
        }
    }

    fn ticked(&self) -> Vec<String> {
        (0..self.form.listview_count(LIST))
            .filter(|&row| self.form.listview_is_checked(LIST, row))
            .map(|row| self.form.listview_cell(LIST, row, 0))
            .collect()
    }

    fn tick_all(&self, ticked: bool) {
        for row in 0..self.form.listview_count(LIST) {
            self.form.listview_set_checked(LIST, row, ticked);
        }
    }

    /// Switch the selected mods off (`-name`) or on (58420–58439). The ticks
    /// stay; the original forgets them.
    fn switch_selected(&mut self, on: bool) {
        let mut ticked = self.ticked();
        for name in selected_names(&self.form, LIST) {
            let new = match name.strip_prefix('-') {
                Some(rest) if on => rest.to_owned(),
                None if !on => format!("-{name}"),
                _ => continue,
            };
            if let Err(error) = fs::rename(self.mods.join(&name), self.mods.join(&new)) {
                let text = format!("{name}: {error}");
                self.messages.error(self.form.hwnd, &text);
            } else if let Some(tick) = ticked.iter_mut().find(|tick| **tick == name) {
                *tick = new;
            }
        }
        self.fill(&ticked);
    }

    fn click(&mut self, var: &str) -> bool {
        let hwnd = self.form.hwnd;
        match var {
            "$BTIGNOREHELP" => {
                if let Err(error) = show_info_box(
                    &mut self.help,
                    &self.resources,
                    self.lang,
                    "#ignorelist",
                    hwnd,
                ) {
                    self.messages.error(hwnd, &error);
                }
            }
            "$BTIGNOREDISABLE" => self.switch_selected(false),
            "$BTIGNOREENABLE" => self.switch_selected(true),
            "$BTIGNORESELALL" => self.tick_all(true),
            "$BTIGNORESELNONE" => self.tick_all(false),
            "$BTOK" => {
                if let Err(error) = save_ignore_cache(&self.cache, &self.ticked()) {
                    self.messages.error(hwnd, &error);
                }
                self.accepted = true;
                close_info_box(&mut self.help);
                return true;
            }
            "$BTCANCEL" => {
                close_info_box(&mut self.help);
                return true;
            }
            _ => {}
        }
        false
    }
}

impl ToolDialog for IgnoreModsDialog {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        if dispatch_info_box(&mut self.help, event) || event.window() != self.form.hwnd as isize {
            return false;
        }
        match event {
            UiEvent::Close { .. } => self.click("$BTCANCEL"),
            UiEvent::Command { id, code: 0, .. } => self
                .form
                .var_by_control_id(id)
                .is_some_and(|var| self.click(var)),
            _ => false,
        }
    }
}

/// Run the window above `parent`. OK puts the construction menu together again
/// and returns `true`: the caller refreshes its preview.
pub fn ignore_mods(parent: HWND, lang: Lang, resources: &Resources) -> bool {
    let home = crate::paths::home(resources);
    let mods = crate::paths::game_mods_dir(resources);
    let cache = home.join("Temp/ignore.cache");
    let accepted = match IgnoreModsDialog::open(parent, lang, resources, mods, cache, false) {
        Ok(dialog) => run(dialog, parent, resources).accepted,
        Err(error) => {
            message_box(parent, &error, APP_TITLE, 0x30);
            false
        }
    };
    if accepted {
        crate::save_tools::refresh_build_menus(resources, &home);
    }
    accepted
}
