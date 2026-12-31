//! Fertility editor (`CREATEFERTILITYGUI`, 58707, form F29): which goods can
//! grow in which region. It edits copies of the game's files in
//! `Temp\Fertility` and exchanges them as mods `0fert_*`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use modtool_core::asset_xml::Document;
use modtool_core::autoit::read_text;
use modtool_features::docklands::{export_workspace, unpack_mod_into};
use modtool_features::editors::{
    FERTILITY_FIELDS, FERTILITY_GUIDS, FERTILITY_REGION_RIDS, FERTILITY_ROWS, FertilityCheck,
    FertilityChecks, fert_restore, fert_save, fert_update,
};
use modtool_features::settings::AppPaths;
use modtool_tools::beautify::beautify_modops;
use windows_sys::Win32::Foundation::HWND;

use crate::data::texts::GameTexts;
use crate::editors::editor_tools::{Tools, WaitCursor};
use crate::editors::feature_window::{ask_export, choose_mod};
use crate::program::app::APP_TITLE;
use crate::program::paths;
use crate::program::resources::Resources;
use crate::ui::form::{COL_GREEN, ControlSpec, Kind, Lang, Rect};
use crate::ui::messages::Messages;
use crate::ui::native::{NativeForm, UiEvent, message_box};
use crate::ui::tool_dialog::{ToolDialog, create_form_with, run};

/// Irrigation of the fields and the regions they grow in.
const FARM_FIX: &str = "000000 [FarmFix].xml";
const PREFIX: &str = "0fert_";

/// The box of a region (0-3) and a fertility (0-29).
pub fn check_var(region: usize, row: usize) -> String {
    format!("$CFERTILITIES[{}][{}]", region + 1, row + 1)
}

/// The table has one tab per region with its first box; the other boxes stand
/// four in a row (58759), 21 instead of 24 pixels apart, so that the eighth row
/// for herbs and orchids fits. Their texts come from the game.
fn controls(texts: &GameTexts) -> Vec<ControlSpec> {
    static VARS: OnceLock<Vec<String>> = OnceLock::new();
    let vars = VARS.get_or_init(|| {
        (0..4 * FERTILITY_ROWS)
            .map(|index| check_var(index / FERTILITY_ROWS, index % FERTILITY_ROWS))
            .collect()
    });
    let leak = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
    let names = FERTILITY_GUIDS.map(|guid| leak(texts.text_for_id(guid)));
    let table = crate::tables::form("F29").expect("window F29").controls;
    let mut controls = Vec::with_capacity(table.len() + vars.len());
    let mut region = 0;
    for spec in table {
        match spec.kind {
            Kind::TabItem if !spec.var.is_empty() => {
                let text = leak(texts.text_for_id(FERTILITY_REGION_RIDS[region]));
                controls.push(ControlSpec {
                    text_en: text,
                    text_de: text,
                    ..*spec
                });
            }
            Kind::Checkbox => {
                for (row, name) in names.into_iter().enumerate() {
                    let (x, y) = ((row % 4) as i32, (row / 4) as i32);
                    controls.push(ControlSpec {
                        var: &vars[region * FERTILITY_ROWS + row],
                        text_en: name,
                        text_de: name,
                        tooltip_en: FERTILITY_GUIDS[row],
                        tooltip_de: FERTILITY_GUIDS[row],
                        rect: Rect::new(24 + 160 * x, 88 + 21 * y, 160, 20),
                        ..*spec
                    });
                }
                region += 1;
            }
            _ => controls.push(*spec),
        }
    }
    controls
}

/// The file of a region: its number, then its name in some language.
fn region_file(folder: &Path, region: &str) -> Option<PathBuf> {
    let start = format!("{region} ");
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(&start))
        })
}

fn read(path: &Path) -> Result<Document, String> {
    let failed = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let text = read_text(path).map_err(|error| failed(&error))?;
    Document::parse(&text).map_err(|error| failed(&error))
}

pub struct FertilityDialog {
    pub form: NativeForm,
    pub messages: Messages,
    resources: Resources,
    lang: Lang,
    texts: GameTexts,
    /// `Temp\Fertility`
    folder: PathBuf,
}

