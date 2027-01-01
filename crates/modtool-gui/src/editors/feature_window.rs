//! What the Docklands and the Research window have in common: they edit copies
//! of the game's files in `Temp`, the costs and the trigger of one building,
//! and exchange their work as mods `dock_*` and `res_*` of `new_mods`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use modtool_features::costs::{CostSlot, StandaloneCosts};
use modtool_features::docklands::{export_mod_name, list_mods};
use modtool_features::settings::Settings;
use modtool_features::translation::sort_prefix;
use modtool_features::triggers;

use crate::data::loader::{CatalogLoader, LoadedCatalog, LoaderEvent};
use crate::data::texts::GameTexts;
use crate::editors::editor_tools::{
    Tools, trigger_output_state_from_ui, trigger_state_from_output,
};
use crate::editors::live_portrait::{LivePortrait, Look};
use crate::editors::object_icon::IconContext;
use crate::editors::object_picks::{PickerSeam, pick_quick};
use crate::editors::trigger_output::AssetPoolScope;
use crate::editors::trigger_panel::{self, TriggerPanel};
use crate::editors::trigger_state::TriggerState;
use crate::program::app::{APP_TITLE, LaunchOptions};
use crate::program::paths;
use crate::program::resources::Resources;
use crate::program::session::remember_editor_session;
use crate::tables;
use crate::ui::form::{COL_BACKCOLOR, COL_BLUE, COL_GREEN, Lang, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{CreateOptions, NativeForm, UiEvent, drain_events, pump_messages};
use crate::windows::quickload::QuickRequest;

/// Picture behind goods (`$G_DEFBACKBUTTON`).
pub(crate) const BACK_COMMON: &str = "back_common.bmp";
const BN_CLICKED: u16 = 0;
/// The game's objects usually come from memory. Only say so when it takes longer.
const LOADING_MESSAGE_AFTER: Duration = Duration::from_millis(700);

pub(crate) struct Feature {
    pub form: &'static str,
    /// The building whose costs and trigger are edited.
    pub guid: &'static str,
    /// Start of the names of its mods.
    pub prefix: &'static str,
    /// Default name of a mod and headline of the import list.
    pub name: &'static str,
    pub speaker: Speaker,
}

/// Who the window shows beside its lists: a still picture of `res`, and the
/// game's own portrait of them, which is shown alive in its place.
pub(crate) struct Speaker {
    pub var: &'static str,
    pub still: &'static str,
    /// The GUID of the game's Portrait asset.
    pub portrait: u32,
    /// The rows of the still picture in which nothing stands before the wall.
    pub wall: std::ops::Range<u32>,
    /// The framing that shows the portrait as the still picture shows it:
    /// how much nearer than the game's usual camera, and how far lower, in
    /// heights of the picture.
    pub zoom: f64,
    pub lower: f64,
}

pub(crate) struct FeatureWindow {
    feature: Feature,
    opts: LaunchOptions,
    pub resources: Resources,
    pub lang: Lang,
    pub form: NativeForm,
    pub messages: Messages,
    pub seam: PickerSeam,
    pub trigger: TriggerState,
    pub texts: GameTexts,
    /// The file with the costs (`$COST_XML_FILE`) and the shipped one.
    cost_files: (PathBuf, PathBuf),
    loaded: Option<LoadedCatalog>,
    loader: CatalogLoader,
    loading_message: bool,
    started: Instant,
    quit: bool,
    /// The portrait of the speaker, drawn alive.
    live: LivePortrait,
}

/// The parts that differ.
pub(crate) trait FeatureEditor {
    fn window(&mut self) -> &mut FeatureWindow;
    fn command(&mut self, var: &'static str, code: u16);
    fn notify(&mut self, var: &'static str, code: u32);
    fn right_click(&mut self, _var: &'static str) {}
    fn key(&mut self, _vk: u32) {}
    /// The game's objects are loaded now.
    fn show_pictures(&mut self);
    fn close(&mut self);
    /// After every round of messages.
    fn idle(&mut self) {}
}

pub(crate) fn run_loop(editor: &mut impl FeatureEditor) {
    let window = editor.window();
    let deadline = window
        .opts
        .auto_close_ms
        .map(|ms| window.started + Duration::from_millis(ms));
    loop {
        if editor.window().poll_loader() {
            editor.show_pictures();
        }
        let window = editor.window();
        if window.opts.exit_after_bind && !window.loader.is_loading() {
            window.quit();
        }
        if window.quit
            || deadline.is_some_and(|deadline| Instant::now() >= deadline)
            || !pump_messages(15)
        {
            break;
        }
        for event in drain_events() {
            dispatch(editor, event);
            if editor.window().quit {
                break;
            }
        }
        editor.idle();
        editor.window().tick_speaker();
    }
    let window = editor.window();
    remember_editor_session(window.form.hwnd, window.lang);
}

pub(crate) fn dispatch(editor: &mut impl FeatureEditor, event: UiEvent) {
    let window = editor.window();
    // A key goes to the control that has the focus (70122: Enter counts
    // wherever it is pressed in the window).
    let sender = match event {
        UiEvent::Key { window, .. } => unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetAncestor(
                window as _,
                windows_sys::Win32::UI::WindowsAndMessaging::GA_ROOT,
            ) as isize
        },
        _ => event.window(),
    };
    if sender != window.form.hwnd as isize {
        return;
    }
    match event {
        UiEvent::Close { .. } => editor.close(),
        UiEvent::Destroyed { .. } => window.quit(),
        UiEvent::Command { id, code, .. } => {
            if let Some(var) = window.form.var_by_control_id(id)
                && !window.command(var, code)
            {
                editor.command(var, code);
            }
        }
        UiEvent::Notify { id, code, .. } => {
            if let Some(var) = window.form.var_by_control_id(id) {
                editor.notify(var, code);
            }
        }
        UiEvent::ContextMenu { target, .. } => {
            if let Some(var) = window.form.var_by_hwnd(target as _) {
                editor.right_click(var);
            }
        }
        UiEvent::Key { vk, .. } => editor.key(vk),
        _ => {}
    }
}

/// `$NAME[3]` -> 3
pub(crate) fn index_of(var: &str, name: &str) -> Option<usize> {
    var.strip_prefix(name)?
        .strip_prefix('[')?
        .strip_suffix(']')?
        .parse()
        .ok()
}

impl FeatureWindow {
    /// Create the hidden window. The files with the costs are the one to edit
    /// and the shipped one.
    pub fn new(
        feature: Feature,
        opts: LaunchOptions,
        resources: Resources,
        cost_files: (PathBuf, PathBuf),
    ) -> Result<Self, String> {
        let lang = opts.lang;
        let spec = tables::form(feature.form)
            .ok_or_else(|| format!("form {} is missing", feature.form))?;
        let mut window = spec.window;
        window.title = APP_TITLE;
        let form = NativeForm::create(
            &window,
            spec.controls,
            spec.menus,
            &resources,
            lang,
            CreateOptions {
                position: opts.x.zip(opts.y),
                hidden: true,
                ..CreateOptions::default()
            },
        )?;
        let silent = opts.auto_close_ms.is_some() || opts.exit_after_bind;
        let mut loader = CatalogLoader::new();
        let mut texts = GameTexts::default();
        if !opts.no_load {
            if let Some(assets) = resources.assets.clone()
                && let Err(error) = loader.start(assets)
            {
                eprintln!("warning: {error}");
            }
            texts = resources.load_texts(lang).unwrap_or_default();
        }
        let mut window = Self {
            feature,
            messages: Messages::new(&resources, lang, silent),
            opts,
            resources,
            lang,
            form,
            seam: PickerSeam::default(),
            trigger: TriggerState::default(),
            texts,
            cost_files,
            loaded: None,
            loader,
            loading_message: false,
            started: Instant::now(),
            quit: false,
            live: LivePortrait::default(),
        };
        window.show_speaker();
        Ok(window)
    }

    /// From now on the game's portrait of the speaker, alive, in the place of
    /// the still picture that the window shows, if it can be drawn.
    pub(crate) fn show_speaker(&mut self) {
        let speaker = &self.feature.speaker;
        let resources = &self.resources;
        let look = |(width, height): (u32, u32)| {
            let file = resources.res_file(speaker.still)?;
            let still = crate::windows::icon_ui::decode_image(&file).ok()?;
            // The rows of the wall are those of the picture file.
            let high = still.height().max(1);
            let wall = speaker.wall.start * height / high..speaker.wall.end * height / high;
            let still = crate::ui::pictures::resized(&still, width, height);
            Some(Look::of_still(&still, wall, speaker.zoom, speaker.lower))
        };
        let wanted = (speaker.portrait, speaker.still);
        self.live
            .show(&self.form, resources, speaker.var, wanted, look);
    }

    /// The next frame of the speaker's portrait, or the still picture again.
    pub(crate) fn tick_speaker(&mut self) {
        if let Some(still) = self.live.tick(&self.form) {
            self.form
                .set_image(self.feature.speaker.var, &self.resources, still);
        }
    }

    /// The live portrait of the speaker, for the tests.
    #[cfg(test)]
    pub(crate) fn test_live(&mut self) -> &mut LivePortrait {
        &mut self.live
    }

    /// Show the window once it is filled (66000).
    pub fn reveal(&self) {
        crate::program::loading_screen::reveal(&self.form, false, self.lang, &self.resources);
    }

    pub fn resources(opts: &LaunchOptions) -> Resources {
        Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        )
    }

    pub fn quit(&mut self) {
        self.quit = true;
    }

    pub fn is_closed(&self) -> bool {
        self.quit
    }

    pub fn no_load(&self) -> bool {
        self.opts.no_load
    }

    /// `true` when loading has just finished.
    fn poll_loader(&mut self) -> bool {
        let mut finished = false;
        for event in self.loader.poll() {
            let LoaderEvent::Finished(result) = event else {
                continue;
            };
            finished = true;
            if std::mem::take(&mut self.loading_message) {
                self.messages.hide();
            }
            match *result {
                Ok(loaded) => self.loaded = Some(loaded),
                Err(error) => self.error(&format!("Could not load assets.xml:\n{error}")),
            }
        }
        if self.loader.is_loading()
            && !self.loading_message
            && self.started.elapsed() > LOADING_MESSAGE_AFTER
        {
            self.loading_message = true;
            self.messages
                .busy(self.form.hwnd, "Loading...", COL_BACKCOLOR);
        }
        finished
    }

    pub fn icons(&self) -> IconContext<'_> {
        IconContext {
            loaded: self.loaded.as_ref(),
            resources: &self.resources,
            texts: &self.texts,
            lang: self.lang,
        }
    }

    pub fn settings(&self) -> Settings {
        Settings::load(&paths::home(&self.resources))
            .map(|load| load.settings)
            .unwrap_or_default()
    }

    pub fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        let mut settings = self.settings();
        change(&mut settings);
        if let Err(error) = settings.save(&paths::home(&self.resources)) {
            eprintln!("warning: {error}");
        }
    }

    // Messages --------------------------------------------------------------

    /// A message that stays while the program works.
    pub fn busy(&mut self, text: &str) {
        self.messages.busy(self.form.hwnd, text, COL_BLUE);
    }

    pub fn success(&mut self) {
        self.messages
            .info(self.form.hwnd, "Success.", 800, COL_GREEN);
    }

    pub fn error(&mut self, text: &str) {
        self.messages.error(self.form.hwnd, text);
    }

    pub fn ask(&mut self, text: &str) -> bool {
        self.messages.ask(self.form.hwnd, "", text)
    }

    /// Show the result of an action announced with [`Self::busy`].
    pub fn done<E: std::fmt::Display>(&mut self, result: Result<(), E>) -> bool {
        match result {
            Ok(()) => {
                self.success();
                true
            }
            Err(error) => {
                self.error(&error.to_string());
                false
            }
        }
    }

    /// `INFOBOX`
    pub fn show_help(&self, topic: &str) {
        crate::windows::help::show(topic, self.lang, &self.resources);
    }

    /// `QUICKLOAD` for one object.
    pub fn pick(&mut self, filter: &str, tag: i32) -> Option<String> {
        pick_quick(
            &mut self.seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            self.loaded.as_ref(),
            &self.texts,
            &QuickRequest::new(filter, tag),
        )
        .into_iter()
        .next()
    }

    /// Controls that work alike in both windows. Returns whether `var` is one.
    fn command(&mut self, var: &str, code: u16) -> bool {
        let clicked = code == BN_CLICKED;
        if var == "$BTHELPTRIGGER" {
            if clicked {
                self.show_help("#trigger");
            }
            return true;
        }
        let panel = TriggerPanel {
            form: &self.form,
            lang: self.lang,
            resources: &self.resources,
            loaded: self.loaded.as_ref(),
            texts: &self.texts,
            seam: &mut self.seam,
            guid: self.feature.guid,
            scope: AssetPoolScope::Default,
        }
        .command(var, code, &self.trigger);
        if let Some(state) = panel {
            self.trigger = state;
            return true;
        }
        if let Some(slot) = index_of(var, "$COST_INGREDIENTS") {
            if clicked && let Some(guid) = self.pick("#_pProducts", 2) {
                self.show_ingredient(slot, &guid);
            }
            return true;
        }
        match var {
            "$COST_BT_SAVE" if clicked => self.save_costs(),
            "$COST_BT_RESTORE" if clicked => self.restore_costs(),
            "$COST_BT_SAVE" | "$COST_BT_RESTORE" => {}
            _ => return false,
        }
        true
    }

    // Trigger ---------------------------------------------------------------

    pub fn show_trigger(&mut self, state: &triggers::TriggerState) {
        self.trigger = trigger_state_from_output(state, &self.texts);
        self.trigger.bind = trigger_panel::bound();
        trigger_panel::show(&self.form, &self.resources, &self.trigger);
    }

    pub fn trigger_state(&self) -> triggers::TriggerState {
        trigger_output_state_from_ui(&self.trigger)
    }

    /// `FINDTRIGGERS($GUID)` when the window opens.
    pub fn find_trigger(&mut self) {
        let found = crate::data::save_tools::find_triggers(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            self.feature.guid,
            &self.trigger,
            AssetPoolScope::Default,
            false,
        );
        if let Some(state) = found {
            self.trigger = state;
            trigger_panel::show(&self.form, &self.resources, &self.trigger);
        }
    }

    // Costs (CREATECOSTGUI 68798, CHECKCOSTS 68826) ---------------------------

    pub fn show_costs(&self, costs: &StandaloneCosts) {
        for (slot, cost) in costs.ingredients.iter().enumerate() {
            self.show_ingredient(slot, &cost.ingredient);
            self.form
                .set_text(&format!("$COST_AMOUNTS[{slot}]"), &cost.amount);
        }
    }

    fn show_ingredient(&self, slot: usize, guid: &str) {
        let button = format!("$COST_INGREDIENTS[{slot}]");
        self.form
            .set_text(&format!("$COST_INGREDIENTSGUID[{slot}]"), guid);
        self.icons()
            .set_pure_png(&self.form, &button, guid, BACK_COMMON);
        self.form.update_tip(&button, &self.texts.text_for_id(guid));
    }

    /// The costs the window shows.
    pub fn costs(&self) -> StandaloneCosts {
        StandaloneCosts {
            ingredients: std::array::from_fn(|slot| CostSlot {
                ingredient: self.form.text(&format!("$COST_INGREDIENTSGUID[{slot}]")),
                amount: self.form.text(&format!("$COST_AMOUNTS[{slot}]")),
            }),
        }
    }

    /// `XML_SAVECOSTS` (68888)
    fn save_costs(&mut self) {
        let saved = self.costs().save_to_file(&self.cost_files.0, true);
        self.done(saved.map(|_| ()));
    }

    /// The costs of the game again, saved at once.
    fn restore_costs(&mut self) {
        let from_game = self.loaded.as_ref().and_then(|loaded| {
            let asset = loaded.index.first_node_for_guid(self.feature.guid)?;
            Some(StandaloneCosts::from_node(&loaded.document, asset))
        });
        let costs = match from_game {
            Some(costs) => Ok(costs),
            None => StandaloneCosts::from_file(&self.cost_files.1),
        };
        match costs {
            Ok(costs) => {
                self.show_costs(&costs);
                self.save_costs();
            }
            Err(error) => self.error(&error.to_string()),
        }
    }

    // Mods --------------------------------------------------------------------

    pub fn choose_mod(&mut self) -> Option<PathBuf> {
        let tools = Tools {
            hwnd: self.form.hwnd,
            lang: self.lang,
            resources: &self.resources,
            texts: &self.texts,
            loaded: self.loaded.as_ref(),
        };
        choose_mod(
            &tools,
            &mut self.messages,
            self.feature.prefix,
            self.feature.name,
        )
    }

    pub fn ask_export(&mut self) -> Option<PathBuf> {
        let tools = Tools {
            hwnd: self.form.hwnd,
            lang: self.lang,
            resources: &self.resources,
            texts: &self.texts,
            loaded: self.loaded.as_ref(),
        };
        ask_export(
            &tools,
            &mut self.messages,
            self.feature.prefix,
            self.feature.name,
        )
    }

    /// The end of an export. Both windows always ask before they install (69239).
    pub fn exported(&mut self, folder: &Path) {
        self.success();
        if paths::install_dir(&self.resources).is_some() && self.ask("Install MOD?") {
            Tools {
                hwnd: self.form.hwnd,
                lang: self.lang,
                resources: &self.resources,
                texts: &self.texts,
                loaded: self.loaded.as_ref(),
            }
            .install_mod(folder);
        }
    }
}

