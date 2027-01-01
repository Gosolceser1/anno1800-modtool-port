//! Tool windows and folder helpers used by every editor.

use std::fs;
use std::path::Path;

use modtool_anno::splitter::serialize_asset_xml;
use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::settings::Settings;
use modtool_features::translation::{GameTextDictionary, SaveLanguageInput};
use windows_sys::Win32::Foundation::HWND;

use crate::data::loader::LoadedCatalog;
use crate::data::packaging::{ASSETS_XML_RELATIVE_PATH, MODTOOL_TAG_FILE};
use crate::data::texts::GameTexts;
use crate::editors::object_icon::{DEFAULT_BACKDROP, IconContext};
use crate::program::app::APP_TITLE;
use crate::program::resources::Resources;
use crate::ui::form::{COL_BLUE, COL_GREEN, COL_RED, Lang, translate};
use crate::ui::list_order::compare_names;
use crate::ui::native::{NativeForm, message_box};
use crate::windows::popups::Choice;

/// What a tool window needs from the editor that opens it.
pub(crate) struct Tools<'a> {
    pub hwnd: HWND,
    pub lang: Lang,
    pub resources: &'a Resources,
    pub texts: &'a GameTexts,
    pub loaded: Option<&'a LoadedCatalog>,
}

impl Tools<'_> {
    /// Writable sandbox root for the tool dialogs (`@ScriptDir` equivalent;
    /// never the read-only shipped `ModTool_5.5/ModTool` tree).
    pub(crate) fn tool_sandbox_root(&self) -> std::path::PathBuf {
        crate::program::paths::home(self.resources)
    }

    /// Tools menu "Asset Splitter"
    pub(crate) fn open_splitter_dialog(&self) {
        crate::windows::split_ui::open_splitter(self.hwnd, self.lang, self.resources);
    }

    /// MOD Manager (`$M_DEFMODMAN`) and MOD Composer (`$M_DEFCOMPOSE`); each has
    /// a button that opens the other one. Returns the mods that the composer
    /// wrote to `new_mods`.
    pub(crate) fn open_mod_tools_dialog(&self, start_manager: bool) -> Vec<String> {
        let mut unpacked = Vec::new();
        let mut show_manager = start_manager;
        loop {
            let manager = mod_tools_manager(self.resources);
            let go_on = if show_manager {
                crate::windows::modman_ui::mod_manager(
                    self.hwnd,
                    self.lang,
                    self.resources,
                    manager,
                )
            } else {
                let (go_on, mods) = crate::windows::composer_ui::mod_composer(
                    self.hwnd,
                    self.lang,
                    self.resources,
                    manager,
                );
                unpacked.extend(mods);
                go_on
            };
            if !go_on {
                return unpacked;
            }
            show_manager = !show_manager;
        }
    }

    /// Tools menu `$M_DEFGUIDMGR`: native `CREATEGUIDMGR` (F47, 67854–67975).
    pub(crate) fn open_guid_manager_dialog(&self) {
        crate::windows::guid_ui::guid_manager(self.hwnd, self.lang, self.resources);
    }

    /// Ignore mods (`$M_IGNOREMODS`). `true` when the construction menu may have
    /// changed.
    pub(crate) fn open_ignore_mods(&self) -> bool {
        crate::windows::ignore_ui::ignore_mods(self.hwnd, self.lang, self.resources)
    }

    /// Tools menu `$M_DEFGLOBAL`: native `CREATEGLOBALGUI` (F43, 65044–65471).
    pub(crate) fn open_global_settings_dialog(&self) {
        let icons = IconContext {
            loaded: self.loaded,
            resources: self.resources,
            texts: self.texts,
            lang: self.lang,
        };
        crate::program::settings::edit_start_options(self.hwnd, &icons);
    }

    /// Tools menu `$M_DEFFERTILITY`: native `CREATEFERTILITYGUI` (F29,
    /// 58707–58795).
    pub(crate) fn open_fertility_dialog(&self) {
        crate::windows::fertility_ui::edit_fertilities(self.hwnd, self.lang, self.resources);
    }

    /// Emergency trigger (`$M_DEFEMERGENCY`).
    pub(crate) fn open_emergency_dialog(&self) {
        crate::windows::emergency_ui::emergency_trigger(
            self.hwnd,
            self.lang,
            self.resources,
            self.texts,
            self.loaded,
        );
    }

    /// Tools menu/button `$BTTRANS`: native `GUITRANSLATOR` (F56, 74582–74710).
    /// `local/trans_<suffix>.xml` is created under the writable
    /// `<settings-app-root>/translator` sandbox; the shipped `res/trans_ger.xml`
    /// seed is only read. Returns whether texts changed; the caller then
    /// reopens its window with the new texts (`SETLANG`).
    #[must_use]
    pub(crate) fn open_translator_dialog(&self) -> bool {
        let app_dir = self.tool_sandbox_root();
        let options = crate::windows::translator_ui::TranslatorOptions::new(&app_dir);
        match crate::windows::translator_ui::gui_translator(
            self.hwnd,
            self.lang,
            self.resources,
            &options,
        ) {
            Ok(outcome) => {
                if outcome.changed {
                    crate::ui::form::load_user_translations(&app_dir);
                    // It has the old texts (52970).
                    crate::windows::help::close();
                }
                outcome.changed
            }
            Err(error) => {
                message_box(
                    self.hwnd,
                    &format!("Could not open the translation editor: {error}"),
                    APP_TITLE,
                    0x30,
                );
                false
            }
        }
    }

    /// Tools menu `$M_DEFICONLIB`: native `GENICONLIB` (52234-52237).
    pub(crate) fn open_icon_library_dialog(&self) {
        let created = crate::windows::icon_ui::select_and_create_icon_library(
            self.hwnd,
            self.lang,
            self.resources,
            &self.resources.icon_library(),
        );
        if created {
            self.info(&translate(self.lang, "Success."), 800, COL_GREEN);
        }
    }

    /// `QREFRESHLIST` (46973) for a list of an editor: the objects in some
    /// `EditorFiles` folders as `Name|GUID` rows.
    pub(crate) fn show_folders(&self, form: &NativeForm, list: &str, folders: &[&str]) {
        form.listview_clear(list);
        self.add_folders(form, list, folders, "");
    }

    /// `QREFRESHLIST` with `$RESET = 0`: objects that are already listed are
    /// skipped; `only` limits them to rows that contain this text.
    pub(crate) fn add_folders(&self, form: &NativeForm, list: &str, folders: &[&str], only: &str) {
        let only = only.to_lowercase();
        let known: Vec<String> = (0..form.listview_count(list))
            .map(|row| form.listview_cell(list, row, 1))
            .collect();
        let _wait = WaitCursor::new();
        let hide = crate::windows::quickload::hide_unsupported(self.resources);
        let compatible = self.resources.compatibility();
        let mut rows: Vec<[String; 2]> = Vec::new();
        for folder in folders {
            let Some(folder) = self
                .resources
                .editor_files
                .as_ref()
                .map(|root| root.join(folder))
            else {
                continue;
            };
            for file in listed_files(&folder) {
                let Some((guid, name)) = crate::editors::product::parse_list_file_name(&file)
                else {
                    continue;
                };
                if hide && !compatible.is_compatible(&guid)
                    || known.contains(&guid)
                    || rows.iter().any(|row| row[1] == guid)
                {
                    continue;
                }
                let mut text = if self.texts.contains(&guid) {
                    self.texts.text_for_id(&guid)
                } else {
                    name
                };
                if is_mod_guid(&guid) {
                    text.push_str(" (MOD)");
                }
                if format!("{text}->{guid}").to_lowercase().contains(&only) {
                    rows.push([text, guid]);
                }
            }
        }
        rows.sort_by(|first, second| compare_names(&first[0], &second[0]));
        form.listview_clear_row_colors(list);
        for row in &rows {
            form.listview_add_row(list, row);
        }
        // UPDATELVICONS (43104)
        for index in 0..form.listview_count(list) {
            let guid = form.listview_cell(list, index, 1);
            if !compatible.is_compatible(&guid) {
                form.listview_set_row_color(list, index, 14_721_184);
            } else if is_mod_guid(&guid) {
                form.listview_set_row_color(list, index, 13_693_136);
            }
        }
    }

    /// `SHOWINFOMSG("", $TEXT, $CLOSE, $COLOR)` (55416): closes by itself
    /// after `close_ms`; 0 waits for OK.
    pub(crate) fn info(&self, text: &str, close_ms: u32, color: u32) {
        let options = crate::windows::popups::InfoMsgOptions {
            text: text.to_owned(),
            close_ms,
            color,
            parent: Some(self.hwnd),
            ..Default::default()
        };
        crate::windows::popups::run_info_msg(self.hwnd, &options, self.resources);
    }

    /// `SHOWINFOMSG("", $TEXT, 0, $COLOR, 1)`, e.g. "Saving...": stays until
    /// the returned value is dropped.
    pub(crate) fn busy(&self, text: &str, color: u32) -> Option<crate::windows::popups::InfoMsg> {
        let options = crate::windows::popups::InfoMsgOptions {
            text: text.to_owned(),
            color,
            forget: true,
            parent: Some(self.hwnd),
            ..Default::default()
        };
        let message = crate::windows::popups::InfoMsg::open(&options, self.resources).ok()?;
        unsafe {
            windows_sys::Win32::Graphics::Gdi::UpdateWindow(message.hwnd());
        }
        Some(message)
    }

    /// `YESNO("", $TEXT)` = yes.
    pub(crate) fn ask(&self, text: &str) -> bool {
        const YES_NO: u32 = 0x24;
        const ID_YES: i32 = 6;
        message_box(self.hwnd, text, APP_TITLE, YES_NO) == ID_YES
    }

    pub(crate) fn settings(&self) -> modtool_features::settings::Settings {
        modtool_features::settings::Settings::load(&crate::program::paths::home(self.resources))
            .map(|load| load.settings)
            .unwrap_or_default()
    }

    /// `ASKAUTOINSTALL` (58842) for a finished mod folder. Without a configured
    /// game folder there is nothing to install to.
    pub(crate) fn ask_auto_install(&self, folder: &std::path::Path) {
        if crate::program::paths::install_dir(self.resources).is_none() {
            return;
        }
        if self.settings().auto_install
            || self.ask(&crate::ui::form::translate(self.lang, "Install MOD?"))
        {
            self.install_mod(folder);
        }
    }

    /// `AUTOINSTALL` (54390): copy a finished mod folder to the game.
    pub(crate) fn install_mod(&self, folder: &std::path::Path) {
        use modtool_mods::store::{CollisionPolicy, InstallRequest, ModStore};
        let Some(mods) = crate::program::paths::install_dir(self.resources) else {
            return;
        };
        let request = InstallRequest::new(folder)
            .with_name(folder.file_name().unwrap_or_default().to_string_lossy())
            .with_collision(if self.settings().backup_mods {
                CollisionPolicy::Backup
            } else {
                CollisionPolicy::Replace
            });
        match ModStore::new(&mods).install(&request) {
            Ok(_) => {
                let text = crate::ui::form::translate(self.lang, "MOD installed.");
                crate::ui::native::status(&text, 2000);
                self.info(&text, 1000, COL_BLUE);
            }
            Err(error) => {
                eprintln!("warning: {error}");
                crate::ui::native::status(
                    &crate::ui::form::translate(self.lang, "MOD NOT installed."),
                    2000,
                );
                let text = crate::ui::form::translate(self.lang, "Error installing MOD!");
                self.info(&text, 1600, COL_RED);
            }
        }
    }

    /// `QUICKCHOICE` (45681): the chosen GUIDs, `None` when cancelled.
    pub(crate) fn choose(&self, choice: &Choice<'_>) -> Option<Vec<String>> {
        crate::windows::popups::choose(self.hwnd, &self.icons(), choice)
    }

    /// `QUICKCHOICE` with the lines of an id file: `Temp\freeAreaTypes.cache`
    /// or one of `res\cache`.
    pub(crate) fn choose_from_cache(&self, title: &str, file: &str) -> Option<String> {
        let home = crate::program::paths::home(self.resources);
        let shipped = self.resources.res_dir.as_ref();
        let text = [
            Some(home.join("Temp")),
            Some(home.join("res").join("cache")),
            shipped.map(|folder| folder.join("cache")),
        ]
        .into_iter()
        .flatten()
        .find_map(|folder| modtool_core::autoit::read_text(folder.join(file)).ok())?;
        let lines: Vec<String> = text
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        let choice = Choice {
            title: &translate(self.lang, title),
            subtitle: &translate(self.lang, "Choose"),
            ..Choice::new(&lines)
        };
        self.choose(&choice)?.pop()
    }

    pub(crate) fn icons(&self) -> IconContext<'_> {
        IconContext {
            loaded: self.loaded,
            resources: self.resources,
            texts: self.texts,
            lang: self.lang,
        }
    }
}

