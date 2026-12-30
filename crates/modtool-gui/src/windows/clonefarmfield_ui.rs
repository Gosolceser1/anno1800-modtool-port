//! Clone a farm field (`CLONEFARMFIELD`, 57950, form F25): the window asks
//! which field and for a name; the Farm editor makes the mod.

use std::path::Path;

use modtool_core::autoit::read_text;
use modtool_features::editors::parse_list_ids;
use windows_sys::Win32::Foundation::HWND;

use crate::data::texts::GameTexts;
use crate::program::app::APP_TITLE;
use crate::program::resources::Resources;
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::Lang;
use crate::ui::messages::Messages;
use crate::ui::native::{NativeForm, UiEvent, message_box};
use crate::ui::tool_dialog::{NM_DBLCLK, ToolDialog, create_form, run};

const LIST: &str = "$LFARMFIELDLIST";

pub struct FarmFieldDialog {
    pub form: NativeForm,
    pub messages: Messages,
    /// The field to clone and the name of the new one.
    pub chosen: Option<(String, String)>,
}

impl FarmFieldDialog {
    /// `silent` records messages instead of showing them (tests).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        texts: &GameTexts,
        editor_files: &Path,
        silent: bool,
    ) -> Result<Self, String> {
        let form = create_form("F25", parent, lang, resources)?;
        form.listview_set_column_width(LIST, 0, 284);
        let fields = read_text(editor_files.join("_tFarmfieldsAll/xml.List")).unwrap_or_default();
        for id in parse_list_ids(&fields) {
            form.listview_add_row(LIST, &[texts.text_for_id(&id), id]);
        }
        Ok(Self {
            form,
            messages: Messages::new(resources, lang, silent),
            chosen: None,
        })
    }

    /// `$BTCLONE` or a double click. Returns `true` once a name was given.
    fn choose(&mut self) -> bool {
        let Some(row) = self.form.listview_selected(LIST) else {
            return false;
        };
        let id = self.form.listview_cell(LIST, row, 1);
        self.chosen = self
            .messages
            .prompt(self.form.hwnd, "Enter Farm Field name", "", false)
            .map(|name| (id, name));
        self.chosen.is_some()
    }
}

impl ToolDialog for FarmFieldDialog {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn desaturate(&self, parent: HWND, resources: &Resources) -> ModalDesaturation {
        ModalDesaturation::fixed(parent, resources, -50, -20)
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        if event.window() != self.form.hwnd as isize {
            return false;
        }
        match event {
            UiEvent::Close { .. } => true,
            UiEvent::Command { id, code: 0, .. } => match self.form.var_by_control_id(id) {
                Some("$BTCLONE") => self.choose(),
                Some("$BTCLOSE") => true,
                _ => false,
            },
            UiEvent::Notify {
                code: NM_DBLCLK, ..
            } => self.choose(),
            _ => false,
        }
    }
}

/// Run the window above the Farm editor. Returns the field and the new name.
pub fn choose_farm_field(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    editor_files: &Path,
) -> Option<(String, String)> {
    match FarmFieldDialog::open(parent, lang, resources, texts, editor_files, false) {
        Ok(dialog) => run(dialog, parent, resources).chosen,
        Err(error) => {
            message_box(parent, &error, APP_TITLE, 0x30);
            None
        }
    }
}
