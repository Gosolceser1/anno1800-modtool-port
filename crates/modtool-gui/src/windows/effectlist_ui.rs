//! The window for own effect lists (`CREATEEFFECTLISTGUI` 68123, form F48)
//! and the contents of effect lists (`TRACELISTFROMLV` 53011).
//!
//! Fixed: "Close" is readable, a list that contains itself does not run
//! forever, and a saved list can be chosen right away.

use modtool_features::object_files::find_by_id;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_core::files::atomic_write;
use modtool_features::item::effect_list_asset;
use modtool_features::settings::Settings;
use modtool_features::translation::{CleanStringMode, clean_string};
use modtool_tools::beautify::beautify_modops;
use windows_sys::Win32::Foundation::HWND;

use crate::data::packaging::{MODTOOL_TAG_FILE, validate_export_modops};
use crate::editors::editor_tools::write_into_object_mod;
use crate::editors::object_icon::IconContext;
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{COL_GREEN, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{NativeForm, UiEvent};
use crate::ui::tool_dialog::{ToolDialog, create_form_with, run_blocking};
use crate::windows::popups::{Choice, choose};
use crate::windows::quickload::{QuickRequest, quick_load};

const LIST: &str = "$LVITEMLIST";
/// 68171
const OBJECTS: &str = "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;_tFactoriesMODs;_tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs";
const EFFECT_LISTS: &str = "#_lEffects";
/// New lists are put behind this one (68075).
const ANCHOR: &str = "6000018";

fn effect_list_file(editor_files: &Path, guid: &str) -> Option<PathBuf> {
    ["_lEffects", "_lEffectsMODs"]
        .iter()
        .find_map(|folder| find_by_id(&editor_files.join(folder), guid, false))
}

/// `//EffectTargetGUIDs/Item/GUID` of an effect list.
fn read_effect_targets(path: &Path) -> Result<Vec<String>, String> {
    let error = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let bytes = fs::read(path).map_err(|problem| error(&problem))?;
    let document = Document::parse_bytes(&bytes).map_err(|problem| error(&problem))?;
    let Some(root) = document.root_element() else {
        return Ok(Vec::new());
    };
    Ok(document
        .descendants_named(root, "EffectTargetGUIDs")
        .flat_map(|pool| document.children_named(pool, "Item"))
        .filter_map(|item| document.child_text(item, "GUID"))
        .map(|guid| guid.trim().to_owned())
        .filter(|guid| !guid.is_empty())
        .collect())
}

/// `TRACELISTFROMLV` (53011): the objects that are meant by `guids`, with the
/// contents of effect lists in place of the lists.
pub fn trace_guid_rows(guids: &[String], editor_files: Option<&Path>) -> Vec<String> {
    /// `TRACELISTRECURSE` (52996); `open` are the lists around this one.
    fn trace(files: Option<&Path>, guid: &str, found: &mut Vec<String>, open: &mut Vec<String>) {
        if guid.is_empty() || open.iter().any(|list| list == guid) {
            return;
        }
        let list = files.and_then(|files| effect_list_file(files, guid));
        let Some(targets) = list.and_then(|list| read_effect_targets(&list).ok()) else {
            found.push(guid.to_owned());
            return;
        };
        open.push(guid.to_owned());
        for target in targets {
            trace(files, &target, found, open);
        }
        open.pop();
    }
    let mut found = Vec::new();
    for guid in guids {
        trace(editor_files, guid.trim(), &mut found, &mut Vec::new());
    }
    found
}

/// `$BTPEEK` (66897): show what target lists contain.
pub(crate) fn show_contents(parent: HWND, context: &IconContext<'_>, guids: &[String]) {
    let found = trace_guid_rows(guids, context.resources.editor_files.as_deref());
    if found.is_empty() {
        return;
    }
    let choice = Choice {
        title: &translate(context.lang, "Target list"),
        subtitle: &translate(context.lang, "Contents"),
        numsel: -1,
        ..Choice::new(&found)
    };
    choose(parent, context, &choice);
}

pub struct EffectListDialog<'a> {
    pub form: NativeForm,
    pub messages: Messages,
    context: IconContext<'a>,
    /// `$GGTARGET`
    new_mods: PathBuf,
    /// `GETFREEGUID`
    free_guid: &'a dyn Fn() -> String,
    /// The GUID of the saved list.
    pub saved: Option<String>,
}

