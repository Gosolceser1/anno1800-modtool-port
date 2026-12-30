//! MOD Manager (`CREATEMODMANGUI`, 64454, form F42): copies ModTool's mods into
//! the game, switches the game's mods on and off, renames and deletes them.

use std::path::{Path, PathBuf};

use modtool_features::modmanager::{CompatibilityList, ModManager, list_icon, mod_get_guid};
use windows_sys::Win32::Foundation::HWND;

use crate::app::APP_TITLE;
use crate::form::{COL_BACKCOLOR, COL_BLUE, COL_GREEN, Lang, translate};
use crate::html_ui::{HtmlPanel, close_info_box, dispatch_info_box, show_info_box};
use crate::infomsg_ui::strings_size;
use crate::messages::Messages;
use crate::native::{NativeForm, UiEvent, message_box};
use crate::paths::replace_mod;
use crate::resources::Resources;
use crate::tool_dialog::{
    EN_CHANGE, LVN_BEGINDRAG, LVN_ITEMCHANGED, ListRow, NM_DBLCLK, RowDrag, ToolDialog,
    create_form, fill_list, run, select_name, selected_names,
};

/// Folder shown in the left list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Packages,
    Mods,
    Bonus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    Source,
    Inactive,
    Active,
}

impl List {
    const ALL: [Self; 3] = [Self::Source, Self::Inactive, Self::Active];

    const fn var(self) -> &'static str {
        match self {
            Self::Source => "$LSOURCEMOD",
            Self::Inactive => "$LPASSIVE",
            Self::Active => "$LACTIVE",
        }
    }

    /// Edit field with the description of the selected mod.
    const fn edit(self) -> &'static str {
        match self {
            Self::Source => "$ESOURCEMOD",
            Self::Inactive => "$EPASSIVEMOD",
            Self::Active => "$EACTIVEMOD",
        }
    }

    fn of(var: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|list| list.var() == var)
    }
}

/// `res\unsupported.guid`: objects the editors cannot change
/// (`MODCHECKCOMPATIBILITY`).
pub(crate) fn icon_compatibility(resources: &Resources) -> CompatibilityList {
    resources
        .res_file("unsupported.guid")
        .and_then(|path| CompatibilityList::load(&path).ok())
        .unwrap_or_default()
}

pub struct ModManDialog {
    pub form: NativeForm,
    pub messages: Messages,
    /// `<< MOD Composer` was pressed.
    pub open_composer: bool,
    manager: ModManager,
    resources: Resources,
    lang: Lang,
    source: Source,
    /// Mod whose description each edit field shows.
    shown: [Option<PathBuf>; 3],
    drag: RowDrag,
    help: Option<HtmlPanel>,
}