/// A separate copy of an asset to edit (`Temp\export\current\assets.xml`): the
/// merged `EditorFiles\_tAll` file or, without it, the catalog entry.
pub(crate) fn asset_copy(loaded: &LoadedCatalog, guid: &str) -> Result<(Document, NodeId), String> {
    let node = loaded
        .find_object(guid)
        .and_then(|record| {
            loaded
                .index
                .node_for_record(record, &loaded.catalog.assets[record])
        })
        .ok_or_else(|| format!("FileNameFromID: {guid}"))?;
    let xml = serialize_asset_xml(&loaded.document, node).map_err(|error| error.to_string())?;
    let document = Document::parse(&xml).map_err(|error| error.to_string())?;
    let node = document
        .root_element()
        .ok_or_else(|| "empty asset".to_owned())?;
    Ok((document, node))
}

/// `Temp\export\current\assets.xml`, the file `$BTFINDER` opens in the text
/// editor.
fn current_asset_xml(guid: &str, asset_xml: &str) -> String {
    format!(
        "<ModOps>\r\n<ModOp GUID='{guid}' Type=\"{}\" Path=\"/\">\r\n{asset_xml}\r\n</ModOp>\r\n</ModOps>\r\n",
        modtool_core::modop_type::REPLACE
    )
}

