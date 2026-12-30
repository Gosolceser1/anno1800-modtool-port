//! Tool windows and folder helpers used by every editor.

use std::fs;
use std::path::Path;

use modtool_anno::splitter::serialize_asset_xml;
use modtool_core::asset_xml::{Document, NodeId};
use modtool_features::translation::{GameTextDictionary, SaveLanguageInput};
use modtool_mods::{Guid, ModMetadata};
use windows_sys::Win32::Foundation::HWND;

use crate::app::APP_TITLE;
use crate::finder_ui::{FinderCatalog, FinderEntry};
use crate::form::Lang;
use crate::loader::LoadedCatalog;
use crate::native::{NativeForm, message_box};
use crate::object_icon::{DEFAULT_BACKDROP, IconContext};
use crate::packaging::{ASSETS_XML_RELATIVE_PATH, LANGUAGE_TEXT_FILES, MODTOOL_TAG_FILE};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// What a tool window needs from the editor that opens it.
pub(crate) struct Tools<'a> {
    pub hwnd: HWND,
    pub lang: Lang,
    pub resources: &'a Resources,
    pub texts: &'a GameTexts,
    pub loaded: Option<&'a LoadedCatalog>,
}

/// Arguments of [`Tools::choose`]; `title` and `subtitle` are translated.
pub(crate) struct Choice<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub entries: &'a [String],
    /// Rows to choose; 1000 and more: any number, 0 and less: only show.
    pub numsel: i32,
    pub checkboxes: i32,
    pub width: i32,
    pub height: i32,
    pub sort: bool,
    pub regions: bool,
}