impl ModManDialog {
    /// `silent` records messages instead of showing them (tests).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        manager: ModManager,
        silent: bool,
    ) -> Result<Self, String> {
        let form = create_form("F42", parent, lang, resources)?;
        form.set_topmost(true);
        for list in List::ALL {
            form.listview_set_column_width(list.var(), 0, 150);
            form.listview_set_column_width(list.var(), 1, 62);
        }
        let mods = manager.mods_dir();
        fit_label(&form, "$LBLPASSIVE", &mods);
        fit_label(&form, "$LBLACTIVE", &mods);
        let mut dialog = Self {
            form,
            messages: Messages::new(resources, lang, silent),
            open_composer: false,
            manager,
            resources: resources.clone(),
            lang,
            source: Source::Packages,
            shown: [None, None, None],
            drag: RowDrag::default(),
            help: None,
        };
        dialog.refresh(List::Inactive);
        dialog.refresh(List::Active);
        dialog.show_source(Source::Packages);
        Ok(dialog)
    }

    fn folder(&self, list: List) -> PathBuf {
        match (list, self.source) {
            (List::Source, Source::Packages) => self.manager.packages_dir.clone(),
            (List::Source, Source::Mods) => self.manager.new_mods_dir.clone(),
            (List::Source, Source::Bonus) => self.manager.bonus_mods_dir.clone(),
            _ => self.manager.mods_dir(),
        }
    }

    /// `REFRESHMODMANLISTS` (64187) for one list.
    fn refresh(&mut self, list: List) {
        let root = self.folder(list);
        let entries = match list {
            List::Source => self.manager.lists(3, Some(&root)).source,
            List::Inactive => self.manager.lists(2, None).passive,
            List::Active => self.manager.lists(1, None).active,
        };
        let rows: Vec<ListRow> = entries
            .unwrap_or_default()
            .into_iter()
            .map(|entry| ListRow {
                icon: Some(list_icon(&entry.info).bitmap()),
                cells: vec![
                    entry.folder_name,
                    entry.info.origin.as_str().to_owned(),
                    entry.info.content_type,
                ],
                color: None,
            })
            .collect();
        fill_list(&self.form, &self.resources, list.var(), &rows);
        self.show_description(list);
    }

    fn show_source(&mut self, source: Source) {
        self.source = source;
        let (title, page, icon) = match source {
            Source::Packages => ("ModTool-Packages", "(1/3)", "lv_package.bmp"),
            Source::Mods => ("ModTool-Mods", "(2/3)", "lv_mod.bmp"),
            Source::Bonus => ("Bonus mods", "(3/3)", "lv_mod_bonus.bmp"),
        };
        let title = format!("{} {page}", translate(self.lang, title));
        self.form.set_text("$LBLMODTOOL", &title);
        self.form.set_image("$BTSWITCHMOD", &self.resources, icon);
        fit_label(&self.form, "$LBLSOURCE", &self.folder(List::Source));
        self.refresh(List::Source);
    }

    /// Packages, single mods, bonus mods, and again from the start (64771).
    pub fn next_source(&mut self) {
        self.show_source(match self.source {
            Source::Packages => Source::Mods,
            Source::Mods => Source::Bonus,
            Source::Bonus => Source::Packages,
        });
    }

    /// Show `modtool.desc` of the selected mod below its list.
    fn show_description(&mut self, list: List) {
        let name = selected_names(&self.form, list.var()).into_iter().next();
        let root = self.folder(list);
        let folder = name.as_ref().map(|name| root.join(name));
        if self.shown[list as usize] == folder {
            return;
        }
        let text = name
            .and_then(|name| self.manager.read_description(&root, &name).ok().flatten())
            .unwrap_or_default();
        self.form.set_text(list.edit(), &text);
        self.shown[list as usize] = folder;
    }

    fn select(&mut self, list: List, name: &str) {
        select_name(&self.form, list.var(), name);
        self.show_description(list);
    }

    /// The user typed into a description: it is saved at once.
    fn save_description(&self, list: List) {
        let Some(folder) = &self.shown[list as usize] else {
            return;
        };
        let (Some(root), Some(name)) = (folder.parent(), folder.file_name()) else {
            return;
        };
        let text = self.form.text(list.edit());
        if let Err(error) =
            self.manager
                .save_description(root, &name.to_string_lossy(), &text)
        {
            eprintln!("warning: {error}");
        }
    }

    /// Copy the selected mods of the left list into the game (64787–64844).
    pub fn add(&mut self, to: List) {
        let hwnd = self.form.hwnd;
        let root = self.folder(List::Source);
        let mods = self.manager.mods_dir();
        let copies: Vec<(PathBuf, String)> = selected_names(&self.form, List::Source.var())
            .iter()
            .map(|name| {
                let source = root.join(name);
                let target = self.manager.target_name(&source, to == List::Active);
                (source, target)
            })
            .collect();
        let Some((_, last)) = copies.last().cloned() else {
            return;
        };
        let exists = copies.iter().any(|(_, target)| mods.join(target).exists());
        if exists && !self.messages.ask(hwnd, "", "Overwrite existing mods?") {
            return;
        }
        for (source, target) in &copies {
            if let Err(error) = replace_mod(source, &mods, target) {
                self.messages.error(hwnd, &error);
            }
        }
        self.refresh(to);
        self.select(to, &last);
    }

    /// Switch the selected mods on or off by renaming them (64849–64876). An
    /// inactive mod replaces the active one with the same name.
    pub fn set_active(&mut self, active: bool) {
        let hwnd = self.form.hwnd;
        let (from, to) = if active {
            (List::Inactive, List::Active)
        } else {
            (List::Active, List::Inactive)
        };
        let target = |name: &str| match name.strip_prefix('-') {
            Some(rest) if active => rest.to_owned(),
            _ => format!("-{name}"),
        };
        let names = selected_names(&self.form, from.var());
        let Some(last) = names.last() else {
            return;
        };
        let mods = self.manager.mods_dir();
        // The original does nothing at all here if the inactive copy exists.
        let exists = !active && names.iter().any(|name| mods.join(target(name)).exists());
        if exists && !self.messages.ask(hwnd, "", "Overwrite existing mods?") {
            return;
        }
        for name in &names {
            if let Err(error) = self.manager.set_mod_active(name, active, true) {
                self.messages.error(hwnd, &error.to_string());
            }
        }
        self.refresh(from);
        self.refresh(to);
        self.select(to, &target(last));
    }

    /// Rename the first selected mod (64690–64721).
    pub fn rename(&mut self, list: List) {
        let hwnd = self.form.hwnd;
        let Some(name) = selected_names(&self.form, list.var()).into_iter().next() else {
            return;
        };
        // The "-" of inactive mods is not part of the name the user sees.
        let prefix = if list == List::Inactive { "-" } else { "" };
        let shown = name.strip_prefix(prefix).unwrap_or(&name);
        let Some(value) = self.messages.prompt(hwnd, "MOD Name", shown, false) else {
            return;
        };
        let value = format!("{prefix}{value}");
        if value == name {
            return;
        }
        let root = self.folder(list);
        if self.manager.rename_mod(&root, &name, &value).is_err() {
            let text = format!("{}: {value}", translate(self.lang, "Illegal name"));
            self.messages.info(hwnd, &text, 0, COL_BACKCOLOR);
            return;
        }
        if list == List::Source {
            self.refresh(List::Source);
        } else {
            self.refresh(List::Inactive);
            self.refresh(List::Active);
        }
        self.select(list, &value);
    }

    /// Delete the selected mods (64722–64770).
    pub fn delete(&mut self, list: List) {
        let hwnd = self.form.hwnd;
        let names = selected_names(&self.form, list.var());
        if names.is_empty() || !self.messages.ask(hwnd, "", "Really DELETE this folder?") {
            return;
        }
        self.messages.busy(hwnd, "deleting...", COL_BLUE);
        let root = self.folder(list);
        let mut failed = None;
        for name in &names {
            if list == List::Source && self.source != Source::Packages {
                // MODDELETE: the editors must not offer its objects any more.
                for guid in mod_get_guid(&root.join(name)).unwrap_or_default() {
                    if let Err(error) = self.manager.delete_guid(&guid, false) {
                        eprintln!("warning: {error}");
                    }
                }
            }
            if let Err(error) = self.manager.delete_mod_folder(&root, name) {
                failed = Some(error.to_string());
            }
        }
        self.refresh(list);
        self.finish_message(failed);
    }

    /// Delete the cache of the mod loader (64658).
    pub fn clear_loader_cache(&mut self) {
        let failed = self.manager.clear_loader_cache().err();
        self.finish_message(failed.map(|error| error.to_string()));
    }

    fn finish_message(&mut self, failed: Option<String>) {
        let hwnd = self.form.hwnd;
        match failed {
            Some(error) => self.messages.error(hwnd, &error),
            None => self.messages.info(hwnd, "Success.", 800, COL_GREEN),
        }
    }

    /// A row of `source` was dropped on `target` (64556–64590).
    pub fn drop_rows(&mut self, source: &str, target: &str) {
        match (List::of(source), List::of(target)) {
            (Some(List::Source), Some(to @ (List::Inactive | List::Active))) => self.add(to),
            (Some(List::Inactive), Some(List::Active)) => self.set_active(true),
            (Some(List::Active), Some(List::Inactive)) => self.set_active(false),
            _ => {}
        }
    }

    /// Bring the names to the chosen load order (`UNDERSCOREMODS`) and close.
    fn close(&mut self) -> bool {
        if let Err(error) = self.manager.underscore(false) {
            eprintln!("warning: {error}");
        }
        close_info_box(&mut self.help);
        true
    }

    fn click(&mut self, var: &str) -> bool {
        match var {
            "$BTHELPMODMAN" => {
                let hwnd = self.form.hwnd;
                if let Err(error) = show_info_box(
                    &mut self.help,
                    &self.resources,
                    self.lang,
                    "#modmanager",
                    hwnd,
                ) {
                    self.messages.error(hwnd, &error);
                }
            }
            "$BTADDMOD" => self.add(List::Inactive),
            "$BTACTIVATEMOD" => self.set_active(true),
            "$BTDEACTIVATEMOD" => self.set_active(false),
            "$BTSWITCHMOD" | "$LBLMODTOOL" => self.next_source(),
            "$BTRENAMEMOD" => self.rename(List::Source),
            "$BTRENAMEMODPASSIVE" => self.rename(List::Inactive),
            "$BTRENAMEMODACTIVE" => self.rename(List::Active),
            "$BTDELETEMOD" => self.delete(List::Source),
            "$BTDELETEPASSIVE" => self.delete(List::Inactive),
            "$BTDELETEACTIVE" => self.delete(List::Active),
            "$M_DEFDELETELOADERCACHE" => self.clear_loader_cache(),
            "$BTCLOSEMODMAN" => return self.close(),
            "$BTJUMPCOMPOSER" => {
                self.open_composer = true;
                return self.close();
            }
            _ => {}
        }
        false
    }
}