pub(crate) fn write_current_asset(resources: &Resources, guid: &str, asset_xml: &str) {
    if !crate::program::paths::uses_home() {
        return;
    }
    let folder = crate::program::paths::home(resources).join("Temp/export/current");
    let xml = current_asset_xml(guid, asset_xml);
    if let Err(error) =
        fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join("assets.xml"), xml))
    {
        eprintln!("warning: {}: {error}", folder.display());
    }
}

/// The `<Asset>` in `Temp\export\current\assets.xml`. Saving starts from it
/// (56030, 56371, 59418), so changes made in the text editor are kept.
pub(crate) fn read_current_asset(resources: &Resources) -> Option<String> {
    if !crate::program::paths::uses_home() {
        return None;
    }
    let path = crate::program::paths::home(resources).join("Temp/export/current/assets.xml");
    asset_in_file(&path)
}

fn asset_in_file(path: &Path) -> Option<String> {
    let document = Document::parse(&modtool_core::autoit::read_text(path).ok()?).ok()?;
    let root = document.root_element()?;
    let asset = document.descendants_named(root, "Asset").next()?;
    serialize_asset_xml(&document, asset).ok()
}

/// `GETMODELID` (47529): the first asset, in the order of the `_tAll` file
/// names, that uses this model file. Objects that have it only as a further model or in an
/// effect come last: the original takes them too and then saves their first model.
pub(crate) fn model_guid_for_file(
    loaded: &LoadedCatalog,
    editor_files: Option<&Path>,
    filename: &str,
) -> Option<String> {
    let mut guids: Vec<_> = loaded.model_users(filename).iter().collect();
    guids.sort_by_key(|user| (!user.first, format!("{} [", user.guid)));
    let guids: Vec<&String> = guids.into_iter().map(|user| &user.guid).collect();
    guids
        .iter()
        .find(|guid| {
            editor_files.is_some_and(|files| {
                crate::data::load_helpers::object_file(files, guid, false).is_some()
            })
        })
        .or(guids.first())
        .map(|guid| (*guid).clone())
}

