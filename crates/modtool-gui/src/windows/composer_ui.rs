//! MOD Composer (`CREATEJOINGUI`, 63742, form F40): puts mods of `new_mods`
//! into one package folder and takes them out again. A package holds the merged
//! mod for the game and the single mods in `pack.7z`.

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_features::modmanager::{ModManager, composer_type, list_child_dirs};
use modtool_features::settings::Settings;
use modtool_tools::watchdog::compose_package;
use windows_sys::Win32::Foundation::HWND;

use crate::data::packaging::{zip_pack, zip_unpack};
use crate::editors::object_icon::show_res_picture;
use crate::program::app::APP_TITLE;
use crate::program::paths::replace_mod;
use crate::program::resources::Resources;
use crate::ui::form::{COL_BACKCOLOR, COL_BLUE, COL_GREEN, COL_RED, Lang, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{NativeForm, UiEvent, message_box};
use crate::ui::tool_dialog::{
    EN_CHANGE, LVN_BEGINDRAG, LVN_ITEMCHANGED, ListRow, NM_CLICK, NM_DBLCLK, RowDrag, ToolDialog,
    create_form, fill_list, run, select_name, selected_names,
};
use crate::windows::popups::last_user_input;

/// Mods of `new_mods` and their description.
const MODS: &str = "$LSOURCEPCK";
const MODS_TEXT: &str = "$ESOURCEDESC";
/// Packages, or the mods of the open package.
const PACKAGES: &str = "$LPACKAGES";
const PACKAGES_TEXT: &str = "$EPACKAGEDESC";
/// Row that leaves an open package.
const UP: &str = "..";
const DESCRIPTION: &str = "modtool.desc";
const CONTENT: &str = "package_dir.txt";

thread_local! {
    /// Rows selected when the window was closed (`$G_JOIN_…_LAST_SEL`).
    static LAST_ROWS: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

pub struct ComposerDialog {
    pub form: NativeForm,
    pub messages: Messages,
    /// `MOD Manager >>` was pressed.
    pub open_manager: bool,
    /// Mods written to `new_mods`.
    pub unpacked: Vec<String>,
    manager: ModManager,
    resources: Resources,
    lang: Lang,
    /// The open package; its mods are in [`Self::stage`].
    package: Option<String>,
    changed: bool,
    /// Show switched-off mods (`-name`) instead of the others.
    archived: bool,
    /// Folders whose descriptions the edit fields show.
    shown_mod: Option<PathBuf>,
    shown_package: Option<PathBuf>,
    drag: RowDrag,
}

impl ComposerDialog {
    /// `silent` records messages instead of showing them (tests).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        manager: ModManager,
        silent: bool,
    ) -> Result<Self, String> {
        let form = create_form("F40", parent, lang, resources)?;
        for (list, width) in [(MODS, 200), (PACKAGES, 220)] {
            form.listview_set_column_width(list, 0, width);
            form.listview_set_column_width(list, 1, 120);
        }
        show_res_picture(resources, &form, "$BTTOGGLEARCHIVE", "lv_mod.bmp");
        let settings = Settings::load(&manager.app_dir)
            .map(|load| load.settings)
            .unwrap_or_default();
        form.set_checked("$COVERWRITE", settings.pck_overwrite);
        form.set_checked("$CCREATEINFO", settings.pck_create_info);
        let mut dialog = Self {
            form,
            messages: Messages::new(resources, lang, silent),
            open_manager: false,
            unpacked: Vec::new(),
            manager,
            resources: resources.clone(),
            lang,
            package: None,
            changed: false,
            archived: false,
            shown_mod: None,
            shown_package: None,
            drag: RowDrag::default(),
        };
        dialog.fill_mods();
        dialog.close_package();
        let (row, package) = LAST_ROWS.get();
        dialog.form.listview_click(MODS, row);
        dialog.form.listview_click(PACKAGES, package);
        dialog.selection_changed();
        Ok(dialog)
    }

    /// `Temp\pack7z`: the mods of the open package.
    fn stage(&self) -> PathBuf {
        self.manager.temp_dir().join("pack7z")
    }

    fn clear_stage(&self) -> Result<(), String> {
        let stage = self.stage();
        if stage.exists() {
            fs::remove_dir_all(&stage).map_err(|error| format!("{}: {error}", stage.display()))?;
        }
        fs::create_dir_all(&stage).map_err(|error| format!("{}: {error}", stage.display()))
    }

    /// `COMPOSERFILLLIST` (63520) for the left list.
    fn fill_mods(&mut self) {
        let root = &self.manager.new_mods_dir;
        let rows: Vec<ListRow> = list_child_dirs(root)
            .into_iter()
            .filter(|name| !name.starts_with('.') && name.starts_with('-') == self.archived)
            .map(|name| mod_row(root, name))
            .collect();
        fill_list(&self.form, &self.resources, MODS, &rows);
    }

    /// The right list: all packages or the mods of the open one.
    fn fill_packages(&mut self) {
        let rows: Vec<ListRow> = if self.package.is_some() {
            let stage = self.stage();
            let up = ListRow {
                cells: vec![UP.to_owned(), String::new()],
                ..ListRow::default()
            };
            std::iter::once(up)
                .chain(
                    self.staged_mods()
                        .into_iter()
                        .map(|name| mod_row(&stage, name)),
                )
                .collect()
        } else {
            list_child_dirs(&self.manager.packages_dir)
                .into_iter()
                .map(|name| self.package_row(name))
                .collect()
        };
        fill_list(&self.form, &self.resources, PACKAGES, &rows);
        self.selection_changed();
    }

    fn package_row(&self, name: String) -> ListRow {
        let content = fs::metadata(self.manager.packages_dir.join(&name).join(CONTENT));
        let (text, icon, color) = match content {
            Err(_) => ("Old MOD package", "lv_package_old.bmp", Some(COL_RED)),
            Ok(file) if file.len() == 0 => {
                ("Empty MOD package", "lv_package_empty.bmp", Some(COL_BLUE))
            }
            Ok(_) => ("MOD package", "lv_package.bmp", None),
        };
        ListRow {
            cells: vec![name, translate(self.lang, text)],
            icon: Some(icon),
            color,
        }
    }

    fn staged_mods(&self) -> Vec<String> {
        let mut mods = list_child_dirs(&self.stage());
        mods.retain(|name| !name.starts_with('.'));
        mods
    }

    /// Buttons and descriptions for the selected rows (63890–63929).
    fn selection_changed(&mut self) {
        let first = |list| selected_names(&self.form, list).into_iter().next();
        let mod_name = first(MODS);
        let package = first(PACKAGES).filter(|name| name != UP);
        self.form.set_visible_var("$BTUNPACKPCK", package.is_some());
        let mods = self.manager.new_mods_dir.clone();
        let packages = match &self.package {
            Some(_) => self.stage(),
            None => self.manager.packages_dir.clone(),
        };
        let show = |edit, root: &Path, name: Option<String>, shown: &mut Option<PathBuf>| {
            let folder = name.as_ref().map(|name| root.join(name));
            if *shown != folder {
                let text = name
                    .and_then(|name| self.manager.read_description(root, &name).ok().flatten())
                    .unwrap_or_default();
                self.form.set_text(edit, &text);
                *shown = folder;
            }
        };
        let (mut shown_mod, mut shown_package) = (self.shown_mod.take(), self.shown_package.take());
        show(MODS_TEXT, &mods, mod_name, &mut shown_mod);
        show(PACKAGES_TEXT, &packages, package, &mut shown_package);
        self.shown_mod = shown_mod;
        self.shown_package = shown_package;
    }

    /// The user typed into a description: it is saved at once.
    fn save_description(&mut self, edit: &str) {
        let shown = if edit == MODS_TEXT {
            &self.shown_mod
        } else {
            &self.shown_package
        };
        let Some((root, name)) = shown.as_ref().and_then(|folder| {
            let name = folder.file_name()?.to_string_lossy().into_owned();
            Some((folder.parent()?, name))
        }) else {
            return;
        };
        let text = self.form.text(edit);
        if let Err(error) = self.manager.save_description(root, &name, &text) {
            eprintln!("warning: {error}");
        }
        if edit == PACKAGES_TEXT && self.package.is_some() {
            self.changed = true;
        }
    }

    /// `SHOWPACKAGE` (63626): unpack the mods of a package and list them.
    pub fn open_package(&mut self, name: &str) {
        let folder = self.manager.packages_dir.join(name);
        let empty = fs::metadata(folder.join(CONTENT)).is_ok_and(|file| file.len() == 0);
        let opened = self.clear_stage().and_then(|()| {
            if empty {
                return Ok(());
            }
            zip_unpack(&self.resources, &folder.join("pack.7z"), &self.stage(), "*")
        });
        if let Err(error) = opened {
            let _ = fs::remove_dir_all(self.stage());
            self.messages.error(self.form.hwnd, &error);
            return;
        }
        self.enter_package(name);
    }

    fn enter_package(&mut self, name: &str) {
        self.package = Some(name.to_owned());
        self.changed = false;
        self.show_package_buttons();
        self.fill_packages();
    }

    /// Back to the list of packages.
    fn close_package(&mut self) {
        let name = self.package.take();
        self.changed = false;
        let _ = fs::remove_dir_all(self.stage());
        self.show_package_buttons();
        self.fill_packages();
        if let Some(name) = name {
            select_name(&self.form, PACKAGES, &name);
            self.selection_changed();
        }
    }

    fn show_package_buttons(&self) {
        let open = self.package.is_some();
        let (delete, extract) = if open {
            ("Delete mod from package", "Extract mod from package")
        } else {
            ("Delete package", "Extract package")
        };
        self.form.set_visible_var("$BTSAVEPCK", open);
        self.form
            .update_tip("$BTREMPCK", &translate(self.lang, delete));
        self.form
            .update_tip("$BTUNPACKPCK", &translate(self.lang, extract));
    }

    /// Ask to save the open package if it was changed: whether it was saved, or
    /// `None` when that failed and the changes must not get lost.
    fn keep_changes(&mut self) -> Option<bool> {
        if !self.changed || !self.messages.ask(self.form.hwnd, "", "Save changes?") {
            return Some(false);
        }
        self.write().then_some(true)
    }

    /// Double click on the right list (63855–63889).
    pub fn double_click(&mut self) {
        let Some(name) = selected_names(&self.form, PACKAGES).into_iter().next() else {
            return;
        };
        if self.package.is_none() {
            self.open_package(&name);
        } else if name == UP
            && let Some(saved) = self.keep_changes()
        {
            if saved {
                self.messages
                    .info(self.form.hwnd, "Success.", 500, COL_GREEN);
            }
            self.close_package();
        }
    }

    /// Ask for a name and start an empty package (64085–64093).
    pub fn new_package(&mut self) -> bool {
        let hwnd = self.form.hwnd;
        let default = last_user_input();
        let Some(name) = self
            .messages
            .prompt(hwnd, "Enter MOD package name", &default, true)
        else {
            return false;
        };
        let exists = self.manager.packages_dir.join(&name).exists();
        if exists
            && !self
                .messages
                .ask(hwnd, "", "package already exists. Overwrite?")
        {
            return false;
        }
        if self.keep_changes().is_none() {
            return false;
        }
        let started = self
            .clear_stage()
            .and_then(|()| self.write_package(&name, false));
        if let Err(error) = started {
            self.messages.error(hwnd, &error);
            return false;
        }
        self.enter_package(&name);
        true
    }

    /// Put the selected mods into the package (63977–64014).
    pub fn add(&mut self) {
        let hwnd = self.form.hwnd;
        let names = selected_names(&self.form, MODS);
        if names.is_empty() || (self.package.is_none() && !self.new_package()) {
            return;
        }
        let stage = self.stage();
        for name in names {
            let question = format!(
                "{name}\r\n{}",
                translate(self.lang, "Object exists. Overwrite?")
            );
            if stage.join(&name).exists()
                && !self.form.is_checked("$COVERWRITE")
                && !self.messages.ask(hwnd, "", &question)
            {
                continue;
            }
            match replace_mod(&self.manager.new_mods_dir.join(&name), &stage, &name) {
                Ok(_) => self.changed = true,
                Err(error) => self.messages.error(hwnd, &error),
            }
        }
        self.fill_packages();
    }

    /// Save button (64078–64084).
    pub fn save(&mut self) {
        let hwnd = self.form.hwnd;
        self.messages.busy(hwnd, "Saving...", COL_BACKCOLOR);
        if self.write() {
            self.messages.info(hwnd, "Success.", 500, COL_GREEN);
        }
    }

    fn write(&mut self) -> bool {
        let Some(name) = self.package.clone() else {
            return false;
        };
        let result = self.write_package(&name, true);
        self.changed = result.is_err();
        if let Err(error) = &result {
            self.messages.error(self.form.hwnd, error);
        }
        result.is_ok()
    }

    /// `MODPACKAGESAVE` (63698): build the package next to the old one and
    /// replace it when everything worked.
    fn write_package(&self, name: &str, keep_description: bool) -> Result<(), String> {
        let stage = self.stage();
        let temp =
            tempfile::tempdir_in(self.manager.temp_dir()).map_err(|error| error.to_string())?;
        let folder = temp.path().join("package");
        let mods = self.staged_mods();
        let lines: Vec<String> = mods
            .iter()
            .map(|name| format!("{name}*{}", composer_type(&stage.join(name))))
            .collect();
        compose_package(&stage, &folder, &lines).map_err(|error| error.to_string())?;
        let copy = |from: &Path| {
            fs::copy(from, folder.join(DESCRIPTION))
                .map(drop)
                .map_err(|error| error.to_string())
        };
        if mods.is_empty() {
            fs::write(folder.join(CONTENT), "").map_err(|error| error.to_string())?;
        } else {
            zip_pack(&self.resources, &folder.join("pack.7z"), &stage.join("*"))?;
        }
        let packages = &self.manager.packages_dir;
        let info = folder.join("package_info.txt");
        let old = packages.join(name).join(DESCRIPTION);
        if self.form.is_checked("$CCREATEINFO") && info.is_file() {
            copy(&info)?;
        } else if keep_description && old.is_file() {
            copy(&old)?;
        }
        replace_mod(&folder, packages, name).map(drop)
    }

    /// Write mods of the package, or of whole packages, to `new_mods`
    /// (64015–64077).
    pub fn unpack(&mut self) {
        let hwnd = self.form.hwnd;
        let mut names = selected_names(&self.form, PACKAGES);
        names.retain(|name| name != UP);
        if names.is_empty() {
            return;
        }
        let new_mods = self.manager.new_mods_dir.clone();
        let question = if self.package.is_none() {
            Some("Unpack all mods. Overwrite existing?")
        } else if names.iter().any(|name| new_mods.join(name).exists()) {
            Some("Overwrite existing mods?")
        } else {
            None
        };
        if question.is_some_and(|question| !self.messages.ask(hwnd, "", question)) {
            return;
        }
        self.messages.busy(hwnd, "Unpacking...", COL_BLUE);
        let result = if self.package.is_some() {
            self.take_out(&self.stage(), &names)
        } else {
            names.iter().try_for_each(|name| self.unpack_package(name))
        };
        self.messages.hide();
        if let Err(error) = result {
            self.messages.error(hwnd, &error);
        }
        self.fill_mods();
        self.selection_changed();
    }

    fn unpack_package(&mut self, name: &str) -> Result<(), String> {
        let folder = self.manager.packages_dir.join(name);
        if fs::metadata(folder.join(CONTENT)).is_ok_and(|file| file.len() == 0) {
            return Ok(());
        }
        let temp =
            tempfile::tempdir_in(self.manager.temp_dir()).map_err(|error| error.to_string())?;
        zip_unpack(&self.resources, &folder.join("pack.7z"), temp.path(), "*")?;
        self.take_out(temp.path(), &list_child_dirs(temp.path()))
    }

    fn take_out(&mut self, from: &Path, names: &[String]) -> Result<(), String> {
        for name in names {
            replace_mod(&from.join(name), &self.manager.new_mods_dir, name)?;
            self.unpacked.push(name.clone());
        }
        Ok(())
    }

    /// Delete the selected mods of `new_mods` (64094–64106).
    pub fn delete_mods(&mut self) {
        let root = self.manager.new_mods_dir.clone();
        if self.delete(MODS, &root, "Really DELETE this folder?") {
            self.fill_mods();
            self.selection_changed();
        }
    }

    /// Delete the selected packages, or mods of the open one (64107–64137).
    pub fn delete_packages(&mut self) {
        let (root, question) = if self.package.is_some() {
            let question = format!("{}?", translate(self.lang, "Remove mod from package"));
            (self.stage(), question)
        } else {
            (
                self.manager.packages_dir.clone(),
                "Really DELETE this package?".to_owned(),
            )
        };
        if self.delete(PACKAGES, &root, &question) {
            self.changed = self.package.is_some();
            self.fill_packages();
        }
    }

    fn delete(&mut self, list: &str, root: &Path, question: &str) -> bool {
        let hwnd = self.form.hwnd;
        let mut names = selected_names(&self.form, list);
        names.retain(|name| name != UP);
        if names.is_empty() || !self.messages.ask(hwnd, "", question) {
            return false;
        }
        for name in names {
            if let Err(error) = self.manager.delete_mod_folder(root, &name) {
                self.messages.error(hwnd, &error.to_string());
            }
        }
        true
    }

    /// The two check boxes are settings of the program.
    fn save_options(&self) {
        let home = &self.manager.app_dir;
        let Ok(load) = Settings::load(home) else {
            return;
        };
        if !load.report.existed {
            return;
        }
        let mut settings = load.settings;
        settings.pck_overwrite = self.form.is_checked("$COVERWRITE");
        settings.pck_create_info = self.form.is_checked("$CCREATEINFO");
        if let Err(error) = settings.save(home) {
            eprintln!("warning: {error}");
        }
    }

    /// Close and jump button (64150–64167).
    fn close(&mut self) -> bool {
        if self.keep_changes().is_none() {
            self.open_manager = false;
            return false;
        }
        // 63878, 63914: the row in the list of packages; leaving an open
        // package fills that list anew and selects the package.
        let chosen = match self.package {
            None => self.form.listview_selected(PACKAGES),
            Some(_) => None,
        };
        self.close_package();
        let row = |list| self.form.listview_selected(list).unwrap_or(0);
        LAST_ROWS.set((row(MODS), chosen.unwrap_or_else(|| row(PACKAGES))));
        true
    }

    fn click(&mut self, var: &str) -> bool {
        match var {
            "$BTHELPJOIN" => {
                crate::windows::help::show("#modcomposer", self.lang, &self.resources);
            }
            // The original shows this button but never connected it.
            "$BTTOGGLEARCHIVE" => {
                self.archived = !self.archived;
                self.fill_mods();
                self.selection_changed();
            }
            "$BTADDPCK" => self.add(),
            "$BTUNPACKPCK" => self.unpack(),
            "$BTSAVEPCK" => self.save(),
            "$BTNEWPCK" => drop(self.new_package()),
            "$BTREMMOD" => self.delete_mods(),
            "$BTREMPCK" => self.delete_packages(),
            "$COVERWRITE" | "$CCREATEINFO" => self.save_options(),
            "$BTCANCELPCK" => return self.close(),
            "$BTJUMPMODMAN" => {
                self.open_manager = true;
                return self.close();
            }
            _ => {}
        }
        false
    }

    /// A row of `source` was dropped on `target` (63934–63955).
    pub fn drop_rows(&mut self, source: &str, target: &str) {
        match (source, target) {
            (MODS, PACKAGES) => self.add(),
            (PACKAGES, MODS) => self.unpack(),
            _ => {}
        }
    }
}

fn mod_row(root: &Path, name: String) -> ListRow {
    let kind = composer_type(&root.join(&name));
    ListRow {
        cells: vec![name, kind],
        icon: Some("lv_mod.bmp"),
        color: None,
    }
}

impl ToolDialog for ComposerDialog {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        if event.window() != self.form.hwnd as isize {
            return false;
        }
        match event {
            UiEvent::Close { .. } => return self.close(),
            UiEvent::Command { id, code, .. } => match self.form.var_by_control_id(id) {
                Some(edit @ (MODS_TEXT | PACKAGES_TEXT)) if code == EN_CHANGE => {
                    self.save_description(edit);
                }
                Some(MODS_TEXT | PACKAGES_TEXT) | None => {}
                Some(var) if code == 0 => return self.click(var),
                Some(_) => {}
            },
            UiEvent::Notify { id, code, .. } => match (code, self.form.var_by_control_id(id)) {
                (LVN_ITEMCHANGED, Some(MODS | PACKAGES)) => self.selection_changed(),
                (LVN_BEGINDRAG, Some(list @ (MODS | PACKAGES))) => self.drag.begin(list),
                // The button to add mods appears with the first click (63896).
                (NM_CLICK, Some(MODS | PACKAGES)) => self.form.set_visible_var("$BTADDPCK", true),
                (NM_DBLCLK, Some(PACKAGES)) => self.double_click(),
                _ => {}
            },
            _ => {}
        }
        false
    }

    fn idle(&mut self) {
        if let Some((source, target)) = self.drag.finish(&self.form) {
            self.drop_rows(source, target);
        }
    }
}

/// Run the MOD Composer above `parent`. Returns whether the user goes on to
/// the MOD Manager, and the mods written to `new_mods`.
pub fn mod_composer(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    manager: ModManager,
) -> (bool, Vec<String>) {
    match ComposerDialog::open(parent, lang, resources, manager, false) {
        Ok(dialog) => {
            let dialog = run(dialog, parent, resources);
            (dialog.open_manager, dialog.unpacked)
        }
        Err(error) => {
            message_box(parent, &error, APP_TITLE, 0x30);
            (false, Vec::new())
        }
    }
}
