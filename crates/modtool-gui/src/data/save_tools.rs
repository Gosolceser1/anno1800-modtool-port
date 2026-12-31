//! What every editor does around saving a mod: the program's list of used
//! GUIDs, the checks before saving, the triggers of the new object, and the
//! steps that make a saved mod known to the running program.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use modtool_features::buildmenu::{
    BuildMenuLayout, UpdateBuildMenusOptions, update_build_menus_with_progress,
};
use modtool_features::icons::{IconLibrary, object_saved};
use modtool_features::modmanager::{
    PickupLayout, mod_get_guid, pickup_mods_internal, remember_production_chains, sorter,
    underscore_mods,
};
use modtool_features::settings::Settings;
use modtool_features::translation::GameTextDictionary;
use modtool_mods::{Guid, GuidRegistry};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

use crate::data::guids;
use crate::data::loader::LoadedCatalog;
use crate::data::modtool_data::ModToolBlock;
use crate::data::texts::GameTexts;
use crate::editors::editor_tools::{
    trigger_asset_pools, trigger_editor_files, trigger_output_state_from_ui,
    trigger_state_from_output,
};
use crate::editors::object_icon::IconContext;
use crate::editors::trigger_output::{AssetPoolScope, TriggerCacheStore};
use crate::editors::trigger_state::{TriggerMode, TriggerState, TriggerTarget};
use crate::program::app::EditorKind;
use crate::program::resources::Resources;
use crate::ui::form::{Lang, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{NativeForm, pump_messages, status};
use crate::windows::createmod_ui::CreateModResult;
use crate::windows::popups::{
    Choice, ProgressOptions, ProgressOverlay, YesNoOptions, YesNoResult, choose, yes_no,
};
use modtool_features::triggers::{TriggerDefinitionFile, TriggerRole};

/// `$G_BASEGUIDLOWEST`
const LOWEST: u32 = modtool_features::export::BASE_GUID_LOWEST;

pub(crate) fn settings(app_root: &Path) -> Settings {
    Settings::load(app_root)
        .map(|load| load.settings)
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Start (_STARTUP 43077-43079)
// ---------------------------------------------------------------------------

/// The last start-up steps: take the shared mods over from the game, bring all
/// mods to the chosen load order, collect the used GUIDs and build the
/// construction menu with the installed mods.
pub(crate) fn start_session(resources: &Resources) {
    let home = crate::program::paths::home(resources);
    let settings = settings(&home);
    take_over_shared_mods(
        &crate::program::paths::game_mods_dir(resources),
        &crate::program::paths::new_mods_dir(resources),
        settings.modtool_first,
    );
    if let Err(error) = underscore_mods(
        &crate::program::paths::game_dir(resources),
        &crate::program::paths::new_mods_dir(resources),
        settings.modtool_first,
        false,
    ) {
        eprintln!("warning: {error}");
    }
    if let Err(error) = crate::data::guids::refresh(resources) {
        eprintln!("warning: {error}");
    }
    refresh_build_menus(resources, &home);
}

/// The mods that several editors add to, as they are installed in the game
/// (43072-43075).
fn take_over_shared_mods(game_mods: &Path, new_mods: &Path, modtool_first: bool) {
    for name in ["0Global", "0GlobalStart", "0Chains", "0Menus"] {
        let folder = format!("{}{name}", sorter(modtool_first));
        let source = game_mods.join(&folder);
        let target = new_mods.join(&folder);
        if source.is_dir()
            && let Err(error) = modtool_core::files::copy_tree(&source, &target)
        {
            eprintln!("warning: {}: {error}", target.display());
        }
    }
}

/// Read the user's base GUID again (`$G_BASEGUID`), after a settings change.
pub(crate) fn refresh_base_guid(resources: &Resources) {
    if guids::guid_session_base().is_some() {
        let base = settings(&crate::program::paths::home(resources)).base_guid;
        guids::start_guid_session(u64::from(base), &guids::used_guids());
    }
}

/// `UPDATEBUILDMENUS()` (74393) with the settings of `app_root`: put the
/// construction menu of the editors together from the original one and the
/// installed mods. When that takes long, the user may choose mods to leave out
/// (once per start).
pub(crate) fn refresh_build_menus(resources: &Resources, app_root: &Path) {
    static ASKED: AtomicBool = AtomicBool::new(false);
    let settings = settings(app_root);
    let lang = settings.language;
    let layout = BuildMenuLayout::new(app_root, crate::program::paths::game_mods_dir(resources))
        .with_modtool_first(settings.modtool_first);
    let ignored = crate::windows::ignore_ui::load_ignore_cache(&app_root.join("Temp/ignore.cache"));
    let options = UpdateBuildMenusOptions {
        use_global_menu: settings.use_global_menu,
        ignore_mods: &ignored,
        ..Default::default()
    };
    let owner = unsafe { GetActiveWindow() };
    let title = translate(lang, "Updating construction menu");
    let started = Instant::now();
    let progress = ProgressOptions {
        parent: (!owner.is_null()).then_some(owner),
        ..ProgressOptions::main(title.clone(), "")
    };
    let mut window = ProgressOverlay::open(&progress, resources).ok();
    let mut choose_mods = false;
    let result = update_build_menus_with_progress(&layout, &options, &mut |index, count, name| {
        if let Some(window) = &mut window {
            window.set_progress((100 * index / count.max(1)) as i32, &title, name);
        }
        if started.elapsed() > Duration::from_secs(5) && !ASKED.swap(true, Ordering::Relaxed) {
            let question = "This takes a long time... Disable problem mods from scanning?";
            choose_mods = Messages::new(resources, lang, false).ask(owner, "", question);
        }
        !choose_mods
    });
    drop(window);
    if let Err(error) = result {
        eprintln!("warning: construction menus: {error}");
    }
    if choose_mods {
        crate::windows::ignore_ui::ignore_mods(owner, lang, resources);
    }
}

// ---------------------------------------------------------------------------
// Checks before saving
// ---------------------------------------------------------------------------

/// `PERFORMSAVECHECKS` (55944), first part: triggers without a target get the
/// original's default. Returns whether something changed, so the caller can
/// show the new values.
pub(crate) fn fill_empty_triggers(state: &mut TriggerState, texts: &GameTexts) -> bool {
    let (targets, guid) = match state.mode {
        TriggerMode::Always | TriggerMode::Unset => return false,
        TriggerMode::Population => (
            [&mut state.unhide_population, &mut state.unlock_population],
            "15000000",
        ),
        TriggerMode::Objects | TriggerMode::Unlock => (
            [&mut state.unhide_object, &mut state.unlock_object],
            "1010266",
        ),
    };
    let mut changed = false;
    for target in targets {
        if target.guid.trim().is_empty() {
            *target = TriggerTarget {
                label: texts.text_for_id(guid),
                guid: guid.to_owned(),
                amount: if state.mode == TriggerMode::Population {
                    target.amount.clone()
                } else {
                    "1".to_owned()
                },
            };
            changed = true;
        }
        if state.mode == TriggerMode::Population
            && target.amount.trim().parse::<i64>().unwrap_or(0) == 0
        {
            target.amount = "1".to_owned();
            changed = true;
        }
    }
    changed
}

/// Region of a workforce (`CHECKCONSISTENCY` 53959).
fn workforce_region(guid: &str) -> Option<&'static str> {
    Some(match guid.trim() {
        "1010052" | "1010115" | "1010116" | "1010117" | "1010128" | "124478" => "Moderate",
        "1010366" | "1010367" | "5406" => "Colony01",
        "112653" | "112654" => "Arctic",
        "114340" | "114341" => "Africa",
        _ => return None,
    })
}

/// `CHECKCONSISTENCY` (53959) for Farm and Factory: ask before saving when the
/// workforce does not belong to the building's regions. The second maintenance
/// row wins, like in the original. `false` stops saving.
pub(crate) fn check_consistency(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    maintenance: [&str; 2],
    regions: &str,
) -> bool {
    let region = workforce_region(maintenance[1]).or_else(|| workforce_region(maintenance[0]));
    if region.is_none_or(|region| regions.contains(region)) {
        return true;
    }
    let text = format!(
        "{}\r\n{}",
        translate(lang, "Workforce: region mismatch"),
        translate(lang, "Continue?")
    );
    let options = YesNoOptions {
        text: &text,
        ..Default::default()
    };
    yes_no(parent, lang, resources, &options) == YesNoResult::Yes
}

// ---------------------------------------------------------------------------
// Triggers
// ---------------------------------------------------------------------------

/// `FINDTRIGGERS($GUID, $FORCE)` (63313). Loading an object uses `force =
/// false`, the find button `true`. `None` when nothing could be searched.
#[allow(clippy::too_many_arguments)]
pub(crate) fn find_triggers(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    guid: &str,
    current: &TriggerState,
    scope: AssetPoolScope,
    force: bool,
) -> Option<TriggerState> {
    let target = guid.trim().parse::<Guid>().ok()?;
    let root = trigger_editor_files(resources)?;
    let store = trigger_store(&root);
    let (pools, warnings) = if !force && store.cache_path(target).is_file() {
        Default::default()
    } else {
        // FINDINASSETPOOL (63131) shows a progress window.
        let mut options = ProgressOptions::main(translate(lang, "Searching..."), "");
        options.parent = Some(parent);
        let mut window = None;
        trigger_asset_pools(resources, scope, &mut |percent, file| {
            let window = window.get_or_insert_with(|| ProgressOverlay::open(&options, resources));
            if let Ok(window) = window {
                window.set_progress(percent as i32, "", file);
                pump_messages(0);
            }
        })
    };
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    let context = IconContext {
        loaded: None,
        resources,
        texts,
        lang,
    };
    // 63446-63469: without an answer the first trigger is taken.
    let mut ask = |role: TriggerRole, found: &[TriggerDefinitionFile]| {
        let names: Vec<String> = found
            .iter()
            .filter_map(|trigger| Some(trigger.path.file_name()?.to_string_lossy().into_owned()))
            .collect();
        let subtitle = match role {
            TriggerRole::Unlock => "Select unlock trigger",
            TriggerRole::Unhide => "Select unhide trigger",
        };
        let choice = Choice {
            title: &translate(lang, "Multiple triggers found"),
            subtitle: &translate(lang, subtitle),
            size: (300, 200),
            ..Choice::new(&names)
        };
        let chosen = choose(parent, &context, &choice)?.pop()?;
        names.iter().position(|name| *name == chosen)
    };
    let current_state = trigger_output_state_from_ui(current);
    let outcome = store
        .find_triggers(&pools, target, force, &current_state, &mut ask)
        .map_err(|error| eprintln!("warning: FINDTRIGGERS: {error}"))
        .ok()?;
    let mut state = outcome.state().map_or_else(
        || current.clone(),
        |state| trigger_state_from_output(state, texts),
    );
    state.bind = current.bind;
    Some(state)
}

fn trigger_store(root: &Path) -> TriggerCacheStore {
    TriggerCacheStore::new(root)
        .with_base_guid(LOWEST)
        .with_prefer_mods(crate::windows::quickload::memory().prefer_mods)
}

/// `SAVETRIGGERS($GUID)` (63261): remember the triggers of a mod object.
pub(crate) fn save_triggers(app_root: &Path, guid: &str, state: &TriggerState) {
    let Ok(guid) = guid.trim().parse::<Guid>() else {
        return;
    };
    let store = trigger_store(&app_root.join("EditorFiles"));
    if let Err(error) = store.save_state(guid, &trigger_output_state_from_ui(state), false) {
        eprintln!("warning: SAVETRIGGERS: {error}");
    }
}

/// All GUIDs that `GETFREEGUID` must not return.
fn used_guid_registry(loaded: Option<&LoadedCatalog>) -> GuidRegistry {
    let session = guids::guid_session_base().and_then(|base| u32::try_from(base).ok());
    let mut registry = GuidRegistry::with_base(session.unwrap_or(LOWEST));
    if let Some(loaded) = loaded {
        registry.collect_catalog(&loaded.catalog);
    }
    if session.is_some() {
        for guid in guids::used_guids() {
            if let Ok(guid) = u32::try_from(guid)
                && guid > 0
            {
                registry.insert(Guid::new(guid), "used");
            }
        }
    }
    registry
}

fn remember_used_guids(registry: &GuidRegistry) {
    if guids::guid_session_base().is_some() {
        guids::remember(registry);
    }
}

/// `XML_OUTPUTTRIGGERRESET` (54668): a trigger that registers all triggers of
/// the ModOps document `xml` again, when the user's setting asks for it. Farm,
/// Factory, Vehicle and Public call it once their other ModOps are written.
pub(crate) fn append_reset_trigger(
    xml: String,
    loaded: Option<&LoadedCatalog>,
    resources: &Resources,
) -> Result<String, String> {
    if !settings(&crate::program::paths::home(resources)).create_reset_triggers {
        return Ok(xml);
    }
    let mut registry = used_guid_registry(loaded);
    let document = modtool_core::asset_xml::Document::parse(&xml).map_err(|e| e.to_string())?;
    for guid in modtool_features::export::standard_guids_in_document(&document) {
        if let Ok(guid) = guid.trim().parse::<u32>()
            && guid > 0
        {
            registry.insert(Guid::new(guid), "exported");
        }
    }
    let xml = crate::editors::trigger_output::append_reset(xml, &mut registry)?;
    remember_used_guids(&registry);
    Ok(xml)
}

/// Input of [`append_export_triggers`].
pub(crate) struct ExportTriggers<'a> {
    pub guid: &'a str,
    /// GUIDs this export already uses for texts or chains.
    pub extra_guids: &'a [&'a str],
    pub state: &'a TriggerState,
    /// `$CHAINGUID`, unlocked together with the object.
    pub chain_guid: Option<&'a str>,
    /// Call [`append_reset_trigger`] directly after the triggers. Editors
    /// that write other ModOps in between call it themselves.
    pub reset: bool,
    /// `SAVEPUBLIC` (60734) writes triggers for objects of the game, too.
    pub for_game_objects: bool,
}