/// A mod with one cloned object (`MODCLONE` 57907): the folders of
/// `CREATEMODROOT` (55975–55984), `assets.xml`, `modtool.tag` and the language files
/// with its name and `texts`. An older mod of that name is replaced. Returns
/// the files written.
///
/// The tag is the one `CREATEMODTAG` (69447) writes: the type and the numbers
/// of the mod's objects. The original's call (57941) leaves out the `SORTER()`
/// of the folder it has just made (57912), so with "ModTool first" on its tag
/// stays without both.
pub(crate) fn write_object_mod(
    mod_dir: &Path,
    mod_type: &str,
    xml: &[u8],
    guid: &str,
    name: &str,
    texts: &[(&str, &str)],
) -> Result<Vec<String>, String> {
    if mod_dir.is_dir() {
        fs::remove_dir_all(mod_dir)
            .map_err(|error| format!("cannot write {}: {error}", mod_dir.display()))?;
    }
    write_into_object_mod(mod_dir, mod_type, xml, guid, name, texts)
}

/// Like [`write_object_mod`], but other files of an older mod of that name
/// stay (`EFFECTLISTTOARRAY` 68065 only creates the folder).
pub(crate) fn write_into_object_mod(
    mod_dir: &Path,
    mod_type: &str,
    xml: &[u8],
    guid: &str,
    name: &str,
    texts: &[(&str, &str)],
) -> Result<Vec<String>, String> {
    let failed =
        |path: &Path, error: std::io::Error| format!("cannot write {}: {error}", path.display());
    if mod_dir.is_file() {
        fs::remove_file(mod_dir).map_err(|error| failed(mod_dir, error))?;
    }
    for folder in [
        "data/config/export/main/asset",
        "data/config/gui",
        "data/modgraphics/icons",
        "data/modgraphics/models",
    ] {
        let folder = mod_dir.join(folder);
        fs::create_dir_all(&folder).map_err(|error| failed(&folder, error))?;
    }
    let mut tag = format!("[ModTool]\r\n{mod_type}\r\n\r\nGUIDs used:\r\n");
    if let Ok(document) = Document::parse_bytes(xml) {
        for used in modtool_features::export::standard_guids_in_document(&document) {
            tag.push_str(&used);
            tag.push_str("\r\n");
        }
    }
    let mut files = vec![
        ASSETS_XML_RELATIVE_PATH.to_owned(),
        MODTOOL_TAG_FILE.to_owned(),
    ];
    for (file, bytes) in files.iter().zip([xml, tag.as_bytes()]) {
        let path = mod_dir.join(file);
        fs::write(&path, bytes).map_err(|error| failed(&path, error))?;
    }
    // SAVELANGUAGES (53899)
    let input = SaveLanguageInput {
        extra_entries: texts,
        ..SaveLanguageInput::new("", name, "0", "0", guid, "0")
    };
    let saved = GameTextDictionary::new()
        .save_languages_in_dir(&mod_dir.join("data/config/gui"), &input)
        .map_err(|error| error.to_string())?;
    files.extend(saved.files.iter().filter_map(|path| {
        let name = path.file_name()?.to_string_lossy();
        Some(format!("data/config/gui/{name}"))
    }));
    files.sort();
    Ok(files)
}