impl ToolDialog for ModManDialog {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        if dispatch_info_box(&mut self.help, event) || event.window() != self.form.hwnd as isize {
            return false;
        }
        match event {
            UiEvent::Close { .. } => return self.close(),
            UiEvent::Command { id, code, .. } => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match List::ALL.into_iter().find(|list| list.edit() == var) {
                    Some(list) if code == EN_CHANGE => self.save_description(list),
                    None if code == 0 => return self.click(var),
                    _ => {}
                }
            }
            UiEvent::Notify { id, code, .. } => {
                let Some(list) = self.form.var_by_control_id(id).and_then(List::of) else {
                    return false;
                };
                match (code, list) {
                    (LVN_ITEMCHANGED, _) => self.show_description(list),
                    (LVN_BEGINDRAG, _) => self.drag.begin(list.var()),
                    (NM_DBLCLK, List::Source) => self.add(List::Inactive),
                    (NM_DBLCLK, List::Inactive) => self.set_active(true),
                    (NM_DBLCLK, List::Active) => self.set_active(false),
                    _ => {}
                }
            }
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

/// `FITLABEL` (64242): cut a long path at the start, the tooltip shows it all.
fn fit_label(form: &NativeForm, var: &str, path: &Path) {
    let mut text = path.display().to_string();
    form.update_tip(var, &text);
    while strings_size(&text, 10.0, 400, "Bookman Old Style", 0).0 > 320 {
        text = format!("...{}", text.chars().skip(4).collect::<String>());
    }
    form.set_text(var, &text);
}

/// Run the MOD Manager above `parent`. Returns `true` when the user goes on to
/// the MOD Composer.
pub fn mod_manager(parent: HWND, lang: Lang, resources: &Resources, manager: ModManager) -> bool {
    match ModManDialog::open(parent, lang, resources, manager, false) {
        Ok(dialog) => run(dialog, parent, resources).open_composer,
        Err(error) => {
            message_box(parent, &error, APP_TITLE, 0x30);
            false
        }
    }
}