/// Was another trigger chosen than the one the game has for the object? The
/// "bind" box is a setting of the program, and numbers without a chosen kind
/// of trigger are no trigger.
pub(crate) fn trigger_chosen(now: &TriggerState, game: &TriggerState) -> bool {
    let now = TriggerState {
        bind: game.bind,
        ..now.clone()
    };
    now.mode != game.mode || now.mode != TriggerMode::Unset && now != *game
}

/// `OUTPUTTRIGGERS` (54791): add the triggers of a mod object to the ModOps
/// document. Returns the document, lint notes and the `$GGUIDCOLLECTOR` part
/// (`<guid> (trigger unhide);…`).
pub(crate) fn append_export_triggers(
    output: &str,
    triggers: &ExportTriggers<'_>,
    texts: &GameTexts,
    loaded: Option<&LoadedCatalog>,
    resources: &Resources,
) -> Result<(String, Vec<String>, String), String> {
    let unchanged = || (output.to_owned(), Vec::new(), String::new());
    let Ok(number) = triggers.guid.trim().parse::<u32>() else {
        return Ok(unchanged());
    };
    let asset = Guid::new(number);
    let chain = triggers
        .chain_guid
        .and_then(|guid| guid.trim().parse::<u32>().ok())
        .map(Guid::new);
    // 53493, 54074, 56041, 56381, 59429: only objects of mods. The original
    // compares the numbers as texts there, so that "190667" counts as one too
    // and an item of the game gets a trigger that unlocks it from the start.
    let own = |guid: Option<&str>| {
        guid.is_some_and(|guid| modtool_core::autoit::autoit_int(guid) >= 1_400_000_000)
    };
    if !triggers.for_game_objects && !own(Some(triggers.guid)) && !own(triggers.chain_guid) {
        return Ok(unchanged());
    }
    let state = trigger_output_state_from_ui(triggers.state);
    let mut registry = used_guid_registry(loaded);
    registry.insert(asset, "exported asset");
    let extra = triggers
        .extra_guids
        .iter()
        .filter_map(|guid| guid.trim().parse::<u32>().ok());
    for guid in extra.filter(|&guid| guid > 0) {
        registry.insert(Guid::new(guid), "used");
    }
    let report = crate::editors::trigger_output::append_output_triggers(
        output,
        &mut registry,
        asset,
        &state,
        chain,
        texts,
    )?;
    remember_used_guids(&registry);
    let xml = if triggers.reset {
        append_reset_trigger(report.xml, loaded, resources)?
    } else {
        report.xml
    };
    Ok((xml, report.notes, report.collector))
}