fn is_mod_guid(guid: &str) -> bool {
    modtool_features::editors::autoit_int(guid)
        >= i64::from(modtool_features::export::BASE_GUID_LOWEST)
}

/// The object files of an `EditorFiles` folder: its `xml.List`, else what is
/// in the folder.
pub(crate) fn listed_files(folder: &std::path::Path) -> Vec<String> {
    if let Ok(list) = modtool_core::autoit::read_text(folder.join("xml.List")) {
        return list
            .lines()
            .map(|line| line.trim().to_owned())
            .filter(|line| !line.is_empty())
            .collect();
    }
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.to_ascii_lowercase().ends_with(".xml"))
        .collect()
}

/// `GETUSERVALUE` (70586) for one text; `None` when cancelled.
pub(crate) fn ask_value(
    seam: &mut crate::editors::object_picks::PickerSeam,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    info: &str,
    default: &str,
    centred: bool,
) -> Option<String> {
    match seam.picked.take() {
        Some(value) => Some(value).filter(|value| !value.is_empty()),
        None => crate::windows::popups::ask_value(
            parent, lang, resources, info, default, false, centred,
        ),
    }
}

/// What `SETEXPEDITION` (49320) puts into an expedition slot.
pub(crate) struct ExpeditionPick {
    pub label: String,
    /// `None` for a text the game has no attribute for.
    pub attribute: Option<String>,
    pub amount: &'static str,
}

pub(crate) fn pick_expedition(
    seam: &mut crate::editors::object_picks::PickerSeam,
    tools: &Tools<'_>,
) -> Option<ExpeditionPick> {
    let request = crate::windows::quickload::QuickRequest::new("#_lExpedition", 0);
    let guid = crate::editors::object_picks::pick_quick(
        seam,
        tools.hwnd,
        tools.lang,
        tools.resources,
        tools.loaded,
        tools.texts,
        &request,
    )
    .into_iter()
    .next()?;
    let attribute = crate::editors::product::expedition_attribute_for_guid(&guid);
    let perk = attribute
        .as_ref()
        .is_some_and(|name| name.to_ascii_lowercase().contains("perk"));
    Some(ExpeditionPick {
        label: tools.texts.text_for_id(&guid),
        attribute,
        amount: if perk { "1" } else { "15" },
    })
}

/// The folders with the needs of the residents; the shipped files are copied
/// once.
pub(crate) fn demand_layout(resources: &Resources) -> crate::windows::demand_ui::DemandLayout {
    let root = crate::program::paths::home(resources);
    if let Some(shipped) = resources.editor_files.as_ref() {
        let _ = copy_sandbox_tree(
            &shipped.join("Population"),
            &root.join("EditorFiles").join("Population"),
        );
    }
    crate::windows::demand_ui::DemandLayout::new(root)
}

/// `CURSORWAIT` (69833): busy cursor until this value is dropped.
pub(crate) struct WaitCursor(windows_sys::Win32::UI::WindowsAndMessaging::HCURSOR);