/// `SEPMODLOAD` (58796): the folder of the mod to import. `name` is the
/// headline of the list.
pub(crate) fn choose_mod(
    tools: &Tools<'_>,
    messages: &mut Messages,
    prefix: &str,
    name: &str,
) -> Option<PathBuf> {
    let folder = paths::new_mods_dir(tools.resources);
    let prefix = format!("{}{prefix}", sort_prefix(tools.settings().modtool_first));
    let mods = list_mods(&folder, &prefix);
    if mods.is_empty() {
        messages.info(tools.hwnd, "No mods found.", 800, COL_BLUE);
        return None;
    }
    let names: Vec<String> = mods
        .iter()
        .map(|name| name[prefix.len()..].to_owned())
        .collect();
    let chosen = messages.choose(tools, "Import", name, &names)?;
    let index = names.iter().position(|name| *name == chosen)?;
    messages.busy(tools.hwnd, "loading...", COL_BLUE);
    Some(folder.join(&mods[index]))
}

/// The folder for the exported mod (58044, 69221, 70224). `None` when
/// cancelled.
pub(crate) fn ask_export(
    tools: &Tools<'_>,
    messages: &mut Messages,
    prefix: &str,
    name: &str,
) -> Option<PathBuf> {
    let name = translate(tools.lang, name);
    let name = messages.prompt(tools.hwnd, "New MOD Name", &name, false)?;
    let name = export_mod_name(&name, prefix)?;
    let first = sort_prefix(tools.settings().modtool_first);
    let folder = paths::new_mods_dir(tools.resources).join(format!("{first}{name}"));
    if folder.exists() && !messages.ask(tools.hwnd, "", "Mod exists. Overwrite?") {
        return None;
    }
    messages.busy(tools.hwnd, "exporting...", COL_BLUE);
    Some(folder)
}

#[cfg(test)]
mod live_tests;