/// `BEAUTIFYXML($FILE, 1)` (59583): the German names of the objects as
/// comments behind their numbers.
pub(crate) fn add_name_comments(resources: &Resources, xml: &mut String) {
    use modtool_core::asset_xml::Document;
    use modtool_tools::beautify::{comment_file, read_dictionary, read_properties};
    let folder = crate::program::paths::home(resources).join("source_xml");
    let names = read_dictionary(&folder.join("texts_german.xml"));
    let tags = read_properties(&folder.join("properties.xml"));
    if let (Ok(names), Ok(tags), Ok(mut document)) = (names, tags, Document::parse(xml)) {
        comment_file(&mut document, &tags, &names);
        *xml = document.to_string();
    }
}

// ---------------------------------------------------------------------------
// The <ModTool> block
// ---------------------------------------------------------------------------

/// `LOADMODTOOLDATA` (48852): what ModTool stored in a saved mod. `None` for
/// the game's own objects.
pub(crate) fn load_modtool_block(editor_files: Option<&Path>, guid: &str) -> Option<ModToolBlock> {
    let prefer_mods = crate::windows::quickload::memory().prefer_mods;
    let file = crate::data::load_helpers::object_file(editor_files?, guid, prefer_mods)?;
    if !file.to_string_lossy().contains("_MOD].xml") {
        return None;
    }
    crate::data::modtool_data::load(&file, guid)
        .map_err(|error| eprintln!("warning: {error}"))
        .ok()
}

