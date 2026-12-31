//! The window of `FILTERXML`.

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;

use super::FilterXmlResult;
use super::presets::{FilterPresets, FilterProperty, mode_command, objects_of_type};
use super::query::find_assets_by_xml;
use crate::editors::object_icon::IconContext;
use crate::ui::form::{COL_BACKCOLOR, COL_BLUE, COL_GREEN, COL_RED, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{NativeForm, UiEvent};
use crate::ui::tool_dialog::{EN_CHANGE, ToolDialog, create_form};
use crate::windows::popups::{Choice, Rows, choose};
use crate::windows::quickload::{
    QuickRequest, editor_files, find_assets, quick_load, write_results,
};

const CHOOSE: &str = "$BTMULTICHOOSE";
/// `DIFFTIMER() > 1000`
const LOOKUP_DELAY: Duration = Duration::from_millis(1000);
const CBN_SELCHANGE: u16 = 1;
/// `$DISPMODE = 7`: the buttons for one editor are outside of the window.
const ALL_EDITORS: i32 = 7;

const BOOL_COMMANDS: &[&str] = &["is true", "is false"];
const GUID_COMMANDS: &[&str] = &[
    "contains",
    "does not contain",
    "is equal to",
    "is not equal to",
];
const INT_COMMANDS: &[&str] = &[
    "is equal to",
    "is not equal to",
    "lesser than",
    "greater than",
];
const TEXT_COMMANDS: &[&str] = GUID_COMMANDS;
/// `$COMMANDS`: the types a preset can have.
const TYPES: [&str; 4] = ["text", "int", "bool", "guid"];

thread_local! {
    /// `$G_FLT_PROPERTY` and `$G_FLT_VALUE` (38319): kept until the end.
    static LAST: RefCell<(usize, String)> = RefCell::new((0, "0".to_owned()));
}

pub(super) struct FilterWindow<'a> {
    form: NativeForm,
    icons: IconContext<'a>,
    messages: Messages,
    presets_file: PathBuf,
    presets: FilterPresets,
    properties: Vec<FilterProperty>,
    /// `$SELECTEDCOMMANDS`
    commands: &'static [&'static str],
    /// `$CURTYPE`: index in [`TYPES`].
    kind: usize,
    /// `$ODICTRESULT`: the objects that fit the value of a GUID search.
    found: Vec<String>,
    old_value: String,
    old_name: String,
    typed: Option<Instant>,
    pub result: FilterXmlResult,
}

impl<'a> FilterWindow<'a> {
    pub fn open(parent: HWND, icons: IconContext<'a>) -> Result<Self, String> {
        let form = create_form("F54", parent, icons.lang, icons.resources)?;
        icons.control_set_image(&form, "$BTQUICK", "bt_arr_right.png");
        let presets_file = crate::program::paths::home(icons.resources).join("res/filter_all.txt");
        if !presets_file.is_file() {
            copy_presets(&icons, "filter_all.txt", &presets_file)?;
        }
        let mut window = Self {
            form,
            icons,
            messages: Messages::new(icons.resources, icons.lang, false),
            presets: FilterPresets::load(&presets_file)?,
            presets_file,
            properties: Vec::new(),
            commands: TEXT_COMMANDS,
            kind: 0,
            found: Vec::new(),
            old_value: String::new(),
            old_name: String::new(),
            typed: None,
            result: FilterXmlResult::Cancelled,
        };
        let (property, value) = LAST.with_borrow(Clone::clone);
        window.fill_properties();
        window.form.comboex_select("$CBPROPERTY", property);
        window.form.set_text("$IVALUE", &value);
        window.show_property();
        window.form.set_focus_var("$IVALUE");
        // The value of the last search counts as typed (71036).
        window.typed = Some(Instant::now());
        Ok(window)
    }

    fn translate(&self, text: &str) -> String {
        translate(self.icons.lang, text)
    }

    /// `FILTERXML_FILLCOMBO` (70711)
    fn fill_properties(&mut self) {
        self.properties = self.presets.entries_for(ALL_EDITORS);
        let names: Vec<String> = self
            .properties
            .iter()
            .map(|property| self.translate(&property.name))
            .collect();
        self.form.comboex_set_items("$CBPROPERTY", &names, Some(0));
    }