impl Tools<'_> {
    /// Writable sandbox root for the tool dialogs (`@ScriptDir` equivalent;
    /// never the read-only shipped `ModTool_5.5/ModTool` tree).
    pub(crate) fn tool_sandbox_root(&self) -> std::path::PathBuf {
        crate::settings_ui::settings_app_root(self.resources)
    }

    /// Tools menu `$M_DEFSPLITTER`: native `CREATESPLITASSETSGUI` (F50,
    /// 68571–68690). The dialog gets a writable sandbox `app_dir`
    /// (`<settings-app-root>/split-app`) seeded with the shipped
    /// `bin/assetsplit.txt`, `bin/assetsplit.Backup` and
    /// `bin/used_templates.txt`, so "Edit…" and "Standard" work without
    /// touching the read-only original `bin/`. `source_xml/` inputs are read
    /// from the sandbox when prepared, else read-only from the shipped
    /// `source_xml/` or the live retail extraction (see
    /// `splitter_readonly_source`).
    pub(crate) fn open_splitter_dialog(&self) {
        let sandbox = self.tool_sandbox_root();
        let bin = sandbox.join("bin");
        if let Some(shipped) = &self.resources.modtool_dir {
            let source_bin = shipped.join("bin");
            for name in ["assetsplit.txt", "assetsplit.Backup", "used_templates.txt"] {
                let target = bin.join(name);
                let source = source_bin.join(name);
                if !target.exists() && source.is_file() {
                    if std::fs::create_dir_all(&bin).is_ok() {
                        let _ = std::fs::copy(&source, &target);
                    }
                }
            }
        }
        let mut options = crate::split_ui::SplitOptions::new().with_app_dir(&sandbox);
        if !sandbox.join("source_xml").join("assets.xml").is_file() {
            if let Some(source) = splitter_readonly_source(self.resources, self.lang) {
                options = options.with_source(source);
            }
        }
        let _ = crate::split_ui::open_split_assets(self.hwnd, self.lang, self.resources, options);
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
                crate::modman_ui::mod_manager(self.hwnd, self.lang, self.resources, manager)
            } else {
                let (go_on, mods) =
                    crate::composer_ui::mod_composer(self.hwnd, self.lang, self.resources, manager);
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
        crate::guid_ui::guid_manager(self.hwnd, self.lang, self.resources);
    }

    /// Ignore mods (`$M_IGNOREMODS`). `true` when the construction menu may have
    /// changed.
    pub(crate) fn open_ignore_mods(&self) -> bool {
        crate::ignore_ui::ignore_mods(self.hwnd, self.lang, self.resources)
    }

    /// Tools menu `$M_DEFGLOBAL`: native `CREATEGLOBALGUI` (F43, 65044–65471).
    pub(crate) fn open_global_settings_dialog(&self) {
        let app_dir = crate::settings_ui::settings_app_root(self.resources);
        let game_dir = modtool_features::settings::Settings::load(&app_dir)
            .map(|load| load.settings.game_path)
            .unwrap_or_default();
        let options = crate::settings_ui::GlobalSettingsOptions::new(
            self.hwnd,
            self.lang,
            self.resources,
            &app_dir,
            &game_dir,
        );
        if let Err(error) = crate::settings_ui::open_global_settings(options) {
            message_box(
                self.hwnd,
                &format!("Could not open the start options: {error}"),
                APP_TITLE,
                0x30,
            );
        }
    }

    /// Tools menu `$M_DEFFERTILITY`: native `CREATEFERTILITYGUI` (F29,
    /// 58707–58795).
    pub(crate) fn open_fertility_dialog(&self) {
        let options = fertility_options(self.hwnd, self.lang, self.resources);
        if let Err(error) = crate::fertility_ui::create_fertility_gui(options, self.resources) {
            message_box(
                self.hwnd,
                &format!("Could not open the Fertility Editor: {error}"),
                APP_TITLE,
                0x30,
            );
        }
    }

    /// Emergency trigger (`$M_DEFEMERGENCY`).
    pub(crate) fn open_emergency_dialog(&self) {
        crate::emergency_ui::emergency_trigger(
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
        let options = crate::translator_ui::TranslatorOptions::new(&app_dir);
        match crate::translator_ui::gui_translator(self.hwnd, self.lang, self.resources, &options) {
            Ok(outcome) => {
                if outcome.changed {
                    crate::form::load_user_translations(&app_dir);
                    // It has the old texts (52970).
                    crate::help::close();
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
        if let Some(report) = crate::icon_ui::select_and_generate_icon_library(
            self.hwnd,
            self.lang,
            self.resources,
            &self.resources.icon_library(),
        ) {
            let message = format!(
                "Icon library written: {} icons copied ({} DDS converted); skipped: {} without text, {} without template, {} unclassified, {} missing source; {} failed.",
                report.copied.len(),
                report
                    .copied
                    .iter()
                    .filter(|icon| icon.converted_dds)
                    .count(),
                report.skipped_no_text.len(),
                report.skipped_no_template.len(),
                report.skipped_unclassified.len(),
                report.skipped_missing_source.len(),
                report.failed.len(),
            );
            message_box(self.hwnd, &message, APP_TITLE, 0x40);
        }
    }

    /// Catalog entries for `GLOBALFINDER` seeded from the loaded catalog
    /// (guid, translated/asset name, effective template); falls back to the
    /// `EditorFiles` `xml.list` catalog when no catalog is loaded.
    pub(crate) fn finder_catalog(&self) -> FinderCatalog {
        let mut entries: Vec<FinderEntry> = Vec::new();
        if let Some(loaded) = &self.loaded {
            for asset in &loaded.catalog.assets {
                let guid = asset.guid.trim();
                if guid.is_empty() {
                    continue;
                }
                let translated = self.texts.text_for_id(guid);
                let text = if translated != guid {
                    translated
                } else if !asset.name.trim().is_empty() {
                    asset.name.trim().to_owned()
                } else {
                    guid.to_owned()
                };
                let template = if !asset.effective_template.trim().is_empty() {
                    Some(asset.effective_template.trim().to_owned())
                } else if !asset.template.trim().is_empty() {
                    Some(asset.template.trim().to_owned())
                } else {
                    None
                };
                entries.push(FinderEntry {
                    guid: guid.to_owned(),
                    text,
                    template,
                });
            }
        }
        if entries.is_empty() {
            return FinderCatalog::from_resources(self.resources, self.lang, true);
        }
        FinderCatalog::from_entries(entries, true)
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
        let hide = crate::quickload::hide_unsupported_setting(self.resources);
        let compatible = crate::modman_ui::icon_compatibility(self.resources);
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
                let Some((guid, name)) = crate::product::parse_list_file_name(&file) else {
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
        rows.sort_by_key(|row| row[0].to_lowercase());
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
        let options = crate::infomsg_ui::InfoMsgOptions {
            text: text.to_owned(),
            close_ms,
            color,
            parent: Some(self.hwnd),
            ..Default::default()
        };
        crate::dialogs::run_info_msg(self.hwnd, &options, self.resources);
    }

    /// `SHOWINFOMSG` with `$FORGET = 1`, e.g. "Saving...": stays until the
    /// returned value is dropped.
    pub(crate) fn busy(&self, text: &str) -> Option<crate::infomsg_ui::InfoMsg> {
        let options = crate::infomsg_ui::InfoMsgOptions {
            text: text.to_owned(),
            forget: true,
            parent: Some(self.hwnd),
            ..Default::default()
        };
        let message = crate::infomsg_ui::show_info_msg(&options, self.resources)
            .ok()
            .flatten()?;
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

    fn settings(&self) -> modtool_features::settings::Settings {
        modtool_features::settings::Settings::load(&crate::paths::home(self.resources))
            .map(|load| load.settings)
            .unwrap_or_default()
    }

    /// `ASKAUTOINSTALL` (58842) for a finished mod folder. Without a configured
    /// game folder there is nothing to install to.
    pub(crate) fn ask_auto_install(&self, folder: &std::path::Path) {
        if crate::paths::install_dir(self.resources).is_none() {
            return;
        }
        if self.settings().auto_install
            || self.ask(&crate::form::translate(self.lang, "Install MOD?"))
        {
            self.install_mod(folder);
        }
    }

    /// `AUTOINSTALL` (54390): copy a finished mod folder to the game.
    pub(crate) fn install_mod(&self, folder: &std::path::Path) {
        use modtool_mods::store::{CollisionPolicy, InstallRequest, ModStore};
        let Some(mods) = crate::paths::install_dir(self.resources) else {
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
                let text = crate::form::translate(self.lang, "MOD installed.");
                crate::native::status(&text, 2000);
                self.info(&text, 1000, crate::infomsg_ui::COL_BLUE);
            }
            Err(error) => {
                eprintln!("warning: {error}");
                crate::native::status(
                    &crate::form::translate(self.lang, "MOD NOT installed."),
                    2000,
                );
                let text = crate::form::translate(self.lang, "Error installing MOD!");
                self.info(&text, 1600, crate::infomsg_ui::COL_RED);
            }
        }
    }

    /// `QUICKCHOICE` (45681): the chosen GUIDs, `None` when cancelled.
    pub(crate) fn choose(&self, choice: &Choice<'_>) -> Option<Vec<String>> {
        let region_of = |guid: &str| {
            crate::effectlist_ui::object_region(self.lang, self.loaded, guid).replace(", ", ";")
        };
        let choice = crate::choice::QuickChoice::open(
            crate::choice::QuickChoiceParams {
                parent: self.hwnd,
                lang: self.lang,
                title0: choice.title,
                title1: choice.subtitle,
                choices: choice.entries,
                numsel: choice.numsel,
                checkboxes: choice.checkboxes,
                width: choice.width,
                height: choice.height,
                sort: choice.sort,
                single: 0,
                show_regions: choice.regions,
                region_of: choice.regions.then_some(&region_of),
                texts: self.texts,
            },
            self.resources,
        );
        match choice {
            Ok(choice) => crate::effectlist_ui::run_choice_until_done(choice, self.hwnd)
                .map(|result| result.split('|').map(str::to_owned).collect()),
            Err(error) => {
                eprintln!("warning: QUICKCHOICE: {error}");
                None
            }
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
pub(crate) fn write_current_asset(resources: &Resources, guid: &str, asset_xml: &str) {
    if !crate::paths::uses_home() {
        return;
    }
    let folder = crate::paths::home(resources).join("Temp/export/current");
    let xml = format!(
        "<ModOps>\r\n<ModOp GUID='{guid}' Type=\"Replace\" Path=\"/\">\r\n{asset_xml}\r\n</ModOp>\r\n</ModOps>\r\n"
    );
    if let Err(error) =
        fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join("assets.xml"), xml))
    {
        eprintln!("warning: {}: {error}", folder.display());
    }
}

/// The `<Asset>` in `Temp\export\current\assets.xml`. Saving starts from it
/// (56030, 56371, 59418), so changes made in the text editor are kept.
pub(crate) fn read_current_asset(resources: &Resources) -> Option<String> {
    if !crate::paths::uses_home() {
        return None;
    }
    let path = crate::paths::home(resources).join("Temp/export/current/assets.xml");
    asset_in_file(&path)
}

fn asset_in_file(path: &Path) -> Option<String> {
    let document = Document::parse(&fs::read_to_string(path).ok()?).ok()?;
    let root = document.root_element()?;
    let asset = document.descendants_named(root, "Asset").next()?;
    serialize_asset_xml(&document, asset).ok()
}

/// `GETMODELID` (47529): the first asset, in the order of the `_tAll` file
/// names, that uses this model file.
pub(crate) fn model_guid_for_file(
    loaded: &LoadedCatalog,
    editor_files: Option<&Path>,
    filename: &str,
) -> Option<String> {
    let document = &loaded.document;
    let filename = filename.trim();
    let mut guids: Vec<String> = document
        .descendants_named(document.root_element()?, "Filename")
        .filter(|&node| {
            document
                .text_content(node)
                .is_some_and(|text| text.trim().eq_ignore_ascii_case(filename))
        })
        .filter_map(|node| {
            let asset = document
                .ancestors(node)
                .find(|&parent| document.name(parent) == Some("Asset"))?;
            document
                .path_text(asset, &["Values", "Standard", "GUID"])
                .map(|guid| guid.trim().to_owned())
        })
        .collect();
    guids.sort_by_key(|guid| format!("{guid} ["));
    guids
        .iter()
        .find(|guid| {
            editor_files.is_some_and(|files| {
                crate::clonefarmfield_ui::find_field_wrapper(files, guid, false).is_some()
            })
        })
        .or(guids.first())
        .cloned()
}

/// A mod with one cloned object (`MODCLONE` 57907): the folders of
/// `CREATEMODROOT` (69417), `assets.xml`, `modtool.tag` and the language files
/// with its name and `texts`. An older mod of that name is replaced. Returns
/// the files written.
pub(crate) fn write_object_mod(
    mod_dir: &Path,
    mod_type: &str,
    xml: &[u8],
    guid: &str,
    name: &str,
    texts: &[(&str, &str)],
) -> Result<Vec<String>, String> {
    let failed =
        |path: &Path, error: std::io::Error| format!("cannot write {}: {error}", path.display());
    if mod_dir.is_dir() {
        fs::remove_dir_all(mod_dir).map_err(|error| failed(mod_dir, error))?;
    } else if mod_dir.exists() {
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
    let id = Guid::parse(guid).map_err(|_| format!("invalid GUID {guid:?}"))?;
    let tag = ModMetadata::new(mod_type).tag_contents(&[id]);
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
    GameTextDictionary::new()
        .save_languages_in_dir(&mod_dir.join("data/config/gui"), &input)
        .map_err(|error| error.to_string())?;
    files.extend(LANGUAGE_TEXT_FILES.map(|file| format!("data/config/gui/{file}")));
    files.sort();
    Ok(files)
}

fn is_mod_guid(guid: &str) -> bool {
    modtool_features::editors::autoit_int(guid)
        >= i64::from(modtool_features::export::BASE_GUID_LOWEST)
}

/// The object files of an `EditorFiles` folder: its `xml.List`, else what is
/// in the folder.
fn listed_files(folder: &std::path::Path) -> Vec<String> {
    if let Ok(list) = std::fs::read_to_string(folder.join("xml.List")) {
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
    seam: &mut crate::app::PickerSeam,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    info: &str,
    default: &str,
    centred: bool,
) -> Option<String> {
    use crate::dialogs::{GetUserValueOptions, get_user_value};
    if let Some(value) = seam.picked.take() {
        return Some(value).filter(|value| !value.is_empty());
    }
    let options = GetUserValueOptions {
        info,
        default,
        clean: false,
        style: if centred { 1 } else { -1 },
        ..Default::default()
    };
    get_user_value(parent, lang, resources, &options)?
        .single()
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// What `SETEXPEDITION` (49320) puts into an expedition slot.
pub(crate) struct ExpeditionPick {
    pub label: String,
    /// `None` for a text the game has no attribute for.
    pub attribute: Option<String>,
    pub amount: &'static str,
}

pub(crate) fn pick_expedition(
    seam: &mut crate::app::PickerSeam,
    tools: &Tools<'_>,
) -> Option<ExpeditionPick> {
    let request = crate::quickload::QuickRequest::new("#_lExpedition", 0);
    let guid = crate::app::pick_quick(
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
    let editor_files = tools.resources.editor_files.as_deref();
    let attribute = crate::product::expedition_attribute_for_guid(editor_files, &guid);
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
pub(crate) fn demand_layout(resources: &Resources) -> crate::demand_ui::DemandLayout {
    let root = crate::paths::home(resources);
    if let Some(shipped) = resources.editor_files.as_ref() {
        let _ = copy_sandbox_tree(
            &shipped.join("Population"),
            &root.join("EditorFiles").join("Population"),
        );
    }
    crate::demand_ui::DemandLayout::new(root)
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
        crate::settings_ui::choose_text_editor(form.hwnd, icons.lang, icons.resources);
        return Vec::new();
    }
    let cleared = crate::mouse::cleared_by_right_click(appmode, var, shift_pressed());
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
    crate::mouse::object_behind_button(loaded, &form.text(var))
}

/// `ISPRESSED(10)`
pub(crate) fn shift_pressed() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
    unsafe { GetKeyState(i32::from(VK_SHIFT)) < 0 }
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

/// Read-only `SOURCE_XML` inputs for the Asset Splitter when the sandbox has no
/// prepared `source_xml/`: prefer the shipped `source_xml/`, else the live
/// retail extraction (`target/retail-current`, `extract-latest` layout).
/// Mirrors `split_ui::derive_split_source` (including the `texts_german.xml`
/// fallback) and never writes to these locations.
pub(crate) fn splitter_readonly_source(
    resources: &Resources,
    lang: Lang,
) -> Option<modtool_anno::legacy_split::LocalSource> {
    let language = lang.game_language_name();
    if let Some(dir) = &resources.modtool_dir {
        let root = dir.join("source_xml");
        if root.join("assets.xml").is_file() {
            let mut texts = root.join(format!("texts_{language}.xml"));
            if !texts.is_file() {
                let german = root.join("texts_german.xml");
                if german.is_file() {
                    texts = german;
                }
            }
            let texts = if texts.is_file() { Some(texts) } else { None };
            return Some(modtool_anno::legacy_split::LocalSource {
                assets: root.join("assets.xml"),
                templates: root.join("templates.xml"),
                properties: root.join("properties.xml"),
                texts,
            });
        }
    }
    if let Some(workspace) = &resources.workspace_root {
        let retail = workspace.join("target").join("retail-current");
        let assets = retail.join("data33/data/config/export/main/asset/assets.xml");
        if assets.is_file() {
            let mut texts = retail.join(format!("data33/data/config/gui/texts_{language}.xml"));
            if !texts.is_file() {
                let german = retail.join("data33/data/config/gui/texts_german.xml");
                if german.is_file() {
                    texts = german;
                }
            }
            let texts = if texts.is_file() { Some(texts) } else { None };
            return Some(modtool_anno::legacy_split::LocalSource {
                assets,
                templates: retail.join("data27/data/config/export/main/asset/templates.xml"),
                properties: retail.join("data31/data/config/export/main/asset/properties.xml"),
                texts,
            });
        }
    }
    None
}

/// The mod folders of ModTool and the game with the user's load order.
pub(crate) fn mod_tools_manager(resources: &Resources) -> modtool_features::modmanager::ModManager {
    let home = crate::paths::home(resources);
    let settings = modtool_features::settings::Settings::load(&home)
        .map(|load| load.settings)
        .unwrap_or_default();
    modtool_features::modmanager::ModManager::new(&home, crate::paths::game_dir(resources))
        .with_new_mods_dir(crate::paths::new_mods_dir(resources))
        .with_modtool_first(settings.modtool_first)
}

/// Opening options for `CREATEFERTILITYGUI` (F29): the module's sandbox
/// layout keeps the pristine `EditorFiles/Fertility` template read-only from
/// the resources, while the working copy, `new_mods` and the auto-install game
/// `mods` folder live in the writable `<settings-app-root>/mod-tools` sandbox
/// (deviation: the original installed into `$GGANNOPATH\mods`; the shipped
/// tree and the user's game folder stay untouched).
pub(crate) fn fertility_options(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> crate::fertility_ui::FertilityOptions {
    let root = crate::paths::home(resources);
    let mut options = crate::fertility_ui::FertilityOptions::sandbox(parent, lang, resources);
    options.layout.work_dir = root.join("Temp").join("Fertility");
    options.layout.new_mods_dir = crate::paths::new_mods_dir(resources);
    options.layout.game_mods_dir = Some(crate::paths::game_mods_dir(resources));
    // `$G_AUTOINSTALL` (38377, default 1) from the settings INI.
    options.auto_install = modtool_features::settings::Settings::load(
        &crate::settings_ui::settings_app_root(resources),
    )
    .map(|load| load.settings.auto_install)
    .unwrap_or(true);
    options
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
/// `<settings_app_root>/trigger-work/EditorFiles` seeded with the small
/// read-only caches from the shipped `EditorFiles` (`Trigger/`, `_tTriggers/`,
/// `_lAssets/`, `_lAssets_Items/`). Cache writes (`SAVETRIGGERS`) therefore land
/// in the sandbox, never in `ModTool_5.5/`.
pub(crate) fn trigger_editor_files(resources: &Resources) -> Option<std::path::PathBuf> {
    let shipped = resources.editor_files.as_ref()?;
    let root = crate::paths::home(resources).join("EditorFiles");
    for relative in ["Trigger", "_tTriggers", "_lAssets", "_lAssets_Items"] {
        let source = shipped.join(relative);
        if source.is_dir() {
            let _ = copy_sandbox_tree(&source, &root.join(relative));
        }
    }
    let _ = std::fs::create_dir_all(root.join("Trigger"));
    Some(root)
}

/// Asset-pool index for `FINDTRIGGERS` (`FINDINASSETPOOL`): empty when the
/// shipped `EditorFiles/_tAll` pool-file cache is absent.
pub(crate) fn trigger_asset_pools(
    resources: &Resources,
    scope: crate::trigger_output::AssetPoolScope,
) -> (crate::trigger_output::AssetPoolIndex, Vec<String>) {
    let Some(shipped) = resources.editor_files.as_ref() else {
        return (Default::default(), Vec::new());
    };
    if !shipped.join("_tAll").is_dir() {
        return (Default::default(), Vec::new());
    }
    match crate::trigger_output::load_asset_pools(shipped, scope) {
        Ok(pools) => {
            let warnings = pools.warnings().to_vec();
            (pools, warnings)
        }
        Err(error) => (Default::default(), vec![error]),
    }
}

pub(crate) fn show_trigger_warnings(parent: HWND, warnings: &[String]) {
    if warnings.is_empty() {
        return;
    }
    let mut lines: Vec<String> = warnings.iter().take(6).cloned().collect();
    if warnings.len() > 6 {
        lines.push(format!("... and {} more warning(s)", warnings.len() - 6));
    }
    message_box(
        parent,
        &format!("Trigger warnings:\n{}", lines.join("\n")),
        APP_TITLE,
        0x30,
    );
}

/// Convert a `trigger_output` / `trigger_ui` state back into the editors'
/// string-based trigger panel state (labels from `TEXTFORID`).
pub(crate) fn trigger_state_from_output(
    state: &crate::trigger_output::TriggerState,
    texts: &GameTexts,
) -> crate::product::TriggerState {
    use crate::product::{
        TriggerMode as UiMode, TriggerState as UiState, TriggerTarget as UiTarget,
    };
    use crate::trigger_output::TriggerMode as OutMode;
    let mode = match state.mode {
        OutMode::AlwaysTrue => UiMode::Always,
        OutMode::Population => UiMode::Population,
        OutMode::Objects => UiMode::Objects,
        OutMode::Unlock => UiMode::Unlock,
    };
    let target = |target: &crate::trigger_output::TriggerTarget| -> UiTarget {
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

/// Convert the editors' string-based trigger panel state (`crate::product` /
/// `HANDLETRIGGERRADIO`) into the `trigger_output` state used by
/// `FINDTRIGGERS`/`IMPORTTRIGGERS`.
pub(crate) fn trigger_output_state_from_ui(
    state: &crate::product::TriggerState,
) -> crate::trigger_output::TriggerState {
    use crate::product::TriggerMode as UiMode;
    use crate::trigger_output::{
        TriggerMode as OutMode, TriggerState as OutState, TriggerTarget as OutTarget,
    };
    let mode = match state.mode {
        UiMode::Always => OutMode::AlwaysTrue,
        UiMode::Population => OutMode::Population,
        UiMode::Objects => OutMode::Objects,
        UiMode::Unlock => OutMode::Unlock,
    };
    let target = |target: &crate::product::TriggerTarget| -> OutTarget {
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

/// `BTRELOAD` (72197–72201): `FileDelete($APPTEMP & "*.quick")` in the
/// writable quick-save sandbox (never the shipped `Temp/`).
pub(crate) fn clear_quick_sandbox(resources: &Resources) {
    let workspace = crate::quicksave::QuickSaveWorkspace::new(crate::paths::home(resources));
    let _ = crate::quicksave::clear_quick_files(&workspace);
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