/// `$_XMLWORKINGFILE` (50405): a copy of the loaded object for `$BTFINDER`,
/// which opens it in the user's text editor.
pub(crate) fn keep_working_copy(resources: &Resources, guid: &str) {
    if !crate::program::paths::uses_home() {
        return;
    }
    let prefer_mods = crate::windows::quickload::memory().prefer_mods;
    let Some(file) = resources
        .editor_files
        .as_deref()
        .and_then(|dir| crate::data::load_helpers::object_file(dir, guid.trim(), prefer_mods))
    else {
        return;
    };
    let folder = crate::program::paths::home(resources).join("Temp/export/current");
    let copied = std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::copy(&file, folder.join("assets.xml")));
    if let Err(error) = copied {
        eprintln!("warning: {}: {error}", folder.display());
    }
}

/// The author in the title bar (48865) and the hint about an old version
/// (48887).
pub(crate) fn show_modtool_block(form: &NativeForm, lang: Lang, block: &ModToolBlock) {
    if let Some(author) = &block.data.author {
        form.set_text(
            "$G_LBAUTHOR",
            &format!("{}{author}", translate(lang, "Author: ")),
        );
    }
    if block.old_version {
        let text = format!(
            "{}\r\n{}",
            translate(
                lang,
                "This mod has been created with an older version of ModTool."
            ),
            translate(lang, "Please check if everything is fine and re-export.")
        );
        crate::ui::native::message_box(form.hwnd, &text, &translate(lang, "Warning"), 0x40);
    }
}

