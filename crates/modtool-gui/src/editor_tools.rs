//! Tool windows and folder helpers used by every editor.

use windows_sys::Win32::Foundation::HWND;

use crate::app::APP_TITLE;
use crate::finder_ui::{FinderCatalog, FinderEntry};
use crate::form::Lang;
use crate::loader::LoadedCatalog;
use crate::native::{NativeForm, message_box};
use crate::object_icon::{DEFAULT_BACKDROP, IconContext};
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

    /// Tools menu `$M_DEFMODMAN` / `$M_DEFCOMPOSE`: native `CREATEMODMANGUI`
    /// (F42, 64454–64892) and `CREATEJOINGUI` (F40, 63742–64170). The dialogs
    /// jump to each other (`$BTJUMPCOMPOSER` / `$BTJUMPMODMAN`), so they are
    /// looped here until one closes. `ModManager` paths live in the writable
    /// sandbox `<settings-app-root>/mod-tools` (game dir `anno/`), never in
    /// the shipped `ModTool_5.5/ModTool/new_mods` or the game `mods` folder
    /// (deviation: read-only original tree).
    pub(crate) fn open_mod_tools_dialog(&self, start_manager: bool) {
        seed_sandbox_bonus_mods(self.resources);
        let manager = mod_tools_manager(self.resources, self.lang);
        let mut manager_page = start_manager;
        loop {
            if manager_page {
                let options = crate::modman_ui::ModManOptions::new(manager.clone());
                match crate::modman_ui::mod_manager(self.hwnd, self.lang, self.resources, options) {
                    Some(crate::modman_ui::ModManExit::Composer) => manager_page = false,
                    _ => break,
                }
            } else {
                let options = crate::modman_ui::ComposerOptions::new(manager.clone());
                match crate::modman_ui::mod_composer(self.hwnd, self.lang, self.resources, options)
                {
                    Some(crate::modman_ui::ComposerExit::ModManager) => manager_page = true,
                    _ => break,
                }
            }
        }
    }

    /// Tools menu `$M_DEFGUIDMGR`: native `CREATEGUIDMGR` (F47, 67854–67975).
    pub(crate) fn open_guid_manager_dialog(&self) {
        let options = guid_manager_options(self.hwnd, self.lang, self.resources);
        crate::guid_ui::create_guid_manager(options, self.resources);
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

    /// Tools menu `$M_DEFEMERGENCY`: native `CREATEEMERGENCYGUI` (F41,
    /// 64325–64453). Reads `res/` (`zzzTrigger` template), `EditorFiles/` and
    /// `html/` read-only from the resources; the generated
    /// `<sorter>zzzTrigger` mod is written to the game `mods` folder
    /// ([`crate::paths::game_mods_dir`]), as in the original.
    pub(crate) fn open_emergency_dialog(&self) {
        let mods_dir = crate::paths::game_mods_dir(self.resources);
        let mut options = crate::emergency_ui::EmergencyOptions::new().with_mods_dir(&mods_dir);
        if let Some(res_dir) = &self.resources.res_dir {
            options = options.with_res_dir(res_dir);
        }
        if let Some(editor_files) = &self.resources.editor_files {
            options = options.with_editor_files_dir(editor_files);
        }
        let _ = crate::emergency_ui::open_emergency(self.hwnd, self.lang, self.resources, options);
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
        let Some(app_dir) = self.resources.modtool_dir.clone() else {
            message_box(
                self.hwnd,
                "ModTool directory was not found (GENICONLIB needs EditorFiles and modgraphics).",
                APP_TITLE,
                0x30,
            );
            return;
        };
        let compatibility = modtool_features::modmanager::CompatibilityList::default();
        let library =
            modtool_features::icons::IconLibrary::load_modtool_caches(&app_dir, &compatibility);
        if let Some(report) = crate::icon_ui::select_and_generate_icon_library(
            self.hwnd,
            self.lang,
            self.resources,
            &library,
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
                if hide && !compatible.is_compatible(&guid) || rows.iter().any(|row| row[1] == guid)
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
                rows.push([text, guid]);
            }
        }
        rows.sort_by_key(|row| row[0].to_lowercase());
        form.listview_clear(list);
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
        if let Err(error) =
            crate::settings_ui::choose_text_editor(form.hwnd, icons.lang, icons.resources)
        {
            message_box(form.hwnd, &error.to_string(), APP_TITLE, 0x30);
        }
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

/// Seed the shipped bundled `res/BonusMods` into the writable `mod-tools`
/// sandbox once, so source mode 3 of the MOD manager lists the bundled bonus
/// mods without reading or writing the read-only shipped tree.
pub(crate) fn seed_sandbox_bonus_mods(resources: &Resources) {
    let sandbox = crate::paths::home(resources).join("res").join("BonusMods");
    if sandbox.exists() {
        return;
    }
    let Some(shipped) = &resources.modtool_dir else {
        return;
    };
    let source = shipped.join("res").join("BonusMods");
    if source.is_dir() {
        let _ = copy_sandbox_tree(&source, &sandbox);
    }
}

/// `ModManager` rooted in the writable tool sandbox
/// (`<settings-app-root>/mod-tools`, game dir `anno/`), never the shipped
/// `ModTool_5.5/ModTool/new_mods` or the user's game `mods` folder (deviation:
/// keeps the read-only original tree hash-identical).
pub(crate) fn mod_tools_manager(
    resources: &Resources,
    lang: Lang,
) -> modtool_features::modmanager::ModManager {
    let root = crate::paths::home(resources);
    let anno = crate::paths::game_dir(resources);
    let language = lang.game_language_name();
    let mut manager =
        modtool_features::modmanager::ModManager::new(&root, &anno).with_language(language);
    // The folder every editor exports to, so new mods show up in the manager.
    manager.new_mods_dir = crate::paths::new_mods_dir(resources);
    manager
}

/// Opening options for `CREATEGUIDMGR` (F47) in the writable MOD-tools
/// sandbox: `new_mods` is shared with the MOD composer (`$M_DEFMODMAN` /
/// `$M_DEFCOMPOSE`) and the fertility editor, and `guids.cache` lives in the
/// sandbox `Temp/` — never the shipped `ModTool_5.5/ModTool` tree.
pub(crate) fn guid_manager_options(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> crate::guid_ui::GuidManagerOptions {
    let root = crate::paths::home(resources);
    crate::guid_ui::GuidManagerOptions {
        parent,
        lang,
        new_mods_dir: root.join("new_mods"),
        cache_path: root.join("Temp").join("guids.cache"),
        suppress_dialogs: false,
    }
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