    fn property(&self) -> Option<&FilterProperty> {
        self.properties
            .get(self.form.comboex_selected("$CBPROPERTY")?)
    }

    /// `$IDDBLCLK = -330` (70963): set the window up for the chosen property.
    fn show_property(&mut self) {
        let Some(property) = self.property().cloned() else {
            return;
        };
        let form = &self.form;
        form.set_text("$VALDESC", &self.translate(&property.name));
        form.set_text("$IVALUEXML", &property.xml_path);
        let kind = property.kind.to_lowercase();
        let (index, label, commands) = match kind.split('_').next().unwrap_or_default() {
            "text" => (0, "Text", TEXT_COMMANDS),
            "int" => (1, "Number", INT_COMMANDS),
            "bool" => (2, "Boolean", BOOL_COMMANDS),
            "guid" => (3, "GUID", GUID_COMMANDS),
            _ => return,
        };
        let (is_bool, is_guid) = (index == 2, index == 3);
        form.set_text("$VALLABEL", &self.translate(label));
        let names: Vec<String> = commands.iter().map(|name| self.translate(name)).collect();
        form.comboex_set_items("$CBCOMMAND", &names, Some(0));
        if is_bool {
            form.set_text("$IVALUE", "");
        }
        if !is_guid {
            form.set_text("$IVALUELABEL", "");
        }
        form.set_enabled_var("$IVALUE", !is_bool);
        form.set_enabled_var("$IVALUELABEL", is_guid);
        form.set_fg_color_var("$DB", Some(if is_guid { 0 } else { 0x00A0_A0A0 }));
        form.set_visible_var(CHOOSE, is_guid);
        (self.kind, self.commands) = (index, commands);
    }

    fn find(&self, text: &str) -> Vec<String> {
        let library = editor_files(self.icons.resources, "");
        find_assets(&library, self.icons.texts, text, "")
    }

    fn name(&self, guid: &str) -> String {
        self.icons.texts.text_for_id(guid)
    }

    /// Find the object for the number or the name that was typed (71040).
    fn look_up(&mut self) {
        // Kept until a property with an object is chosen.
        if self.kind != 3 {
            return;
        }
        self.typed = None;
        let value = self.form.text("$IVALUE");
        let name = self.form.text("$IVALUELABEL");
        if value != self.old_value {
            self.old_value.clone_from(&value);
            self.found = self.find(&value);
            let first = self.found.first().map(|guid| self.name(guid));
            let tip = if first.is_some() { value.as_str() } else { "" };
            self.form.ensure_tip("$IVALUELABEL", tip);
            let first = first.unwrap_or_default();
            self.form.set_text("$IVALUELABEL", &first);
            self.old_name = first;
        } else if name != self.old_name {
            self.old_name.clone_from(&name);
            self.found = self.find(&name);
            if let Some(first) = self.found.first() {
                self.old_value.clone_from(first);
                self.form.set_text("$IVALUE", first);
                self.form.ensure_tip("$IVALUELABEL", &value);
            } else {
                // 71067
                self.form.ensure_tip("$IVALUE", &value);
            }
            if let [only] = self.found.as_slice() {
                self.old_name = self.name(only);
                self.form.set_text("$IVALUELABEL", &self.old_name);
            }
        }
        self.show_count();
    }

    /// The button says how many objects fit.
    fn show_count(&self) {
        let (text, color) = match self.found.len() {
            0 => ("...".to_owned(), COL_BACKCOLOR),
            1 => ("...".to_owned(), COL_GREEN),
            count => (count.to_string(), COL_RED),
        };
        self.form.set_text(CHOOSE, &text);
        self.form.set_bk_color_var(CHOOSE, Some(color));
    }

    fn set_object(&mut self, guid: &str) {
        self.old_value = guid.to_owned();
        self.old_name = self.name(guid);
        self.form.set_text("$IVALUE", guid);
        self.form.set_text("$IVALUELABEL", &self.old_name);
    }