// ---------------------------------------------------------------------------
// After saving
// ---------------------------------------------------------------------------

/// The object an editor has just saved.
pub(crate) struct SavedMod<'a> {
    pub kind: EditorKind,
    pub guid: &'a str,
    pub name: &'a str,
    pub description_guid: &'a str,
    pub description: &'a str,
}

/// Everything the original's `SAVE…` functions do once `CREATEMOD` is done
/// (56202-56216, 61060-61080): the texts, the entries in `EditorFiles`, the
/// used GUIDs, the last opened object and the construction menu. After this
/// the mod can be found and opened without a restart. The caller refreshes its
/// menu preview.
pub(crate) fn after_save(
    lang: Lang,
    resources: &Resources,
    app_root: &Path,
    mut loaded: Option<&mut LoadedCatalog>,
    texts: &GameTexts,
    result: &CreateModResult,
    saved: &SavedMod<'_>,
) {
    crate::program::session::remember_auto_install_models(result.auto_install_models);
    for guid in [saved.guid, saved.description_guid]
        .into_iter()
        .chain(result.allocated_guids.iter().map(String::as_str))
    {
        if let Ok(guid) = guid.trim().parse() {
            guids::add_used_guid(guid);
        }
    }
    // ADDTHISTEXT (53360)
    texts.insert(saved.guid, saved.name);
    if !saved.description_guid.trim().is_empty() {
        texts.insert(saved.description_guid, saved.description);
    }
    pick_up_mod(
        resources,
        app_root,
        loaded.as_deref_mut(),
        &result.folder_name,
        saved.guid,
        saved.name,
    );
    // SAVEMODTOOLDATA (48735)
    let objects = IconContext {
        loaded: loaded.as_deref(),
        resources,
        texts,
        lang,
    };
    crate::windows::history::add(saved.guid, &objects);
    remember_last_object(app_root, saved.kind, saved.guid);
    // ANNOUNCESUCCESS (53731)
    if matches!(
        saved.kind,
        EditorKind::Farm | EditorKind::Factory | EditorKind::Public
    ) {
        status(&translate(lang, "updating construction menu..."), 0);
        refresh_build_menus(resources, app_root);
    }
    status(&translate(lang, "Success."), 2000);
}

