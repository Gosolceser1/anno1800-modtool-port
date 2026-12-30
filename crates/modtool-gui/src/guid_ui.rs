//! GUID Manager (`CREATEGUIDMGR`, 67854, form F47): lists the GUIDs of the mods
//! in `new_mods`, changes one of them and repairs GUIDs that two mods use.

use std::path::PathBuf;

use modtool_features::guid::{
    GuidField, change_mod_guid, fix_double_guids, mod_guids, scan_double_guids,
};
use modtool_features::modmanager::{list_child_dirs, mod_read_tag};
use windows_sys::Win32::Foundation::HWND;

use crate::app::APP_TITLE;
use crate::dialogs::{GetUserGuidOptions, get_user_guid};
use crate::form::{COL_BACKCOLOR, Lang, translate};
use crate::guids;
use crate::html_ui::{HtmlPanel, close_info_box, dispatch_info_box, show_info_box};
use crate::messages::Messages;
use crate::native::{NativeForm, UiEvent, message_box};
use crate::resources::Resources;
use crate::tool_dialog::{
    LVN_ITEMCHANGED, ListRow, NM_DBLCLK, ToolDialog, create_form, fill_list, run, select_name,
    selected_names,
};

const MODS: &str = "$LVMODS";
const GUIDS: &str = "$LVGUIDS";
const DOUBLES: &str = "$LVDBLGUIDS";

pub struct GuidManagerDialog {
    pub form: NativeForm,
    pub messages: Messages,
    new_mods: PathBuf,
    /// Mod whose GUIDs are listed.
    shown: String,
    resources: Resources,
    lang: Lang,
    help: Option<HtmlPanel>,
}

