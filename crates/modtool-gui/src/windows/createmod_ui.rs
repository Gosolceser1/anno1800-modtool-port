//! `CREATEMOD` (53064-53283): the window "Export MOD" and what it does to the
//! folders of the mods.
//!
//! Different from the original on purpose: a mod is complete before it replaces
//! the old one, so an error loses nothing and leaves the window open; "Save" is
//! disabled for names that cannot be a folder (the original closes without
//! saving); a mod is no double of itself.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_features::buildmenu::clean_string;
use modtool_features::export::{
    ExportLayout, ExportRequest, InstallOptions, ModelDimensions, OverwritePolicy, build_mod,
    plan_export,
};
use modtool_features::modmanager::{mod_delete, mod_get_guid};
use modtool_mods::{LegacyEditor, ModOpsDocument};
use windows_sys::Win32::Foundation::HWND;

use crate::data::packaging::{ASSETS_XML_RELATIVE_PATH, sanitize_mod_folder_name};
use crate::program::resources::Resources;
use crate::ui::form::{COL_BACKCOLOR, COL_BLUE, COL_RED, ControlSpec, Lang, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{CreateOptions, NativeForm, UiEvent, status};
use crate::ui::tool_dialog::{EN_CHANGE, ToolDialog, run};
use crate::windows::popups::{YesNoOptions, YesNoResult, ask_model_size, yes_no};

const NAME: &str = "$IMODNAME_SAVE";
const INSTALL: &str = "$CBSAVE_SAVEINSTALL";
const INSTALL_MODEL: &str = "$CBSAVE_SAVEINSTALLMODELS";
const SAVE: &str = "$BTSAVE_SAVE";
const DOUBLES: &str = "$G_DBLLIST";
const HEIGHT: i32 = 280;
/// `$COL_SHADE` (38610)
const SHADE: u32 = 14_735_028;

/// How a mod is installed, from the settings.
#[derive(Debug, Clone)]
pub struct CreateModInstall {
    /// `$GGANNOPATH\mods`; `None` when the game was not found.
    pub mods_dir: Option<PathBuf>,
    /// `$G_BACKUPMODS`
    pub backup_existing: bool,
    /// `$G_AUTOINSTALL`
    pub auto_install: bool,
    /// The game has this model already (`$ODICTCFG`).
    pub model_is_original: bool,
    /// A vehicle with skins (53155).
    pub has_skins: bool,
}

/// What an editor hands over.
#[derive(Debug, Clone)]
pub struct CreateModRequest {
    pub export: ExportRequest,
    pub install: CreateModInstall,
    /// `$GGUIDCOLLECTOR` after the object and its text:
    /// `<guid> (production chain);<guid> (trigger unhide);...`
    pub collector: String,
}

impl CreateModRequest {
    pub fn new(export: ExportRequest) -> Self {
        Self {
            export,
            install: CreateModInstall {
                mods_dir: None,
                backup_existing: false,
                auto_install: true,
                model_is_original: false,
                has_skins: false,
            },
            collector: String::new(),
        }
    }

    /// The GUIDs with their use, one per line.
    fn guids_text(&self) -> String {
        let export = &self.export;
        let mut lines = vec![format!("{} (object name)", export.object_guid)];
        if !matches!(export.description_guid.trim(), "" | "0") {
            lines.push(format!("{} (description text)", export.description_guid));
        }
        let more = self.collector.split(';').map(str::trim);
        for entry in more.filter(|entry| !entry.is_empty()) {
            if !lines.iter().any(|line| line == entry) {
                lines.push(entry.to_owned());
            }
        }
        lines.join("\r\n") + "\r\n"
    }

    /// Only these editors have a model of their own (53179).
    fn has_model(&self) -> bool {
        use LegacyEditor::{Factory, Farm, Public, Vehicle};
        matches!(self.export.editor, Farm | Factory | Vehicle | Public)
    }
}

/// A saved mod.
#[derive(Debug, Clone)]
pub struct CreateModResult {
    /// Folder name with the prefix of `SORTER()`.
    pub folder_name: String,
    pub mod_dir: PathBuf,
    /// Files below `mod_dir`, with `/`.
    pub files: Vec<String>,
    /// GUIDs that only got their number while saving.
    pub allocated_guids: Vec<String>,
    /// `$G_AUTOINSTALLMODELS`
    pub auto_install_models: bool,
    pub warnings: Vec<String>,
}

/// Show the window; `None` when nothing was saved.
pub fn open_create_mod(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    request: &CreateModRequest,
) -> Option<CreateModResult> {
    match ExportWindow::open(parent, lang, resources, request) {
        Ok(window) => run(window, parent, resources).result,
        Err(error) => {
            Messages::new(resources, lang, false).error(parent, &error);
            None
        }
    }
}

struct ExportWindow<'a> {
    form: NativeForm,
    parent: HWND,
    lang: Lang,
    resources: &'a Resources,
    request: &'a CreateModRequest,
    messages: Messages,
    result: Option<CreateModResult>,
}