    /// `$BTMULTICHOOSE` (71141): one of the objects that fit, or any object of
    /// the right type.
    fn choose_object(&mut self) {
        self.typed = None;
        let window = self.form.hwnd;
        if self.found.len() > 1 && self.form.text(CHOOSE) != "..." {
            let picked = choose(
                window,
                &self.icons,
                &Choice {
                    title: &self.translate("Multiple entries"),
                    subtitle: &self.translate("Choose an object"),
                    numsel: -1,
                    size: (400, 400),
                    rows: Rows::Templates,
                    ..Choice::new(&self.found)
                },
            );
            if let Some(guid) = picked.and_then(|guids| guids.into_iter().next()) {
                self.set_object(&guid);
                self.form.set_text(CHOOSE, "...");
                self.form.set_bk_color_var(CHOOSE, Some(COL_BACKCOLOR));
            }
            return;
        }
        let kind = self.property().map(|property| property.kind.clone());
        let filter = objects_of_type(&kind.unwrap_or_default());
        let picked = quick_load(window, &self.icons, &QuickRequest::new(filter, 1));
        if let Some(guid) = picked.first() {
            self.set_object(guid);
            self.form.ensure_tip("$IVALUE", &self.old_name);
            self.form.ensure_tip("$IVALUELABEL", &self.old_name);
        }
    }

    /// `$BTSEARCHXML` (71106)
    fn search(&mut self) -> bool {
        self.typed = None;
        let window = self.form.hwnd;
        let command = self.form.comboex_selected("$CBCOMMAND").unwrap_or(0);
        let command = self.commands.get(command).copied().unwrap_or_default();
        let value = match command {
            "is true" => "1".to_owned(),
            "is false" => "0".to_owned(),
            _ => self.form.text("$IVALUE"),
        };
        let property = self.form.comboex_selected("$CBPROPERTY").unwrap_or(0);
        LAST.set((property, value.clone()));
        let path = format!("Values//{}", self.form.text("$IVALUEXML"));
        let found = {
            let _wait = crate::editors::editor_tools::WaitCursor::new();
            self.icons.loaded.map_or(Ok(Vec::new()), |loaded| {
                let editors = mode_command(ALL_EDITORS);
                find_assets_by_xml(&loaded.document, editors, &path, &value, command)
            })
        };
        let guids = match found {
            Ok(guids) if guids.is_empty() => {
                self.messages
                    .info(window, "No matching assets.", 1000, COL_BLUE);
                return false;
            }
            Ok(guids) => guids,
            Err(error) => {
                eprintln!("warning: {path}: {error}");
                self.messages.info(window, "Bad XML format.", 2000, COL_RED);
                return false;
            }
        };
        let results = "#_gFilter";
        let folder = editor_files(self.icons.resources, results);
        if let Err(error) = write_results(&folder, self.icons.texts, &guids) {
            self.messages.error(window, &error.to_string());
            return false;
        }
        let picked = quick_load(window, &self.icons, &QuickRequest::new(results, 1));
        let Some(guid) = picked.into_iter().next() else {
            return false;
        };
        self.result = FilterXmlResult::OpenAsset(guid);
        true
    }

    /// The menu of `$BTPROPSPOPUP` (71175)
    fn change_presets(&mut self, action: &str) {
        let window = self.form.hwnd;
        let command = mode_command(ALL_EDITORS);
        let path = self.form.text("$IVALUEXML");
        let changed = match action {
            "$M_DEFFLTRESTORE" => {
                if !self.messages.ask(window, "", "Are you sure?") {
                    return;
                }
                copy_presets(&self.icons, "filter_all.Backup", &self.presets_file)
                    .and_then(|()| FilterPresets::load(&self.presets_file))
                    .map(|presets| self.presets = presets)
            }
            "$M_DEFFLTDELETE" => {
                if !self.messages.ask(window, "", "Are you sure?") || self.properties.len() < 2 {
                    return;
                }
                self.presets.delete_preset(command, &path);
                self.presets.save(&self.presets_file)
            }
            "$M_DEFFLTSAVE" => {
                let name = path.split('/').next().unwrap_or_default();
                let Some((name, kind)) = self.messages.prompt_with_list(
                    window,
                    [("Name", name), ("Type", TYPES[self.kind])],
                    &TYPES.map(str::to_owned),
                ) else {
                    return;
                };
                if name.is_empty() {
                    Ok(())
                } else {
                    self.presets.save_preset(command, &path, &name, &kind);
                    self.presets.save(&self.presets_file)
                }
            }
            _ => return,
        };
        if let Err(error) = changed {
            self.messages.error(window, &error);
            return;
        }
        self.fill_properties();
        self.show_property();
        if action == "$M_DEFFLTRESTORE" {
            self.messages.info(window, "Success.", 500, COL_BACKCOLOR);
        }
    }