impl WaitCursor {
    pub(crate) fn new() -> Self {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IDC_WAIT, LoadCursorW, SetCursor};
        Self(unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_WAIT)) })
    }
}

impl Drop for WaitCursor {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SetCursor(self.0);
        }
    }
}

/// Ctrl+Shift+T opens the translation panel (`HotKeySet("+^t", GUITRANSLATOR)`,
/// 38281), like a click on `$BTTRANS`.
pub(crate) fn translator_shortcut(form: &NativeForm, vk: u32, ctrl: bool) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_COMMAND};
    let shift = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
    if !(ctrl && shift && vk == u32::from(b'T')) {
        return false;
    }
    let (Some(id), Some(button)) = (
        form.control_id_for_var("$BTTRANS"),
        form.hwnd_by_var("$BTTRANS"),
    ) else {
        return false;
    };
    unsafe { PostMessageW(form.hwnd, WM_COMMAND, id as usize, button as isize) };
    true
}

/// `CHECKKEYBOARD` (52123): F1-F10, Ctrl+O and Ctrl+S need `use_f_keys=1`.
pub(crate) fn shortcut_allowed(resources: &Resources, vk: u32, ctrl: bool) -> bool {
    // Tests press the keys; the setting has its own test.
    crate::program::paths::is_test_run()
        || key_allowed(&crate::program::paths::home(resources), vk, ctrl)
}

fn key_allowed(home: &Path, vk: u32, ctrl: bool) -> bool {
    let shortcut = (0x70..=0x79).contains(&vk) || (ctrl && matches!(vk, 0x4F | 0x53));
    !shortcut || Settings::load(home).is_ok_and(|load| load.settings.use_f_keys)
}

/// Right click on a control (`GUIHANDLERCLICK` 52394), except the build-menu
/// buttons. Returns the controls that were cleared; the editor reads them back.
pub(crate) fn right_click(
    form: &NativeForm,
    icons: &IconContext<'_>,
    appmode: i32,
    target: isize,
) -> Vec<&'static str> {
    let Some(var) = form.var_by_hwnd(target as HWND) else {
        return Vec::new();
    };
    if var == "$BTFINDER" {
        crate::program::settings::choose_text_editor(form.hwnd, icons.lang, icons.resources);
        return Vec::new();
    }
    let cleared = crate::editors::mouse::cleared_by_right_click(appmode, var, shift_pressed());
    for (control, text) in &cleared {
        form.set_text(control, text);
    }
    if !cleared.is_empty()
        && (var.starts_with("$BTINGREDIENT")
            || var.starts_with("$BTMAINTENANCE")
            || var == "$BTOUTPUT")
    {
        icons.set_res_png(form, var, DEFAULT_BACKDROP);
        form.update_tip(var, "");
    }
    cleared.into_iter().map(|(control, _)| control).collect()
}

/// Alt+click on a button (`LOADOBJECTFROMBUTTON` 72090): the object to open.
pub(crate) fn alt_click(
    form: &NativeForm,
    loaded: Option<&LoadedCatalog>,
    target: isize,
) -> Option<String> {
    let var = form.var_by_hwnd(target as HWND)?;
    crate::editors::mouse::object_behind_button(loaded, &form.text(var))
}

/// `ISPRESSED(11)`
pub(crate) fn ctrl_pressed() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL};
    unsafe { GetKeyState(i32::from(VK_CONTROL)) < 0 }
}

/// `ISPRESSED(10)`
pub(crate) fn shift_pressed() -> bool {
    key_pressed(windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT)
}

/// `ISPRESSED(11)`
pub(crate) fn control_pressed() -> bool {
    key_pressed(windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL)
}

fn key_pressed(key: u16) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

/// Whether the left mouse button is held on the control `var`.
pub(crate) fn button_held(form: &NativeForm, var: &str) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, WindowFromPoint};
    let mut point = POINT { x: 0, y: 0 };
    unsafe {
        GetAsyncKeyState(VK_LBUTTON.into()) < 0
            && GetCursorPos(&mut point) != 0
            && form.hwnd_by_var(var) == Some(WindowFromPoint(point))
    }
}

/// The mod folders of ModTool and the game with the user's load order.
pub(crate) fn mod_tools_manager(resources: &Resources) -> modtool_features::modmanager::ModManager {
    let home = crate::program::paths::home(resources);
    let settings = modtool_features::settings::Settings::load(&home)
        .map(|load| load.settings)
        .unwrap_or_default();
    modtool_features::modmanager::ModManager::new(&home, crate::program::paths::game_dir(resources))
        .with_new_mods_dir(crate::program::paths::new_mods_dir(resources))
        .with_modtool_first(settings.modtool_first)
}