/// The controls for a window of this width; the right part is only there for
/// mods that use the same GUIDs.
fn controls(all: &[ControlSpec], width: i32, doubles: bool) -> &'static [ControlSpec] {
    let mut controls = Vec::with_capacity(all.len());
    for control in all {
        let mut control = *control;
        match control.instance {
            "F14-I0001" | "F14-I0009" if control.var.is_empty() => control.rect.w = width - 50,
            "F14-I0003" => control.rect.x = width - 4,
            "F14-I0004" => control.rect.w = width,
            "F14-I0006" | "F14-I0008" => control.rect.x = width - 16,
            "F14-I0009" => control.rect.x = width - 50,
            "F14-I0010" => control.rect.w = width - 108,
            "F14-I0011" | "F14-I0012" | "F14-I0013" | "F14-I0014" if !doubles => continue,
            _ => {}
        }
        controls.push(control);
    }
    Box::leak(controls.into_boxed_slice())
}

impl<'a> ExportWindow<'a> {
    fn open(
        parent: HWND,
        lang: Lang,
        resources: &'a Resources,
        request: &'a CreateModRequest,
    ) -> Result<Self, String> {
        status(&translate(lang, "scanning all GUIDs..."), 0);
        let mut export = request.export.clone();
        export.mod_name = None;
        export.overwrite = OverwritePolicy::Fail;
        export.install = InstallOptions::default();
        let plan = plan_export(&export).map_err(|error| error.to_string())?;
        let doubles = !plan.duplicate_guids.is_empty();
        let table = crate::tables::form("F14").ok_or("form F14 is not defined")?;
        let mut window = table.window;
        window.width = if doubles { 600 } else { 360 };
        window.height = HEIGHT;
        let options = CreateOptions {
            owner: (!parent.is_null()).then_some(parent),
            hidden: true,
            owner_offset: Some(((1600 - window.width) / 2, (692 - HEIGHT) / 2)),
            ..CreateOptions::default()
        };
        let controls = controls(table.controls, window.width, doubles);
        let form = NativeForm::create(&window, controls, &[], resources, lang, options)?;

        let used = crate::data::guids::used_guid_count();
        let title = format!("{} ({used} total)", translate(lang, "GUIDs used"));
        form.set_text("F14-I0020", &title);
        form.update_tip("F14-I0020", &title);
        form.set_text("$IOBJNAME_SAVE", &request.export.object_name);
        form.set_text(NAME, &plan.default_mod_name);
        form.set_text("$IGUIDS_SAVE", &request.guids_text());
        let install = &request.install;
        form.set_checked(INSTALL, install.auto_install);
        form.set_checked(
            INSTALL_MODEL,
            install.has_skins || !install.model_is_original,
        );
        if doubles {
            form.listview_enable_checkboxes(DOUBLES);
            form.listview_set_column_width(DOUBLES, 0, 188);
            for (row, folder) in plan.duplicate_guids.iter().enumerate() {
                form.listview_add_row(DOUBLES, std::slice::from_ref(folder));
                form.listview_set_row_color(DOUBLES, row, SHADE);
                form.listview_set_checked(DOUBLES, row, true);
            }
        }
        status("", 0);
        let window = Self {
            form,
            parent,
            lang,
            resources,
            request,
            messages: Messages::new(resources, lang, false),
            result: None,
        };
        window.show_state();
        Ok(window)
    }