impl FertilityDialog {
    /// `silent` records messages instead of showing them (tests).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        silent: bool,
    ) -> Result<Self, String> {
        let texts = resources.load_texts(lang).unwrap_or_default();
        let controls = Box::leak(controls(&texts).into_boxed_slice());
        let mut dialog = Self {
            form: create_form_with("F29", Some(controls), parent, lang, resources)?,
            messages: Messages::new(resources, lang, silent),
            resources: resources.clone(),
            lang,
            texts,
            folder: paths::home(resources).join("Temp/Fertility"),
        };
        if !dialog.folder.is_dir() {
            dialog.restore()?;
        }
        dialog.update()?;
        Ok(dialog)
    }

    /// `FERTRESTORE` (58198)
    fn restore(&self) -> Result<(), String> {
        let shipped = self
            .resources
            .editor_files
            .as_deref()
            .unwrap_or(Path::new(""));
        let game = AppPaths::new(paths::home(&self.resources)).assets_xml();
        fert_restore(&shipped.join("Fertility"), &self.folder, &game)
            .map_err(|error| error.to_string())
    }

    /// `FERTUPDATE` (58149): tick what the files contain.
    fn update(&mut self) -> Result<(), String> {
        let regions = FERTILITY_REGION_RIDS
            .iter()
            .map(|region| match region_file(&self.folder, region) {
                Some(file) => read(&file),
                None => Document::parse("<ModOps/>").map_err(|error| error.to_string()),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let farm_fix = read(&self.folder.join(FARM_FIX)).ok();
        let checks = fert_update(&regions, farm_fix.as_ref()).map_err(|error| error.to_string())?;
        for region in 0..4 {
            for row in 0..FERTILITY_ROWS {
                let state = checks.get(region, row).autoit_state();
                self.form.set_check_state(&check_var(region, row), state);
            }
        }
        Ok(())
    }

    fn checks(&self) -> FertilityChecks {
        let mut checks = FertilityChecks::new();
        for region in 0..4 {
            for row in 0..FERTILITY_ROWS {
                let state = self.form.check_state(&check_var(region, row));
                checks.set(region, row, FertilityCheck::from_autoit_state(state));
            }
        }
        checks
    }

    /// Write the ticks to the files in `Temp\Fertility` (58053-58133).
    fn save_files(&self) -> Result<(), String> {
        let mut files = Vec::new();
        for region in FERTILITY_REGION_RIDS {
            let file = region_file(&self.folder, region)
                .ok_or_else(|| format!("{}\\{region}: not found", self.folder.display()))?;
            files.push(file);
        }
        let mut documents = files
            .iter()
            .map(|file| read(file))
            .collect::<Result<Vec<_>, _>>()?;
        let names = FERTILITY_FIELDS
            .iter()
            .map(|field| ((*field).to_owned(), self.texts.text_for_id(field)))
            .collect();
        let saved =
            fert_save(&self.checks(), &mut documents, &names).map_err(|error| error.to_string())?;
        files.push(self.folder.join(FARM_FIX));
        // BEAUTIFYXML (58094) only for the regions
        let mut contents = documents
            .iter()
            .map(|document| beautify_modops(&document.to_string()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        contents.push(saved.farm_fix);
        for (file, text) in files.iter().zip(contents) {
            fs::write(file, text).map_err(|error| format!("{}: {error}", file.display()))?;
        }
        Ok(())
    }

    /// `FERTSAVE` (58035)
    /// The files change only after the name is given; the original empties the
    /// irrigation file first (58044) and loses it on Cancel.
    fn save(&mut self) {
        let tools = Tools {
            hwnd: self.form.hwnd,
            lang: self.lang,
            resources: &self.resources,
            texts: &self.texts,
            loaded: None,
        };
        let Some(target) = ask_export(&tools, &mut self.messages, PREFIX, "Fertility") else {
            return;
        };
        let saved = {
            let _wait = WaitCursor::new();
            self.save_files().and_then(|()| {
                export_workspace(&self.folder, &target, "Fertility settings")
                    .map_err(|error| error.to_string())
            })
        };
        if let Err(error) = saved {
            self.messages.error(self.form.hwnd, &error);
            return;
        }
        self.messages
            .info(self.form.hwnd, "Success.", 800, COL_GREEN);
        // ASKAUTOINSTALL (58842)
        if paths::install_dir(&self.resources).is_some()
            && (tools.settings().auto_install
                || self.messages.ask(self.form.hwnd, "", "Install MOD?"))
        {
            tools.install_mod(&target);
        }
    }

    /// `$BTRESTOREFRT` (58787)
    fn import(&mut self) -> Result<(), String> {
        let tools = Tools {
            hwnd: self.form.hwnd,
            lang: self.lang,
            resources: &self.resources,
            texts: &self.texts,
            loaded: None,
        };
        let Some(source) = choose_mod(&tools, &mut self.messages, PREFIX, "Fertility") else {
            return Ok(());
        };
        unpack_mod_into(&source, &self.folder, &[]).map_err(|error| error.to_string())?;
        let _ = fs::remove_dir_all(self.folder.join("data"));
        self.messages.hide();
        self.update()
    }

    fn click(&mut self, var: &str) -> bool {
        let done = match var {
            "$BTHELPFERT" => {
                crate::windows::help::show("#fertilities", self.lang, &self.resources);
                Ok(())
            }
            "$BTSAVEFRT" => {
                self.save();
                Ok(())
            }
            "$BTRESTOREFRT" => self.import(),
            "$BTRESTOREALLFRT" => self.restore().and_then(|()| self.update()),
            "$BTCANCELFRT" => return true,
            _ => Ok(()),
        };
        if let Err(error) = done {
            self.messages.error(self.form.hwnd, &error);
        }
        false
    }
}

impl ToolDialog for FertilityDialog {
    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        if event.window() != self.form.hwnd as isize {
            return false;
        }
        match event {
            UiEvent::Close { .. } => true,
            // The tab of a region
            UiEvent::Notify { id, .. } => {
                self.form.sync_tab_from_control(id);
                false
            }
            UiEvent::Command { id, code: 0, .. } => self
                .form
                .var_by_control_id(id)
                .is_some_and(|var| self.click(var)),
            _ => false,
        }
    }
}

/// Run the window above `parent`.
pub fn edit_fertilities(parent: HWND, lang: Lang, resources: &Resources) {
    match FertilityDialog::open(parent, lang, resources, false) {
        Ok(dialog) => {
            run(dialog, parent, resources);
        }
        Err(error) => {
            message_box(parent, &error, APP_TITLE, 0x30);
        }
    }
}