    fn command(&mut self, var: &str) -> bool {
        match var {
            "$BTSEARCHXML" => return self.search(),
            "$BTCANCEL" => return true,
            "$BTQUICK" => {
                self.result = FilterXmlResult::ImportObject;
                return true;
            }
            CHOOSE => self.choose_object(),
            "$BTPROPSPOPUP" => {
                let chosen = self.form.show_menu_at("$BTPROPSPOPUP", false);
                let action = chosen.and_then(|id| self.form.menu_var_by_id(id));
                if let Some(action) = action.map(str::to_owned) {
                    self.change_presets(&action);
                }
            }
            _ => {}
        }
        false
    }
}

fn copy_presets(
    icons: &IconContext<'_>,
    name: &str,
    target: &std::path::Path,
) -> Result<(), String> {
    let source = icons.resources.res_file(name);
    let source = source.ok_or_else(|| format!("res\\{name} is missing"))?;
    target
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::copy(source, target))
        .map(drop)
        .map_err(|error| format!("{}: {error}", target.display()))
}

impl ToolDialog for FilterWindow<'_> {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Close { .. } => true,
            UiEvent::Key { vk: 0x0D, .. } => self.search(),
            UiEvent::Key { vk: 0x1B, .. } => true,
            UiEvent::Key { vk: 0x09, .. } => {
                self.choose_object();
                false
            }
            UiEvent::Command { id, code, .. } => match self.form.var_by_control_id(id) {
                Some("$CBPROPERTY") => {
                    if code == CBN_SELCHANGE {
                        self.show_property();
                    }
                    false
                }
                Some("$IVALUE" | "$IVALUELABEL") => {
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
            .is_some_and(|typed| typed.elapsed() > LOOKUP_DELAY)
        {
            self.look_up();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::texts::GameTexts;
    use crate::program::resources::Resources;
    use crate::test_drive::{Drive, ENTER, ESCAPE, TAB, then_choose, then_click};
    use crate::ui::form::Lang;

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        std::fs::write(path, text).expect("file");
    }

    #[test]
    fn properties_lookup_and_presets() {
        let dir = tempfile::tempdir().expect("tempdir");
        let presets = ";Product\r\nLevel;StorageLevel;int\r\nCosts;Costs;guid_product\r\nOnly;IsAbstract;bool\r\n";
        write(dir.path().join("shipped/filter_all.txt"), presets);
        write(dir.path().join("shipped/filter_all.Backup"), presets);
        write(
            dir.path().join("EditorFiles/_pProductsRaw/xml.list"),
            "101 [Wood].xml\r\n102 [Woodwork].xml\r\n205 [Fish].xml\r\n",
        );
        let texts = GameTexts::default();
        for (id, text) in [("101", "Wood"), ("102", "Woodwork"), ("205", "Fish")] {
            texts.insert(id, text);
        }
        let mut resources = Resources::default();
        resources.workspace_root = Some(dir.path().to_path_buf());
        resources.res_dir = Some(dir.path().join("shipped"));
        resources.editor_files = Some(dir.path().join("EditorFiles"));
        let object = |guid, level| {
            format!(
                "<Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID></Standard>\
                 <Product><StorageLevel>{level}</StorageLevel></Product></Values></Asset>"
            )
        };
        let xml = [object(101, 3), object(102, 3), object(205, 4)].concat();
        let xml = format!(
            "<AssetList><Groups><Group><Assets>{xml}</Assets></Group></Groups></AssetList>"
        );
        let document = modtool_core::asset_xml::Document::parse(&xml).expect("xml");
        let loaded =
            crate::data::loader::LoadedCatalog::from_document("assets.xml".into(), document);
        let icons = IconContext {
            loaded: Some(&loaded),
            resources: &resources,
            texts: &texts,
            lang: Lang::English,
        };
        let mut window = FilterWindow::open(std::ptr::null_mut(), icons).expect("window");
        assert_eq!(window.form.text("$IVALUEXML"), "StorageLevel");
        assert_eq!(window.form.text("$IVALUE"), "0");
        assert!(window.typed.is_some(), "the first value is looked up, too");
        assert_eq!(window.form.comboex_count("$CBCOMMAND"), 4);

        // Objects by a number
        window.messages = Messages::new(&resources, Lang::English, true);
        window.form.set_text("$IVALUE", "7");
        assert!(!window.press(ENTER));
        assert_eq!(window.messages.last(), Some("No matching assets."));
        window.form.set_text("$IVALUE", "3");
        then_click("$CANCEL");
        assert!(!window.click_on("$BTSEARCHXML"));
        then_choose("$QPICKLIST1", 1);
        assert!(window.click_on("$BTSEARCHXML"));
        assert_eq!(window.result, FilterXmlResult::OpenAsset("102".to_owned()));
        window.form.comboex_select("$CBCOMMAND", 3);
        then_choose("$QPICKLIST1", 0);
        assert!(window.press(ENTER));
        assert_eq!(window.result, FilterXmlResult::OpenAsset("205".to_owned()));
        window.form.set_text("$IVALUEXML", "[");
        assert!(!window.click_on("$BTSEARCHXML"));
        assert_eq!(window.messages.last(), Some("Bad XML format."));
        assert!(window.click_on("$BTQUICK"));
        assert_eq!(window.result, FilterXmlResult::ImportObject);
        assert!(window.click_on("$BTCANCEL") && window.press(ESCAPE) && window.close_window());

        // Yes or no
        window.form.comboex_select("$CBPROPERTY", 2);
        window.changed("$CBPROPERTY", CBN_SELCHANGE);
        assert!(!window.form.is_enabled_var("$IVALUE"));
        assert_eq!(window.form.comboex_count("$CBCOMMAND"), 2);

        window.form.comboex_select("$CBPROPERTY", 1);
        window.changed("$CBPROPERTY", CBN_SELCHANGE);
        assert_eq!(window.kind, 3);
        window.form.set_text("$IVALUELABEL", "wood");
        window.old_value = window.form.text("$IVALUE");
        window.look_up();
        assert_eq!(window.form.text("$IVALUE"), "101");
        assert_eq!(window.form.text(CHOOSE), "2");
        then_choose("$QPICKLIST2", 1);
        assert!(!window.click_on(CHOOSE));
        assert_eq!(window.form.text("$IVALUE"), "102");
        assert_eq!(window.form.text(CHOOSE), "...");
        window.found.clear();
        then_choose("$QPICKLIST1", 0);
        assert!(!window.press(TAB));
        assert_eq!(window.form.text("$IVALUELABEL"), "Fish");
        window.form.set_text("$IVALUE", "101");
        window.type_in("$IVALUELABEL", "wood");
        assert!(window.typed.is_some());
        window.form.set_text("$IVALUE", "102");
        window.look_up();
        assert_eq!(window.form.text("$IVALUELABEL"), "Woodwork");
        assert_eq!(window.form.text(CHOOSE), "...");

        window.messages.answer(Some("My search|guid"));
        window.change_presets("$M_DEFFLTSAVE");
        let saved = std::fs::read_to_string(&window.presets_file).expect("saved");
        assert!(saved.contains("My search;Costs;guid\r\n"), "{saved}");
        let count = window.properties.len();
        window.messages.answer(Some("yes"));
        window.change_presets("$M_DEFFLTDELETE");
        assert_eq!(window.properties.len(), count - 1);
        window.messages.answer(None);
        window.change_presets("$M_DEFFLTRESTORE");
        assert_eq!(window.properties.len(), count - 1);
        window.messages.answer(Some("yes"));
        window.change_presets("$M_DEFFLTRESTORE");
        let restored = std::fs::read_to_string(&window.presets_file).expect("restored");
        assert_eq!(restored, presets);
    }
}