    /// The name for the folder without the prefix, if it can be one.
    fn mod_name(&self) -> Option<String> {
        let name = clean_string(&self.form.text(NAME));
        let folder = format!("{}{name}", self.request.export.layout.sorter());
        let usable =
            !name.is_empty() && folder.len() <= 255 && sanitize_mod_folder_name(&folder).is_ok();
        usable.then_some(name)
    }

    fn show_state(&self) {
        self.form.set_enabled_var(SAVE, self.mod_name().is_some());
        let model = self.form.is_checked(INSTALL) && self.request.has_model();
        self.form.set_enabled_var(INSTALL_MODEL, model);
    }

    /// `$BTDELETEDBL` (53187): delete the ticked mods, also in the game, and
    /// their objects.
    fn delete_doubles(&mut self) {
        let layout = &self.request.export.layout;
        let mut failed = Vec::new();
        for row in (0..self.form.listview_count(DOUBLES)).rev() {
            let name = self.form.listview_cell(DOUBLES, row, 0);
            if !self.form.listview_is_checked(DOUBLES, row)
                || sanitize_mod_folder_name(&name).is_err()
            {
                continue;
            }
            let folder = layout.new_mods_dir.join(&name);
            forget_new_objects(layout, &folder);
            let installed = self.request.install.mods_dir.as_ref();
            let installed = installed.map(|mods| mods.join(&name));
            for folder in [Some(folder), installed].into_iter().flatten() {
                if folder.is_dir()
                    && let Err(error) = fs::remove_dir_all(&folder)
                {
                    failed.push(format!("{}: {error}", folder.display()));
                }
            }
            self.form.listview_delete_row(DOUBLES, row);
        }
        self.form.listview_clear_row_colors(DOUBLES);
        for row in 0..self.form.listview_count(DOUBLES) {
            self.form.listview_set_row_color(DOUBLES, row, SHADE);
        }
        if !failed.is_empty() {
            self.messages.error(self.form.hwnd, &failed.join("\r\n"));
        }
    }

    /// The export with the choices of the window.
    fn export(&self, mod_name: String) -> ExportRequest {
        let mut export = self.request.export.clone();
        export.mod_name = Some(mod_name);
        export.overwrite = OverwritePolicy::Fail;
        let install = self.form.is_checked(INSTALL);
        export.install = InstallOptions {
            target: (self.request.install.mods_dir.clone()).filter(|_| install),
            backup_existing: self.request.install.backup_existing,
            dry_run: false,
        };
        if self.request.has_model() {
            if let Some(model) = &mut export.model {
                // `$GINSTALLFLAG = 2`
                model.copy_graphics_folder = install && self.form.is_checked(INSTALL_MODEL);
                if model.copy_graphics_folder {
                    fetch_model_folder(&export.layout, &model.model_path);
                }
            }
        } else {
            export.model = None;
        }
        export
    }

    /// `$BTSAVE_SAVE` and everything after it (53229)
    fn save(&mut self) -> bool {
        let Some(name) = self.mod_name() else {
            return false;
        };
        let mut export = self.export(name);
        let plan = match plan_export(&export) {
            Ok(plan) => plan,
            Err(error) => return self.failed(&error.to_string()),
        };
        // The questions come after the window is gone.
        self.form.hide();
        if plan.exists {
            // ASKOVERWRITE (61276)
            let question = YesNoOptions {
                text: &translate(self.lang, "Mod exists. Overwrite?"),
                ..YesNoOptions::default()
            };
            if yes_no(self.parent, self.lang, self.resources, &question) != YesNoResult::Yes {
                return true;
            }
            export.overwrite = OverwritePolicy::Replace;
        }
        status(&translate(self.lang, "Cleaning..."), 0);
        if let Some(model) = &mut export.model
            && export.editor != LegacyEditor::Vehicle
            && model_needs_size(&export.layout, &model.model_path)
            && let Some(size) = ask_size(self.parent, self.lang, self.resources)
        {
            model.dimensions = size;
        }
        self.messages.busy(self.parent, "Saving...", COL_BLUE);
        status(&translate(self.lang, "Saving..."), 0);
        if plan.exists
            && let Ok(guids) = mod_get_guid(&plan.mod_dir)
            && let Some(guid) = guids.first()
        {
            forget_object(&export.layout, guid);
        }
        let mut saved = match build_mod(&export) {
            Ok(saved) => saved,
            Err(error) => return self.failed(&error.to_string()),
        };
        self.messages.hide();
        let mut warnings = std::mem::take(&mut saved.warnings);
        let install = self.form.is_checked(INSTALL);
        if install {
            // AUTOINSTALL (54390)
            if saved.install.is_some() && saved.install_error.is_none() {
                status(&translate(self.lang, "MOD installed."), 2000);
                self.messages
                    .info(self.parent, "MOD installed.", 1000, COL_BLUE);
            } else {
                warnings.extend(saved.install_error.take());
                status(&translate(self.lang, "MOD NOT installed."), 2000);
                self.messages
                    .info(self.parent, "Error installing MOD!", 1600, COL_RED);
            }
        }
        report_missing_factory_icon(&export, &saved, &mut self.messages, self.parent);
        for warning in &warnings {
            eprintln!("warning: {warning}");
        }
        let guids = &saved.rendered.allocated_guids;
        self.result = Some(CreateModResult {
            allocated_guids: guids.iter().map(ToString::to_string).collect(),
            folder_name: saved.folder_name,
            mod_dir: saved.mod_dir,
            files: saved.files,
            auto_install_models: self.form.is_checked(INSTALL_MODEL),
            warnings,
        });
        true
    }