/// Put a list of objects together and save it as a mod; returns its GUID.
pub fn new_effect_list(
    parent: HWND,
    context: &IconContext<'_>,
    free_guid: &dyn Fn() -> String,
) -> Option<String> {
    match EffectListDialog::open(parent, context, free_guid) {
        Ok(dialog) => {
            let blocked = ModalDesaturation::fixed(parent, context.resources, -50, -25);
            run_blocking(dialog, parent, blocked).saved
        }
        Err(error) => {
            eprintln!("warning: CREATEEFFECTLISTGUI: {error}");
            None
        }
    }
}

impl<'a> EffectListDialog<'a> {
    pub fn open(
        parent: HWND,
        context: &IconContext<'a>,
        free_guid: &'a dyn Fn() -> String,
    ) -> Result<Self, String> {
        let mut controls = crate::tables::form("F48")
            .ok_or("form F48 is not defined")?
            .controls
            .to_vec();
        for control in &mut controls {
            if control.var == "$BTCLOSELIST" {
                // With BS_BITMAP its text would be invisible.
                control.style_value = 0;
            }
        }
        let controls = Some(&*controls.leak());
        let (resources, lang) = (context.resources, context.lang);
        let form = create_form_with("F48", controls, parent, lang, resources)?;
        form.listview_set_column_width(LIST, 0, 200);
        Ok(Self {
            form,
            messages: Messages::new(resources, lang, false),
            context: *context,
            new_mods: crate::program::paths::new_mods_dir(resources),
            free_guid,
            saved: None,
        })
    }

    fn pick(&self, filter: &str, tag: i32, multi: bool) -> Vec<String> {
        let request = QuickRequest {
            multi,
            ..QuickRequest::new(filter, tag)
        };
        quick_load(self.form.hwnd, &self.context, &request)
    }

    /// `kind` is "LIST" when the object has none.
    fn add_row(&self, guid: &str, kind: &str) {
        let name = self.context.texts.text_for_id(guid);
        let kind = if kind.is_empty() { "LIST" } else { kind };
        let row = [name, kind.to_owned(), guid.to_owned()];
        self.form.listview_add_row(LIST, &row);
    }

    /// `$BTADDTOLIST` and `$BTADDLIST`: objects or other lists.
    pub fn add_objects(&self, guids: &[String]) {
        for guid in guids {
            self.add_row(guid, &self.context.region_of(guid));
        }
    }

    /// `$BTLOADLIST`: what another list contains.
    pub fn add_contents(&mut self, list: &str) {
        let files = self.context.resources.editor_files.as_deref();
        let Some(file) = files.and_then(|files| effect_list_file(files, list)) else {
            return;
        };
        match read_effect_targets(&file) {
            Ok(targets) => {
                for guid in targets {
                    self.add_row(&guid, &self.context.item_rarity(&guid));
                }
            }
            Err(error) => self.messages.error(self.form.hwnd, &error),
        }
    }

    fn guids(&self, rows: impl IntoIterator<Item = usize>) -> Vec<String> {
        rows.into_iter()
            .map(|row| self.form.listview_cell(LIST, row, 2))
            .collect()
    }

    /// The selected rows, or all.
    fn show_contents(&self) {
        let mut rows = self.form.listview_selected_rows(LIST);
        if rows.is_empty() {
            rows = (0..self.form.listview_count(LIST)).collect();
        }
        show_contents(self.form.hwnd, &self.context, &self.guids(rows));
    }

    /// `$BTSAVELIST`; returns whether the window is finished.
    fn save(&mut self) -> bool {
        let guids = self.guids(0..self.form.listview_count(LIST));
        if guids.is_empty() {
            return false;
        }
        let window = self.form.hwnd;
        let Some(name) = self.messages.prompt(window, "List Name", "", false) else {
            return false;
        };
        self.messages.busy(window, "Saving...", COL_GREEN);
        match self.create_mod(&name, &guids) {
            Ok(guid) => {
                self.messages.info(window, "Success.", 800, COL_GREEN);
                self.saved = Some(guid);
                true
            }
            Err(error) => {
                let text = format!("{}: {error}", translate(self.context.lang, "Illegal name"));
                self.messages.error(window, &text);
                false
            }
        }
    }