/// Recursive copy used to seed the writable tool sandbox from read-only
/// shipped resources. Never overwrites existing sandbox files.
pub(crate) fn copy_sandbox_tree(
    source: &std::path::Path,
    target: &std::path::Path,
) -> std::io::Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_sandbox_tree(&from, &to)?;
        } else if entry.file_type()?.is_file() && !to.exists() {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Writable working `EditorFiles` root for `FINDTRIGGERS` / `IMPORTTRIGGERS`:
/// `<home>/trigger-work/EditorFiles` seeded with the small
/// read-only caches from the shipped `EditorFiles` (`Trigger/`, `_lAssets/`,
/// `_lAssets_Items/` and [`KEPT_TRIGGERS`]). Cache writes (`SAVETRIGGERS`) therefore land
/// in the sandbox, never in `ModTool_5.5/`.
pub(crate) fn trigger_editor_files(resources: &Resources) -> Option<std::path::PathBuf> {
    let shipped = resources.editor_files.as_ref()?;
    let root = crate::program::paths::home(resources).join("EditorFiles");
    for relative in ["Trigger", "_lAssets", "_lAssets_Items"] {
        let (source, target) = (shipped.join(relative), root.join(relative));
        if source != target && source.is_dir() {
            let _ = copy_sandbox_tree(&source, &target);
        }
    }
    let _ = std::fs::create_dir_all(root.join("Trigger"));
    let _ = std::fs::create_dir_all(root.join("_tTriggers"));
    for file in KEPT_TRIGGERS {
        let (from, to) = (
            shipped.join("_tTriggers").join(file),
            root.join("_tTriggers").join(file),
        );
        if from.is_file() && !to.exists() {
            let _ = std::fs::copy(from, to);
        }
    }
    Some(root)
}

/// Shipped triggers of the docklands and the research institute, the defaults
/// of their windows.
const KEPT_TRIGGERS: [&str; 2] = ["601470.xml", "118940.xml"];

/// Forgets the triggers of 147 objects that ModTool brings along with the state
/// of 2022: the original shows them instead of those of the installed game, 46
/// are outdated, and for public buildings (60734) it saves them. What the user
/// has saved stays.
pub(crate) fn forget_shipped_triggers(shipped: &Path, home: &Path) {
    let [shipped, home] = [shipped, home].map(|files| files.join("_tTriggers"));
    for entry in std::fs::read_dir(&shipped).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let copy = home.join(&name);
        if KEPT_TRIGGERS.iter().all(|kept| name != *kept)
            && let (Ok(old), Ok(own)) = (std::fs::read(entry.path()), std::fs::read(&copy))
            && old == own
        {
            let _ = std::fs::remove_file(copy);
        }
    }
}

/// Asset-pool index for `FINDTRIGGERS` (`FINDINASSETPOOL`): empty when the
/// shipped `EditorFiles/_tAll` pool-file cache is absent.
pub(crate) fn trigger_asset_pools(
    resources: &Resources,
    scope: crate::editors::trigger_output::AssetPoolScope,
    progress: &mut dyn FnMut(usize, &str),
) -> (crate::editors::trigger_output::AssetPoolIndex, Vec<String>) {
    let Some(shipped) = resources.editor_files.as_ref() else {
        return (Default::default(), Vec::new());
    };
    if !shipped.join("_tAll").is_dir() {
        return (Default::default(), Vec::new());
    }
    match crate::editors::trigger_output::load_asset_pools(shipped, scope, progress) {
        Ok(pools) => {
            let warnings = pools.warnings().to_vec();
            (pools, warnings)
        }
        Err(error) => (Default::default(), vec![error]),
    }
}

/// The state of the trigger panel for triggers read from a file.
pub(crate) fn trigger_state_from_output(
    state: &crate::editors::trigger_output::TriggerState,
    texts: &GameTexts,
) -> crate::editors::trigger_state::TriggerState {
    use crate::editors::product::{
        TriggerMode as UiMode, TriggerState as UiState, TriggerTarget as UiTarget,
    };
    use crate::editors::trigger_output::TriggerMode as OutMode;
    let mode = match state.mode {
        OutMode::AlwaysTrue => UiMode::Always,
        OutMode::Population => UiMode::Population,
        OutMode::Objects => UiMode::Objects,
        OutMode::Unlock => UiMode::Unlock,
        OutMode::Unset => UiMode::Unset,
    };
    let target = |target: &crate::editors::trigger_output::TriggerTarget| -> UiTarget {
        let guid = target.guid.map(|guid| guid.to_string()).unwrap_or_default();
        let label = if guid.is_empty() {
            String::new()
        } else {
            texts.text_for_id(&guid)
        };
        UiTarget {
            label,
            amount: target
                .amount
                .map(|amount| amount.to_string())
                .unwrap_or_default(),
            guid,
        }
    };
    UiState {
        mode,
        unhide_population: target(&state.unhide_population),
        unlock_population: target(&state.unlock_population),
        unhide_object: target(&state.unhide_object),
        unlock_object: target(&state.unlock_object),
        bind: false,
    }
}