    fn failed(&mut self, error: &str) -> bool {
        self.messages.hide();
        status(&translate(self.lang, "Error!"), 2000);
        self.form.show();
        self.messages.error(self.form.hwnd, error);
        false
    }
}

/// `ADDICON($CG, $CURRENTICON, 1, 1)` (53725, 60678): after a factory save
/// the chain icon has to be in the preview cache. The original told the user
/// when it was missing and went on.
fn report_missing_factory_icon(
    export: &ExportRequest,
    saved: &modtool_features::export::ExportResult,
    messages: &mut Messages,
    parent: HWND,
) {
    if export.editor != LegacyEditor::Factory || !saved.created {
        return;
    }
    let chain = saved
        .rendered
        .modtool
        .production_chain
        .as_deref()
        .unwrap_or_default();
    if chain.is_empty() || modtool_core::autoit::autoit_int(chain) == 0 {
        return;
    }
    let icon = export
        .layout
        .modgraphics_dir()
        .join("data")
        .join("modgraphics")
        .join("icons")
        .join(format!("icon_{}.png", saved.plan.icon_name));
    if !icon.is_file() {
        let text = format!("Error: File not found: \r\n{chain}\r\n{}", icon.display());
        messages.info(parent, &text, 0, COL_BACKCOLOR);
    }
}

/// The files next to the model may still be in the archives of the game.
fn fetch_model_folder(layout: &ExportLayout, model: &str) {
    let root = layout.model_source_dir.clone();
    let root = root.unwrap_or_else(|| layout.modgraphics_dir());
    let model = model
        .trim()
        .replace('\\', "/")
        .replace("modgraphics", "graphics");
    if let Some(folder) = root.join(model).parent() {
        crate::program::game_models::fetch(folder);
    }
}

/// `FIXMODEL` (53293) asks for the size when the `.ifo` does not say it.
fn model_needs_size(layout: &ExportLayout, model: &str) -> bool {
    let root = layout.model_source_dir.clone();
    let root = root.unwrap_or_else(|| layout.modgraphics_dir());
    let model = model.trim().replace('\\', "/");
    let model = root.join(model.replace("modgraphics", "graphics"));
    let blocker = b"<buildblocker";
    model.is_file()
        && fs::read(model.with_extension("ifo")).is_ok_and(|ifo| {
            !ifo.windows(blocker.len())
                .any(|part| part.eq_ignore_ascii_case(blocker))
        })
}

fn ask_size(parent: HWND, lang: Lang, resources: &Resources) -> Option<ModelDimensions> {
    let (width, height) = ask_model_size(parent, lang, resources)?;
    let number = |text: String| text.trim().replace(',', ".").parse().ok();
    Some(ModelDimensions {
        width: number(width)?,
        height: number(height)?,
    })
}