    /// `EFFECTLISTTOARRAY` (68054): the mod `lst_<name>` with the list, and its
    /// file in `EditorFiles`, where the object picker finds it.
    fn create_mod(&self, name: &str, guids: &[String]) -> Result<String, String> {
        let IconContext {
            resources, texts, ..
        } = self.context;
        let clean = clean_string(name, CleanStringMode::Lower);
        let guid = (self.free_guid)();
        let asset = effect_list_asset(&guid, name, guids).map_err(|error| error.to_string())?;
        let modops = beautify_modops(&format!(
            "<ModOps><ModOp GUID=\"{ANCHOR}\" Type=\"{}\">{asset}</ModOp></ModOps>",
            modtool_core::modop_type::ADD_NEXT_SIBLING
        ))
        .map_err(|error| error.to_string())?;
        validate_export_modops(&modops)?;
        let settings = Settings::load(&crate::program::paths::home(resources));
        let first = settings.is_ok_and(|load| load.settings.modtool_first);
        let folder = format!(
            "{}lst_{clean}",
            modtool_features::export::sorter_prefix(first)
        );
        let folder = self.new_mods.join(folder);
        write_into_object_mod(&folder, "Effect list", modops.as_bytes(), &guid, name, &[])?;
        // 68115: no empty line at the end, unlike CREATEMODROOT.
        fs::write(
            folder.join(MODTOOL_TAG_FILE),
            "[ModTool]\r\nEffect list\r\n",
        )
        .map_err(|error| format!("{MODTOOL_TAG_FILE}: {error}"))?;
        if let Some(files) = &resources.editor_files {
            let file = format!("{guid} [{clean}_MOD].xml");
            for folder in ["_tAll", "_lEffectsMODs", "_lEffects"] {
                add_object_file(&files.join(folder), &file, &modops)
                    .map_err(|error| format!("{folder}\\{file}: {error}"))?;
            }
        }
        texts.insert(&guid, name);
        Ok(guid)
    }
}

/// Write `text` as `folder\file` and add it to the list of the folder.
fn add_object_file(folder: &Path, file: &str, text: &str) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    atomic_write(&folder.join(file), text.as_bytes())?;
    let list = folder.join("xml.List");
    if list.is_file() {
        let old = fs::read(&list)?;
        let line_end = if old.is_empty() || old.ends_with(b"\n") {
            ""
        } else {
            "\r\n"
        };
        let mut list = fs::OpenOptions::new().append(true).open(list)?;
        write!(list, "{line_end}{file}\r\n")?;
    }
    Ok(())
}