/// Convert the editors' string-based trigger panel state (`crate::editors::product` /
/// `HANDLETRIGGERRADIO`) into the `trigger_output` state used by
/// `FINDTRIGGERS`/`IMPORTTRIGGERS`.
pub(crate) fn trigger_output_state_from_ui(
    state: &crate::editors::trigger_state::TriggerState,
) -> crate::editors::trigger_output::TriggerState {
    use crate::editors::trigger_output::{
        TriggerMode as OutMode, TriggerState as OutState, TriggerTarget as OutTarget,
    };
    use crate::editors::trigger_state::TriggerMode as UiMode;
    let mode = match state.mode {
        UiMode::Always => OutMode::AlwaysTrue,
        UiMode::Population => OutMode::Population,
        UiMode::Objects => OutMode::Objects,
        UiMode::Unlock => OutMode::Unlock,
        UiMode::Unset => OutMode::Unset,
    };
    let target = |target: &crate::editors::trigger_state::TriggerTarget| -> OutTarget {
        let guid = target.guid.trim();
        OutTarget {
            guid: if guid.is_empty() {
                None
            } else {
                guid.parse::<modtool_mods::Guid>().ok()
            },
            amount: target.amount.trim().parse::<u32>().ok(),
        }
    };
    OutState {
        mode,
        unhide_object: target(&state.unhide_object),
        unlock_object: target(&state.unlock_object),
        unhide_population: target(&state.unhide_population),
        unlock_population: target(&state.unlock_population),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn function_keys_need_the_setting() {
        let home = tempfile::tempdir().unwrap();
        for (value, allowed) in [("0", false), ("1", true)] {
            let ini = format!("[ModTool]\r\nuse_f_keys={value}\r\n");
            fs::write(home.path().join("AssetEditor.ini"), ini).unwrap();
            assert_eq!(key_allowed(home.path(), 0x70, false), allowed);
            assert_eq!(key_allowed(home.path(), 0x53, true), allowed);
            // S without Ctrl and Enter
            assert!(key_allowed(home.path(), 0x53, false));
            assert!(key_allowed(home.path(), 0x0D, false));
        }
    }

    #[test]
    fn the_working_copy_keeps_changes_made_in_a_text_editor() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("assets.xml");
        assert_eq!(asset_in_file(&file), None);
        let xml = "<ModOps>\r\n<ModOp GUID='1' Type=\"Replace\" Path=\"/\">\r\n<Asset><Values><Mine>7</Mine></Values></Asset>\r\n</ModOp>\r\n</ModOps>";
        fs::write(&file, xml).unwrap();
        let asset = asset_in_file(&file).unwrap();
        assert!(asset.starts_with("<Asset>") && asset.contains("<Mine>7</Mine>"));
    }

    #[test]
    fn the_current_asset_wrapper_uses_a_canonical_type() {
        let xml = current_asset_xml("1", "<Asset/>");
        assert!(xml.contains("Type=\"replace\""), "{xml}");
        assert!(!xml.contains("Type=\"Replace\""), "{xml}");
    }

    #[test]
    fn only_old_shipped_triggers_are_forgotten() {
        let folder = tempfile::tempdir().unwrap();
        let [shipped, home] = ["shipped", "home"].map(|name| folder.path().join(name));
        for (files, own) in [(&shipped, "old"), (&home, "own")] {
            let triggers = files.join("_tTriggers");
            fs::create_dir_all(&triggers).unwrap();
            for (file, text) in [("1.xml", "old"), ("2.xml", own), ("601470.xml", "old")] {
                fs::write(triggers.join(file), text).unwrap();
            }
        }
        forget_shipped_triggers(&shipped, &home);
        let left = ["1.xml", "2.xml", "601470.xml"]
            .map(|file| home.join("_tTriggers").join(file).exists());
        assert_eq!(left, [false, true, true]);
    }
}