/// `MODDELETE` (44687)
fn forget_object(layout: &ExportLayout, guid: &str) {
    if let Err(error) = mod_delete(&layout.editor_files(), None, guid, false) {
        eprintln!("warning: {guid}: {error}");
    }
}

/// Forget the objects that only this mod has.
fn forget_new_objects(layout: &ExportLayout, folder: &Path) {
    let assets = modtool_core::autoit::read_text(folder.join(ASSETS_XML_RELATIVE_PATH));
    let Some(document) = assets.ok().and_then(|xml| ModOpsDocument::parse(&xml).ok()) else {
        return;
    };
    for guid in document.standard_guids() {
        if guid.is_mod_guid() {
            forget_object(layout, &guid.to_string());
        }
    }
}

impl ToolDialog for ExportWindow<'_> {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        match event {
            // Enter cancels, too (53212).
            UiEvent::Close { .. }
            | UiEvent::Key {
                vk: 0x1B | 0x0D, ..
            } => return true,
            UiEvent::Command { id, code, .. } => match (self.form.var_by_control_id(id), code) {
                (Some(NAME), EN_CHANGE) | (Some(INSTALL), 0) => self.show_state(),
                (Some(SAVE), 0) => return self.save(),
                (Some("$BTCANCEL_SAVE"), 0) => return true,
                (Some("$BTDELETEDBL"), 0) => self.delete_doubles(),
                (Some("$BTHELPSAVE"), 0) => {
                    crate::windows::help::show("#savemod", self.lang, self.resources);
                }
                _ => {}
            },
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::ptr::null_mut;

    use modtool_features::export::ModelRequest;

    use super::*;
    use crate::test_drive::{Drive, ENTER, ESCAPE, help_shows, then, then_click};

    const GUID: &str = "1400001000";
    const TEXT: &str = "1400001002";

    /// A program folder and a game folder.
    struct Folders {
        temp: tempfile::TempDir,
        resources: Resources,
    }

    impl Folders {
        fn new() -> Self {
            let temp = tempfile::tempdir().expect("tempdir");
            let mut resources = Resources::discover(None, None, None, None, None);
            resources.modtool_dir = Some(temp.path().join("shipped"));
            let folders = Self { temp, resources };
            folders.write("app/res/modtool.tag", "[ModTool]\r\n");
            let page = format!("shipped/html/{}/modtool.htm", Lang::English.suffix());
            folders.write(&page, "<html></html>");
            folders
        }

        fn path(&self, path: &str) -> PathBuf {
            self.temp.path().join(path)
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.path(path);
            fs::create_dir_all(path.parent().expect("folder")).expect("folder");
            fs::write(path, text).expect("file");
        }

        /// A mod with these GUIDs in both folders.
        fn write_mod(&self, name: &str, guids: &[&str]) {
            let assets: String = guids
                .iter()
                .map(|guid| {
                    self.write(&format!("app/EditorFiles/_tAll/{guid} [A_MOD].xml"), "");
                    format!(
                        "<ModOp Type=\"add\" GUID=\"1\" Path=\"/\"><Asset><Values><Standard>\
                         <GUID>{guid}</GUID></Standard></Values></Asset></ModOp>"
                    )
                })
                .collect();
            let xml = format!("<ModOps>{assets}</ModOps>");
            let file = format!("new_mods/{name}/{ASSETS_XML_RELATIVE_PATH}");
            self.write(&format!("app/{file}"), &xml);
            self.write(&format!("mods/{name}/old.txt"), "");
        }

        fn request(&self) -> CreateModRequest {
            let xml = format!(
                "<ModOps><ModOp GUID=\"100451\" Type=\"addNextSibling\"><Asset>\
                 <Template>FactoryBuilding7</Template><Values><Standard><GUID>{GUID}</GUID>\
                 <Name>Mill</Name><InfoDescription>{TEXT}</InfoDescription></Standard></Values>\
                 </Asset></ModOp></ModOps>"
            );
            let app = self.path("app");
            let layout = ExportLayout::new(&app).with_new_mods_dir(app.join("new_mods"));
            let export = ExportRequest::new(layout, LegacyEditor::Factory, "My Mill", GUID)
                .with_description("Mills", TEXT)
                .with_region("Moderate")
                .with_save_xml(xml);
            let mut request = CreateModRequest::new(export);
            request.install.mods_dir = Some(self.path("mods"));
            request.collector = "1400001003 (trigger unhide);".to_owned();
            request
        }

        fn window<'a>(&'a self, request: &'a CreateModRequest) -> ExportWindow<'a> {
            let mut window =
                ExportWindow::open(null_mut(), Lang::English, &self.resources, request)
                    .expect("window");
            window.messages = Messages::new(&self.resources, Lang::English, true);
            window
        }
    }

    #[test]
    fn the_window_checks_the_name_and_can_be_left() {
        let folders = Folders::new();
        let mut request = folders.request();
        let mut window = folders.window(&request);
        assert_eq!(window.form.text("$IOBJNAME_SAVE"), "My Mill");
        assert_eq!(window.form.text(NAME), "my_mill_aw");
        let guids = window.form.text("$IGUIDS_SAVE");
        let start = "1400001000 (object name)\r\n1400001002 (description text)\r\n\
                     1400001003 (trigger unhide)\r\n";
        assert!(guids.starts_with(start), "{guids}");
        assert!(window.form.hwnd_by_var(DOUBLES).is_none());

        for (name, clean) in [("???", None), ("My Cool/Mill", Some("my_cool_mill"))] {
            window.type_in(NAME, name);
            assert_eq!(window.mod_name().as_deref(), clean);
            assert_eq!(window.form.is_enabled_var(SAVE), clean.is_some());
        }
        for install in [false, true] {
            window.form.set_checked(INSTALL, install);
            window.click_on(INSTALL);
            assert_eq!(window.form.is_enabled_var(INSTALL_MODEL), install);
        }
        assert!(!window.click_on("$BTHELPSAVE"));
        help_shows("#savemod");
        assert!(window.click_on("$BTCANCEL_SAVE") && window.close_window());
        assert!(window.press(ESCAPE) && window.press(ENTER));
        assert!(window.result.is_none() && !folders.path("app/new_mods").exists());
        drop(window);

        // A model of the game is not installed, unless the ship has skins.
        for (has_skins, editor) in [
            (false, LegacyEditor::Product),
            (true, LegacyEditor::Vehicle),
        ] {
            request.export.editor = editor;
            request.install.model_is_original = true;
            request.install.has_skins = has_skins;
            let window = folders.window(&request);
            assert_eq!(window.form.is_checked(INSTALL_MODEL), has_skins);
            assert_eq!(window.form.is_enabled_var(INSTALL_MODEL), has_skins);
        }
        request.export.layout = request.export.layout.with_modtool_first(false);
        let mut window = folders.window(&request);
        window.type_in(NAME, "CON");
        assert_eq!(window.mod_name(), None, "Windows does not allow it");
    }

    #[test]
    fn mods_with_the_same_guids_are_deleted() {
        let folders = Folders::new();
        folders.write_mod("_one", &[GUID, "1400005000"]);
        folders.write_mod("_two", &[TEXT, "1010196"]);
        let request = folders.request();
        let mut window = folders.window(&request);
        assert_eq!(window.form.listview_count(DOUBLES), 2);
        assert_eq!(window.form.listview_row_color(DOUBLES, 1), Some(SHADE));
        window.form.listview_set_checked(DOUBLES, 1, false);
        window.click_on("$BTDELETEDBL");
        assert_eq!(window.form.listview_count(DOUBLES), 1);
        assert_eq!(window.form.listview_cell(DOUBLES, 0, 0), "_two");
        assert_eq!(window.form.listview_row_color(DOUBLES, 0), Some(SHADE));
        for folder in ["app/new_mods", "mods"] {
            assert!(!folders.path(folder).join("_one").exists());
            assert!(folders.path(folder).join("_two").exists());
        }
        let object = |guid| folders.path(&format!("app/EditorFiles/_tAll/{guid} [A_MOD].xml"));
        assert!(!object(GUID).exists() && !object("1400005000").exists() && object(TEXT).exists());
        window.form.listview_set_checked(DOUBLES, 0, true);
        window.click_on("$BTDELETEDBL");
        assert!(!folders.path("mods/_two").exists());
        assert!(object("1010196").exists(), "objects of the game stay");
    }

    #[test]
    fn factory_save_without_icon_file_reports_it_and_continues() {
        let folders = Folders::new();
        let request = folders.request();
        let mut window = folders.window(&request);
        assert!(window.click_on(SAVE));
        assert!(window.result.is_some(), "the save continues like ADDICON");
        let icon = folders
            .path("app")
            .join("modgraphics")
            .join("data")
            .join("modgraphics")
            .join("icons")
            .join("icon_my_mill.png");
        let notice = format!(
            "Error: File not found: \r\n1400001000\r\n{}",
            icon.display()
        );
        let history = window.messages.history();
        let notices: Vec<&String> = history
            .iter()
            .filter(|text| text.starts_with("Error: File not found:"))
            .collect();
        assert_eq!(notices.len(), 1, "{history:?}");
        assert_eq!(notices[0], &notice);
        assert_eq!(history.last(), Some(&notice));
    }

    #[test]
    fn a_mod_is_saved_installed_and_replaced() {
        let folders = Folders::new();
        let missing_icon = format!(
            "Error: File not found: \r\n1400001000\r\n{}",
            folders
                .path("app")
                .join("modgraphics")
                .join("data")
                .join("modgraphics")
                .join("icons")
                .join("icon_my_mill.png")
                .display()
        );
        let model = "app/modgraphics/data/graphics/mill/mill";
        folders.write(&format!("{model}.cfg"), "<Model></Model>");
        folders.write(&format!("{model}.ifo"), "<Info></Info>");
        folders.write("app/modgraphics/data/graphics/mill/mill.dds", "");
        let mut request = folders.request();
        request.export.model = Some(ModelRequest::new("data/graphics/mill/mill.cfg".to_owned()));
        let mut window = folders.window(&request);
        then(|form| {
            form.set_text("$INPUT1", "5");
            form.set_text("$INPUT2", "8");
            None
        });
        then_click("$_OK");
        assert!(window.click_on(SAVE));
        assert_eq!(
            window.messages.history(),
            ["Saving...", "MOD installed.", missing_icon.as_str()]
        );
        let result = window.result.take().expect("saved");
        assert_eq!(result.folder_name, "_my_mill_aw");
        assert!(result.auto_install_models);
        let installed = folders.path("mods/_my_mill_aw");
        for folder in [&result.mod_dir, &installed] {
            let ifo = folder.join("data/graphics/mill/mill.ifo");
            let ifo = fs::read_to_string(ifo).expect("model");
            assert!(
                ifo.contains("<xf>2.5</xf>") && ifo.contains("<zf>-4</zf>"),
                "{ifo}"
            );
            assert!(folder.join("data/graphics/mill/mill.dds").is_file());
            let tag = fs::read_to_string(folder.join("modtool.tag")).expect("tag");
            assert_eq!(tag, "[ModTool]\r\nFactory\r\n");
        }

        // The mod exists now: "No" keeps it.
        let object = format!("app/EditorFiles/_tAll/{GUID} [Mill_MOD].xml");
        folders.write(&object, "");
        folders.write("app/new_mods/_my_mill_aw/old.txt", "");
        request.export.model = None;
        request.install.mods_dir = None;
        let mut window = folders.window(&request);
        then_click("$_NO");
        assert!(window.click_on(SAVE));
        assert!(window.result.is_none() && window.messages.history().is_empty());
        assert!(folders.path(&object).exists());
        let mut window = folders.window(&request);
        then_click("$_YES");
        assert!(window.click_on(SAVE));
        let result = window.result.take().expect("saved");
        assert!(!result.mod_dir.join("old.txt").exists());
        assert!(!folders.path(&object).exists());
        assert!(
            window
                .messages
                .history()
                .contains(&"Error installing MOD!".to_owned())
        );
        assert_eq!(window.messages.last(), Some(missing_icon.as_str()));

        // Without installing there is no second message.
        let mut window = folders.window(&request);
        window.type_in(NAME, "Other");
        window.form.set_checked(INSTALL, false);
        window.click_on(INSTALL);
        assert!(window.click_on(SAVE));
        assert_eq!(
            window.messages.history(),
            ["Saving...", missing_icon.as_str()]
        );
        assert!(folders.path("app/new_mods/_other/modtool.tag").is_file());
    }
}