/// `PICKUPMODS` (47788) for one saved mod.
pub(crate) fn pick_up_mod(
    resources: &Resources,
    app_root: &Path,
    loaded: Option<&mut LoadedCatalog>,
    folder_name: &str,
    guid: &str,
    name: &str,
) {
    let mut names = GameTextDictionary::new();
    names.add_text(guid, name);
    pick_up(resources, app_root, folder_name, &names, loaded);
}

/// `PICKUPMODS` (47788) and `SCANOBJECTIO` for the folder `name` of `new_mods`:
/// its object appears in `EditorFiles`, the caches and the catalog.
fn pick_up(
    resources: &Resources,
    app_root: &Path,
    name: &str,
    names: &GameTextDictionary,
    loaded: Option<&mut LoadedCatalog>,
) {
    let layout = PickupLayout::new(app_root).with_modtool_first(settings(app_root).modtool_first);
    let report = match pickup_mods_internal(&layout, names, &layout.new_mods_dir, Some(name), false)
    {
        Ok(report) => report,
        Err(error) => {
            eprintln!("warning: PICKUPMODS: {error}");
            return;
        }
    };
    for warning in &report.warnings {
        eprintln!("warning: {warning}");
    }
    let temp = app_root.join("Temp");
    if let Err(error) = remember_production_chains(&temp, &report.production_chains) {
        eprintln!("warning: production chains of the mods: {error}");
    }
    let compatibility = resources.compatibility();
    let modgraphics = app_root.join("modgraphics");
    let changed = IconLibrary::change_modtool_caches(app_root, &compatibility, |library| {
        for file in report
            .picked
            .iter()
            .filter_map(|mod_| mod_.editor_files.first())
        {
            object_saved(library, &modgraphics, file, &compatibility);
        }
    });
    if let Err(error) = changed {
        eprintln!("warning: caches: {error}");
    }
    if let Some(loaded) = loaded {
        loaded.refresh_mods();
    }
}