impl GuidManagerDialog {
    /// `silent` records messages instead of showing them (tests).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        new_mods: PathBuf,
        silent: bool,
    ) -> Result<Self, String> {
        let form = create_form("F47", parent, lang, resources)?;
        form.set_topmost(true);
        for list in [MODS, GUIDS, DOUBLES] {
            form.listview_set_column_width(list, 0, 170);
        }
        let mods: Vec<ListRow> = list_child_dirs(&new_mods)
            .into_iter()
            .filter(|name| new_mods.join(name).join("modtool.tag").is_file())
            .map(|name| {
                let kind = mod_read_tag(&new_mods.join(&name));
                ListRow {
                    cells: vec![name, kind],
                    icon: Some("lv_mod.bmp"),
                    color: None,
                }
            })
            .collect();
        fill_list(&form, resources, MODS, &mods);
        form.listview_select(MODS, 0);
        let mut dialog = Self {
            form,
            messages: Messages::new(resources, lang, silent),
            new_mods,
            shown: String::new(),
            resources: resources.clone(),
            lang,
            help: None,
        };
        dialog.show_guids();
        dialog.show_doubles();
        dialog.form.listview_select(GUIDS, 0);
        Ok(dialog)
    }

    /// `REFRESHGUIDLISTVIEW` (67813): GUIDs of the selected mod.
    fn show_guids(&mut self) {
        let Some(name) = selected_names(&self.form, MODS).into_iter().next() else {
            return;
        };
        let title = format!("{} {name}", translate(self.lang, "GUIDs used in"));
        self.form.set_text("$LBLGUIDS", &title);
        // Mods without objects (trade routes, fertility) have no assets.xml.
        let guids = mod_guids(&self.new_mods.join(&name)).unwrap_or_default();
        let rows: Vec<ListRow> = guids
            .into_iter()
            .map(|(guid, field)| {
                let used = match field {
                    GuidField::StandardGuid => "GUID",
                    GuidField::InfoDescription => "Desc",
                };
                ListRow {
                    cells: vec![guid.to_string(), used.to_owned()],
                    ..ListRow::default()
                }
            })
            .collect();
        fill_list(&self.form, &self.resources, GUIDS, &rows);
        self.shown = name;
    }

    /// `SCANDOUBLEGUIDS` (68018): GUIDs that are used twice.
    fn show_doubles(&self) {
        let scan = scan_double_guids(&self.new_mods);
        for warning in &scan.warnings {
            eprintln!("warning: {warning}");
        }
        self.form.listview_clear(DOUBLES);
        for double in &scan.duplicate_guids {
            self.form.listview_add_row(
                DOUBLES,
                &[
                    double.mod_name.clone(),
                    double.guid.to_string(),
                    double.first_mod.clone(),
                ],
            );
        }
        let found = !scan.duplicate_guids.is_empty();
        self.form.set_enabled_var("$BTFIXMODS", found);
    }

    /// Give the selected GUID the value `new` in all files of its mod
    /// (67947–67965).
    pub fn change_guid(&mut self, new: u32) {
        let Some(old) = selected_names(&self.form, GUIDS).into_iter().next() else {
            return;
        };
        let Ok(old_guid) = old.parse() else {
            return;
        };
        match change_mod_guid(&self.new_mods.join(&self.shown), old_guid, new) {
            Ok(_) => crate::dialogs::add_used_guid(u64::from(new)),
            Err(error) => self.messages.error(self.form.hwnd, &error.to_string()),
        }
        self.show_guids();
        self.show_doubles();
        select_name(&self.form, GUIDS, &new.to_string());
    }

    fn ask_new_guid(&mut self) {
        if selected_names(&self.form, GUIDS).is_empty() {
            return;
        }
        let options = GetUserGuidOptions {
            text: &translate(self.lang, "New GUID:"),
            default: "",
        };
        let guid = get_user_guid(self.form.hwnd, self.lang, &self.resources, &options);
        if let Some(guid) = guid.and_then(|guid| guid.parse().ok()) {
            self.change_guid(guid);
        }
    }

    /// New numbers for GUIDs that are used twice (`FIXDOUBLEGUIDS`, 67993).
    pub fn fix_doubles(&mut self) {
        let hwnd = self.form.hwnd;
        let question = "Correct all double GUIDs? This will change files in new_mods!";
        if !self.messages.ask(hwnd, "", question) {
            return;
        }
        let new_mods = &self.new_mods;
        let result = guids::with_registry(&self.resources, |used| fix_double_guids(new_mods, used));
        match result {
            Ok(report) => {
                for warning in &report.warnings {
                    eprintln!("warning: {warning}");
                }
                let text = format!(
                    "{} {}",
                    report.assignments.len(),
                    translate(self.lang, "double GUIDs fixed")
                );
                self.messages.info(hwnd, &text, 0, COL_BACKCOLOR);
            }
            Err(error) => self.messages.error(hwnd, &error.to_string()),
        }
        self.show_guids();
        self.show_doubles();
    }

    fn click(&mut self, var: &str) -> bool {
        match var {
            "$BTHELPMODMAN" | "$BTHELPMODMAN2" => {
                let hwnd = self.form.hwnd;
                if let Err(error) = show_info_box(
                    &mut self.help,
                    &self.resources,
                    self.lang,
                    "#guidmanager",
                    hwnd,
                ) {
                    self.messages.error(hwnd, &error);
                }
            }
            "$BTCHANGEGUID" => self.ask_new_guid(),
            "$BTFIXMODS" => self.fix_doubles(),
            "$BTCLOSEMODMAN" => {
                close_info_box(&mut self.help);
                return true;
            }
            _ => {}
        }
        false
    }
}

impl ToolDialog for GuidManagerDialog {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        if dispatch_info_box(&mut self.help, event) || event.window() != self.form.hwnd as isize {
            return false;
        }
        match event {
            UiEvent::Close { .. } => return self.click("$BTCLOSEMODMAN"),
            UiEvent::Command { id, code: 0, .. } => {
                return self
                    .form
                    .var_by_control_id(id)
                    .is_some_and(|var| self.click(var));
            }
            UiEvent::Notify { id, code, .. } => match (code, self.form.var_by_control_id(id)) {
                (LVN_ITEMCHANGED, Some(MODS)) => {
                    let selected = selected_names(&self.form, MODS);
                    if selected.first().is_some_and(|name| *name != self.shown) {
                        self.show_guids();
                    }
                }
                (NM_DBLCLK, Some(GUIDS)) => self.ask_new_guid(),
                _ => {}
            },
            _ => {}
        }
        false
    }
}

/// Run the GUID Manager above `parent`.
pub fn guid_manager(parent: HWND, lang: Lang, resources: &Resources) {
    let new_mods = crate::paths::new_mods_dir(resources);
    match GuidManagerDialog::open(parent, lang, resources, new_mods, false) {
        Ok(dialog) => drop(run(dialog, parent, resources)),
        Err(error) => {
            message_box(parent, &error, APP_TITLE, 0x30);
        }
    }
}
