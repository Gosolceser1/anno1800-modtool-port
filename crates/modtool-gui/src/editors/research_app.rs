//! The Research window (`CREATERESEARCHGUI` 69989-70245, form F52): costs and
//! working times of research objects, populations, costs and unlock trigger of
//! the institute. The files are edited by `modtool_features::research`.

use modtool_features::buildmenu::NameTable;
use modtool_features::costs::StandaloneCosts;
use modtool_features::research::{
    GODLIKE_GUIDS, GodlikeChecks, GodlikeForm, GodlikeTarget, QUALITIES, RESEARCH_CENTER_FILE,
    RESEARCH_CENTER_GUID, ResearchEditor, ResearchError, ResearchLayout,
};
use modtool_features::triggers::{TriggerCreateOptions, TriggerNames};
use modtool_mods::Guid;

use crate::editors::editor_tools::WaitCursor;
use crate::editors::feature_window::{
    self, BACK_COMMON, Feature, FeatureEditor, FeatureWindow, Speaker,
};
use crate::program::app::{EditorKind, LaunchOptions};
use crate::ui::form::{COL_BACKCOLOR, COL_GREEN, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{NativeForm, UiEvent};
use crate::ui::tool_dialog::{EN_CHANGE, LVN_ITEMCHANGED, NM_CLICK, NM_DBLCLK};
use crate::{data::guids, program::paths};

const FEATURE: Feature = Feature {
    form: "F52",
    guid: RESEARCH_CENTER_GUID,
    prefix: "res_",
    name: "Research",
    // A scholar: the game's portrait of the Scholars.
    speaker: Speaker {
        var: "$PICCAPTAIN",
        still: "researcher.jpg",
        portrait: 118_732,
        wall: 7..13,
        zoom: 1.02,
        lower: 0.15,
    },
};
const OBJECTS: &str = "$LGODLIKELIST";
const SAVE_BUTTON: &str = "$BTSAVEGODLIKE";
const AUTO_BUTTON: &str = "$BTSAVEGODLIKEAUTO";
/// Fields of an object, in the order of the ticks `$CBCRAFT[0..4]`.
const FIELDS: [&str; 5] = [
    "$IMINWORKFORCE",
    "$IMINWORKFORCETIME",
    "$IMAXWORKFORCE",
    "$IMAXWORKFORCETIME",
    "$IMAXPOINTS",
];
/// A double click ticks all rows of a group (45017-45046).
const GROUPS: [std::ops::Range<usize>; 4] = [0..5, 5..9, 9..13, 13..17];
const BN_CLICKED: u16 = 0;
const VK_RETURN: u32 = 0x0D;

pub struct ResearchApp {
    window: FeatureWindow,
    editor: ResearchEditor,
    /// The row whose values are shown.
    selected: Option<GodlikeTarget>,
    /// `$BTSAVEGODLIKEAUTO_VAL`: every change is saved to the ticked rows.
    auto: bool,
}

impl ResearchApp {
    pub fn new(opts: LaunchOptions) -> Result<Self, String> {
        let resources = FeatureWindow::resources(&opts);
        let home = paths::home(&resources);
        let settings = modtool_features::settings::Settings::load(&home)
            .map(|load| load.settings)
            .unwrap_or_default();
        let sources = resources
            .editor_files
            .clone()
            .unwrap_or_else(|| home.join("EditorFiles"));
        let layout = ResearchLayout::from_app_root(&home).with_editor_files(&sources);
        let cost_files = (
            layout.work_dir().join(RESEARCH_CENTER_FILE),
            sources.join("ResearchFeature").join(RESEARCH_CENTER_FILE),
        );
        let window = FeatureWindow::new(FEATURE, opts, resources, cost_files)?;
        let names = NameTable::from_pairs(
            GODLIKE_GUIDS.map(|guid| (guid.to_owned(), window.texts.text_for_id(guid))),
        );
        let mut editor = ResearchEditor::new(layout, names, settings.research_bonus);
        editor.trigger_cache = home.join("EditorFiles");
        editor.trigger_options =
            TriggerCreateOptions::default().with_reset_trigger(settings.create_reset_triggers);
        let mut trigger_names = TriggerNames::new();
        if let Ok(guid) = RESEARCH_CENTER_GUID.parse::<Guid>() {
            trigger_names.insert(guid, window.texts.text_for_id(RESEARCH_CENTER_GUID));
        }
        editor.trigger_names = trigger_names;
        let mut app = Self {
            window,
            editor,
            selected: None,
            auto: false,
        };
        let form = &app.window.form;
        form.listview_enable_checkboxes(OBJECTS);
        form.set_checked("$CBBONUSMODS", settings.research_bonus);
        form.set_checked("$CBAUTOSAVE", settings.research_autosave);
        for tick in 0..FIELDS.len() {
            form.set_checked(&format!("$CBCRAFT[{tick}]"), true);
        }
        // "Balancing ID" exists only for the program itself (70084).
        form.set_visible_var("$IGUID_TR", false);
        form.set_visible("F52-I0088", false);
        app.window
            .show_trigger(&modtool_features::research::default_research_trigger_state());
        if !app.window.no_load() {
            app.open();
        }
        app.window.reveal();
        Ok(app)
    }

    pub fn run_loop(&mut self) -> Option<EditorKind> {
        feature_window::run_loop(self);
        None
    }

    fn open(&mut self) {
        let opened = self.editor.open();
        self.check(opened);
        self.show_objects();
        self.show_all();
        self.window.find_trigger();
        self.show_costs();
    }

    // State -> window ---------------------------------------------------------

    /// `UPDATERESEARCH` (70332) and a click on the first row.
    fn show_all(&mut self) {
        self.show_populations();
        let trigger = self.editor.data.trigger_state;
        self.window.show_trigger(&trigger);
        self.window.form.listview_click(OBJECTS, 0);
        self.show_selected();
    }

    fn show_populations(&self) {
        let data = &self.editor.data;
        for (button, field, guid) in [
            (
                "$BTRESEARCHPOPULATION",
                "$IRESEARCHPOPULATION",
                &data.research_population,
            ),
            (
                "$BTCRAFTINGPOPULATION",
                "$ICRAFTINGPOPULATION",
                &data.item_crafting_workforce,
            ),
        ] {
            self.window.form.set_text(field, guid);
            self.window
                .form
                .set_text(button, &self.window.texts.text_for_id(guid));
        }
    }

    fn show_costs(&mut self) {
        let file = self.editor.layout.work_dir().join(RESEARCH_CENTER_FILE);
        match StandaloneCosts::from_file(&file) {
            Ok(costs) => self.window.show_costs(&costs),
            Err(error) => self.window.error(&error.to_string()),
        }
    }

    /// `REFRESHGODLIKES` (69950)
    fn show_objects(&self) {
        let form = &self.window.form;
        form.listview_clear(OBJECTS);
        for (index, row) in self.editor.refresh_godlikes().into_iter().enumerate() {
            let name = if row.is_item() {
                row.name
            } else {
                translate(self.window.lang, &row.name)
            };
            form.listview_add_row(OBJECTS, &[name, row.guid]);
            form.listview_set_row_color(OBJECTS, index, row.background);
        }
        form.listview_set_column_width(OBJECTS, 0, 300);
        form.listview_set_column_width(OBJECTS, 1, 0);
    }

    fn row_target(&self, row: usize) -> GodlikeTarget {
        GodlikeTarget::from_list_guid(&self.window.form.listview_cell(OBJECTS, row, 1))
    }

    /// `UPDATEONERESEARCH` (70469)
    fn show_selected(&mut self) {
        let Some(row) = self.window.form.listview_selected(OBJECTS) else {
            return;
        };
        let target = self.row_target(row);
        let selected = self.editor.select(&target);
        let Some(selection) = self.check(selected) else {
            return;
        };
        let form = &self.window.form;
        let icons = self.window.icons();
        match &target {
            GodlikeTarget::Quality(quality) => {
                let icon = self.window.resources.res_file("icon_item.png");
                icons.set_icon_file(
                    form,
                    "$PICICON",
                    &icon.unwrap_or_default().to_string_lossy(),
                    &selection.backdrop,
                );
                form.set_text(
                    "$SELGODLIKE",
                    &translate(self.window.lang, QUALITIES[quality.index()]),
                );
            }
            GodlikeTarget::Item(guid) => {
                icons.set_pure_png(form, "$PICICON", guid, BACK_COMMON);
                form.set_text("$SELGODLIKE", &selection.label);
            }
        }
        form.set_text("$IGUID_TR", &selection.balancing_guid);
        self.selected = Some(target);
        self.show_form();
    }

    fn show_form(&self) {
        let values = &self.editor.form;
        for (var, value) in FIELDS.into_iter().zip([
            &values.min_workforce,
            &values.min_time,
            &values.max_workforce,
            &values.max_time,
            &values.max_points_cost,
        ]) {
            self.window.form.set_text(var, value);
        }
    }

    // Window -> state ---------------------------------------------------------

    fn read_form(&self) -> GodlikeForm {
        let [
            min_workforce,
            min_time,
            max_workforce,
            max_time,
            max_points_cost,
        ] = FIELDS.map(|var| self.window.form.text(var));
        GodlikeForm {
            min_workforce,
            min_time,
            max_workforce,
            max_time,
            max_points_cost,
        }
    }

    fn read_checks(&self) -> GodlikeChecks {
        let ticked = |index| self.window.form.is_checked(&format!("$CBCRAFT[{index}]"));
        GodlikeChecks {
            min_workforce: ticked(0),
            min_time: ticked(1),
            max_workforce: ticked(2),
            max_time: ticked(3),
            max_points_cost: ticked(4),
        }
    }

    fn check<T>(&mut self, result: Result<T, ResearchError>) -> Option<T> {
        result
            .map_err(|error| self.window.error(&error.to_string()))
            .ok()
    }

    /// Run an action with the program's list of used GUIDs.
    fn with_guids<T>(&mut self, action: impl FnOnce(&mut ResearchEditor) -> T) -> T {
        let editor = &mut self.editor;
        guids::with_registry(&self.window.resources, |used| {
            std::mem::swap(used, &mut editor.registry);
            let result = action(editor);
            std::mem::swap(used, &mut editor.registry);
            result
        })
    }

    // Actions -------------------------------------------------------------------

    /// Save the ticked values to all ticked rows (70137-70155).
    fn save_to_ticked(&mut self, typed: bool) {
        let form = &self.window.form;
        let targets: Vec<GodlikeTarget> = (0..form.listview_count(OBJECTS))
            .filter(|row| form.listview_is_checked(OBJECTS, *row))
            .map(|row| self.row_target(row))
            .collect();
        self.editor.form = self.read_form();
        self.editor.checks = self.read_checks();
        if targets.is_empty() {
            return;
        }
        if !self.auto {
            self.window
                .messages
                .info(self.window.form.hwnd, "Saving...", 250, COL_GREEN);
        }
        let saved = self.editor.save_selected(&targets, typed);
        // "Save to selected" completes the times ("5" becomes "5:00").
        if self.check(saved).is_some() && !typed {
            self.show_form();
        }
    }

    /// "Auto": save what the user types. The original also did this when another
    /// row was selected, which overwrote the ticked rows with its values.
    fn field_changed(&mut self) {
        if self.auto && self.read_form() != self.editor.form {
            self.save_to_ticked(true);
        }
    }

    fn auto_clicked(&mut self) {
        self.auto = !self.auto;
        self.editor.form = self.read_form();
        let form = &self.window.form;
        form.set_enabled_var(SAVE_BUTTON, !self.auto);
        let color = if self.auto { COL_GREEN } else { COL_BACKCOLOR };
        form.set_bk_color_var(AUTO_BUTTON, Some(color));
    }

    fn tick_group(&self) {
        let form = &self.window.form;
        let Some(row) = form.listview_selected(OBJECTS) else {
            return;
        };
        let tick = !form.listview_is_checked(OBJECTS, row);
        if let Some(group) = GROUPS.into_iter().find(|group| group.contains(&row)) {
            for row in group.start..group.end.min(form.listview_count(OBJECTS)) {
                form.listview_set_checked(OBJECTS, row, tick);
            }
        }
    }

    fn bonus_clicked(&mut self) {
        let bonus = self.window.form.is_checked("$CBBONUSMODS");
        self.window
            .change_settings(|settings| settings.research_bonus = bonus);
        let changed = self.editor.toggle_bonus_mods(bonus);
        self.check(changed);
        self.show_all();
        // The new list has no selected row (70167).
        self.show_objects();
    }

    fn pick_population(&mut self, crafting: bool) {
        let filter = if crafting {
            "_pProductsWorkforce"
        } else {
            "_lPopulation"
        };
        if let Some(guid) = self.window.pick(filter, 2) {
            let saved = if crafting {
                self.editor.set_crafting_population(&guid)
            } else {
                self.editor.set_research_population(&guid)
            };
            self.check(saved);
            self.show_populations();
        }
    }

    /// `SAVERESEARCH` (70246)
    fn save(&mut self) -> Result<(), ResearchError> {
        self.editor.data.trigger_state = self.window.trigger_state();
        self.with_guids(ResearchEditor::save_research).map(|_| ())
    }

    fn save_clicked(&mut self) {
        self.window.busy("Saving...");
        let saved = self.save();
        self.window.done(saved);
    }

    fn restore(&mut self) {
        if self.window.ask("Really restore all settings?") {
            self.window.busy("Restoring...");
            let restored = {
                let _wait = WaitCursor::new();
                self.editor.restore().map(|_| ())
            };
            self.show_all();
            self.show_costs();
            self.window.done(restored);
        }
    }

    /// `LOADRESEARCH` (69535)
    fn import(&mut self) {
        if let Some(package) = self.window.choose_mod() {
            let imported = self.editor.import_mod(&package).map(|_| ());
            self.show_all();
            self.show_costs();
            self.window.done(imported);
        }
    }

    fn export(&mut self) {
        let Some(folder) = self.window.ask_export() else {
            return;
        };
        self.editor.data.trigger_state = self.window.trigger_state();
        let exported = {
            let _wait = WaitCursor::new();
            self.with_guids(|editor| editor.export_mod(&folder))
        };
        match exported {
            Ok(_) => self.window.exported(&folder),
            Err(error) => self.window.error(&error.to_string()),
        }
    }

    // For the window tests --------------------------------------------------------

    pub fn form(&self) -> &NativeForm {
        &self.window.form
    }

    pub fn messages(&mut self) -> &mut Messages {
        &mut self.window.messages
    }

    pub fn editor(&self) -> &ResearchEditor {
        &self.editor
    }

    /// The object the next selection window returns.
    pub fn pick_next(&mut self, guid: &str) {
        self.window.seam.picked = Some(guid.to_owned());
    }

    pub fn is_closed(&self) -> bool {
        self.window.is_closed()
    }

    pub fn handle(&mut self, event: UiEvent) {
        feature_window::dispatch(self, event);
    }
}

impl FeatureEditor for ResearchApp {
    fn window(&mut self) -> &mut FeatureWindow {
        &mut self.window
    }

    fn command(&mut self, var: &'static str, code: u16) {
        if code == EN_CHANGE && FIELDS.contains(&var) {
            self.field_changed();
            return;
        }
        if code != BN_CLICKED {
            return;
        }
        match var {
            SAVE_BUTTON => self.save_to_ticked(false),
            AUTO_BUTTON => self.auto_clicked(),
            "$CBBONUSMODS" => self.bonus_clicked(),
            "$BTHELPRESEARCH" => self.window.show_help("#research"),
            "$BTCLOSERESEARCH" => self.close(),
            _ => {
                match var {
                    "$BTRESEARCHPOPULATION" => self.pick_population(false),
                    "$BTCRAFTINGPOPULATION" => self.pick_population(true),
                    "$BTRESTORERESEARCH" => self.restore(),
                    "$BTLOADRESEARCH" => self.import(),
                    "$BTSAVERESEARCH" => self.save_clicked(),
                    "$BTEXPORTRESEARCH" => self.export(),
                    _ => return,
                }
                self.window.form.set_focus_var(SAVE_BUTTON);
            }
        }
    }

    fn notify(&mut self, var: &'static str, code: u32) {
        if var != OBJECTS {
            return;
        }
        match code {
            NM_DBLCLK => self.tick_group(),
            NM_CLICK => self.show_selected(),
            LVN_ITEMCHANGED => {
                let row = self.window.form.listview_selected(OBJECTS);
                let target = row.map(|row| self.row_target(row));
                if target.is_some() && target != self.selected {
                    self.show_selected();
                }
            }
            _ => {}
        }
    }

    /// Enter is "Save to selected" (70124).
    fn key(&mut self, vk: u32) {
        if vk == VK_RETURN {
            self.save_to_ticked(false);
        }
    }

    fn show_pictures(&mut self) {
        if let Some(GodlikeTarget::Item(guid)) = &self.selected {
            self.window
                .icons()
                .set_pure_png(&self.window.form, "$PICICON", guid, BACK_COMMON);
        }
        self.window.show_costs(&self.window.costs());
    }

    /// Saves without a question, but only with "Autosave" (70209).
    fn close(&mut self) {
        let autosave = self.window.form.is_checked("$CBAUTOSAVE");
        self.window
            .change_settings(|settings| settings.research_autosave = autosave);
        if autosave {
            self.window.busy("Saving...");
            if let Err(error) = self.save() {
                self.window.error(&error.to_string());
                return;
            }
            self.window.messages.hide();
        }
        self.window.quit();
    }
}