/// Mods that a tool wrote to `new_mods`: their texts (`READMODLANGTEXT`
/// 44531), GUIDs and objects are known to the editor afterwards.
pub(crate) fn pick_up_mods(
    resources: &Resources,
    lang: Lang,
    mods: &[String],
    mut loaded: Option<&mut LoadedCatalog>,
    texts: &GameTexts,
) {
    let home = crate::program::paths::home(resources);
    for name in mods {
        let folder = crate::program::paths::new_mods_dir(resources).join(name);
        let file = folder.join("data/config/gui").join(lang.text_file_name());
        if file.is_file()
            && let Err(error) = texts.overlay(&file)
        {
            eprintln!("warning: {error}");
        }
        let mut names = GameTextDictionary::new();
        for guid in mod_get_guid(&folder).unwrap_or_default() {
            names.add_text(&guid, &texts.text_for_id(&guid));
            if let Ok(guid) = guid.parse() {
                guids::add_used_guid(guid);
            }
        }
        pick_up(resources, &home, name, &names, loaded.as_deref_mut());
    }
}

fn last_slot(settings: &mut Settings, kind: EditorKind) -> Option<&mut String> {
    Some(match kind {
        EditorKind::Product => &mut settings.last_product,
        EditorKind::Farm => &mut settings.last_farm,
        EditorKind::Factory => &mut settings.last_factory,
        EditorKind::Item => &mut settings.last_item,
        EditorKind::Vehicle => &mut settings.last_vehicle,
        EditorKind::Public => &mut settings.last_public,
        _ => return None,
    })
}

/// `$G_LF_…` (43025): the object each editor starts with.
pub(crate) fn remember_last_object(app_root: &Path, kind: EditorKind, guid: &str) {
    let Ok(load) = Settings::load(app_root) else {
        return;
    };
    if !load.report.existed {
        return;
    }
    let mut settings = load.settings;
    let changed = last_slot(&mut settings, kind).is_some_and(|slot| {
        let changed = slot != guid;
        guid.clone_into(slot);
        changed
    });
    if changed && let Err(error) = settings.save(app_root) {
        eprintln!("warning: {error}");
    }
}

/// The object to open at start, if one was remembered.
pub(crate) fn last_object(resources: &Resources, kind: EditorKind) -> Option<String> {
    if !crate::program::paths::uses_home() {
        return None;
    }
    let mut settings = settings(&crate::program::paths::home(resources));
    last_slot(&mut settings, kind)
        .map(|slot| slot.trim().to_owned())
        .filter(|guid| !guid.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn shared_mods_come_from_the_game() {
        let dir = tempfile::tempdir().unwrap();
        let (game, new_mods) = (dir.path().join("mods"), dir.path().join("new_mods"));
        for (folder, text) in [
            (game.join("_0Menus"), "game"),
            (game.join("_other"), "game"),
            (new_mods.join("_0Menus"), "old"),
            (new_mods.join("_0Chains"), "own"),
        ] {
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("modtool.tag"), text).unwrap();
        }
        take_over_shared_mods(&game, &new_mods, true);
        let read = |folder: &str| fs::read_to_string(new_mods.join(folder).join("modtool.tag"));
        assert_eq!(read("_0Menus").unwrap(), "game");
        assert_eq!(read("_0Chains").unwrap(), "own");
        assert!(read("_other").is_err());
        assert!(!new_mods.join("_0Global").exists());
    }
}