impl ToolDialog for EffectListDialog<'_> {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        let var = match event {
            UiEvent::Close { .. } | UiEvent::Key { vk: 0x1B, .. } => return true,
            UiEvent::Command { id, code: 0, .. } => self.form.var_by_control_id(id),
            _ => None,
        };
        match var {
            Some("$BTADDTOLIST") => self.add_objects(&self.pick(OBJECTS, 1, true)),
            Some("$BTADDLIST") => self.add_objects(&self.pick(EFFECT_LISTS, 1, false)),
            Some("$BTLOADLIST") => {
                if let Some(list) = self.pick(EFFECT_LISTS, -1, false).pop() {
                    self.add_contents(&list);
                }
            }
            Some("$BTPEEKLIST") => self.show_contents(),
            Some("$BTDELFROMLIST") => self.form.listview_delete_selected(LIST),
            Some("$BTCLEARLIST") => self.form.listview_clear(LIST),
            Some("$BTSAVELIST") => return self.save(),
            Some("$BTCLOSELIST") => return true,
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::texts::GameTexts;
    use crate::program::resources::Resources;
    use crate::ui::form::Lang;

    fn write_list(files: &Path, file: &str, targets: &[&str]) {
        let items: String = targets
            .iter()
            .map(|guid| format!("<Item><GUID>{guid}</GUID></Item>"))
            .collect();
        let path = files.join(file);
        fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        let xml = format!("<Asset><EffectTargetGUIDs>{items}</EffectTargetGUIDs></Asset>");
        fs::write(path, xml).expect("list");
    }

    fn guids(list: &[&str]) -> Vec<String> {
        list.iter().map(|guid| (*guid).to_owned()).collect()
    }

    #[test]
    fn lists_are_replaced_by_their_contents() {
        let dir = tempfile::tempdir().expect("tempdir");
        let files = dir.path();
        write_list(files, r"_lEffects\500 [Farms].xml", &["101", "202"]);
        write_list(files, r"_lEffectsMODs\600 [Mod].xml", &["101"]);
        write_list(files, r"_lEffects\800 [Outer].xml", &["500", "101"]);
        write_list(files, r"_lEffects\910 [A].xml", &["911", "101"]);
        write_list(files, r"_lEffects\911 [B].xml", &["910", "202"]);
        write_list(files, r"_lEffects\920 [Empty].xml", &[]);
        for (rows, expected) in [
            (guids(&["500"]), guids(&["101", "202"])),
            (guids(&["800", "202"]), guids(&["101", "202", "101", "202"])),
            (guids(&["600", "", "7"]), guids(&["101", "7"])),
            (guids(&["910"]), guids(&["202", "101"])),
            (guids(&["920"]), guids(&[])),
        ] {
            assert_eq!(trace_guid_rows(&rows, Some(files)), expected, "{rows:?}");
        }
        assert_eq!(trace_guid_rows(&guids(&["500"]), None), ["500"]);
    }

    #[test]
    fn a_saved_list_is_a_mod_and_can_be_chosen() {
        let dir = tempfile::tempdir().expect("tempdir");
        let files = dir.path().join("EditorFiles");
        write_list(&files, r"_lEffects\500 [Farms].xml", &["101", "202"]);
        fs::write(files.join(r"_lEffects\xml.List"), "500 [Farms].xml").expect("list");
        let mut resources = Resources::discover(None, None, None, None, None);
        resources.editor_files = Some(files.clone());
        let texts = GameTexts::default();
        let context = IconContext {
            loaded: None,
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let free_guid = || "1400000077".to_owned();
        let mut dialog =
            EffectListDialog::open(std::ptr::null_mut(), &context, &free_guid).expect("window");
        dialog.messages = Messages::new(&resources, Lang::English, true);
        dialog.new_mods = dir.path().join("new_mods");
        assert!(!dialog.save(), "there is nothing to save");
        dialog.add_contents("500");
        dialog.add_objects(&guids(&["500"]));
        assert_eq!(dialog.form.listview_count(LIST), 3);
        assert_eq!(dialog.form.listview_cell(LIST, 0, 1), "LIST");
        dialog.messages.answer(Some("My List"));
        assert!(dialog.save());
        assert_eq!(dialog.saved.as_deref(), Some("1400000077"));
        assert_eq!(texts.text_for_id("1400000077"), "My List");

        let folder = fs::read_dir(&dialog.new_mods).expect("mods").next();
        let folder = folder.expect("mod").expect("mod").path();
        assert!(folder.to_string_lossy().ends_with("lst_my_list"));
        let assets = folder.join("data/config/export/main/asset/assets.xml");
        let assets = fs::read_to_string(assets).expect("assets");
        assert!(assets.contains("<Name>my_list</Name>"), "{assets}");
        assert!(assets.contains("Type=\"addNextSibling\""), "{assets}");
        let tag = fs::read_to_string(folder.join("modtool.tag")).expect("tag");
        assert_eq!(tag, "[ModTool]\r\nEffect list\r\n");
        for folder in ["_lEffectsMODs", "_lEffects", "_tAll"] {
            let copy = files.join(folder).join("1400000077 [my_list_MOD].xml");
            assert_eq!(fs::read_to_string(&copy).expect("copy"), assets, "{folder}");
            let mut targets = read_effect_targets(&copy).expect("targets");
            targets.sort();
            assert_eq!(targets, ["101", "202", "500"]);
        }
        let list = fs::read_to_string(files.join(r"_lEffects\xml.List")).expect("list");
        assert_eq!(list, "500 [Farms].xml\r\n1400000077 [my_list_MOD].xml\r\n");
        // 68065: other files of an older list of that name stay.
        fs::write(folder.join("notes.txt"), "mine").expect("notes");
        dialog.messages.answer(Some("My List"));
        assert!(dialog.save());
        assert_eq!(
            fs::read_to_string(folder.join("notes.txt")).expect("kept"),
            "mine"
        );
    }
}
