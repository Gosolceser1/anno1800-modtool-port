//! The history window shared by the main editors (`CHECKHISTORY` 58472–58609,
//! `SHOWHISTORY`/`HIDEHISTORY` 58628–58640, `HISTADDTHIS` 52068–52074).
//!
//! In the original, `$G_HISTORY` and `$HISTORYGUI` are globals: the window
//! floats beside the editor, stays open while objects are loaded and survives
//! switching to another editor. Both therefore live here once, not in each
//! editor. World Map, Docklands and Research do not react to it (58473).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use modtool_features::history::{History, asset_origin};
use windows_sys::Win32::Foundation::HWND;

use crate::app::APP_TITLE;
use crate::choice::{QuickChoice, QuickChoiceParams};
use crate::form::{Lang, translate};
use crate::history_ui::{HistoryOptions, HistoryPanel, MemoryLookup};
use crate::loader::LoadedCatalog;
use crate::native::{UiEvent, message_box};
use crate::resources::Resources;
use crate::startup::{HISTORY_CACHE_FILE, write_temp_history_cache};
use crate::texts::GameTexts;

#[derive(Default)]
struct Side {
    /// `$G_HISTORY` until the window exists; afterwards the panel owns it.
    history: History,
    panel: Option<HistoryPanel>,
}

impl Side {
    fn history(&self) -> &History {
        self.panel
            .as_ref()
            .map_or(&self.history, HistoryPanel::history)
    }
}

thread_local! {
    static SIDE: RefCell<Side> = RefCell::new(Side::default());
}

/// What the history needs from the editor that is open.
pub struct HistoryContext<'a> {
    pub window: HWND,
    pub lang: Lang,
    pub resources: &'a Resources,
    pub loaded: Option<&'a LoadedCatalog>,
    pub texts: &'a GameTexts,
    /// `GUICtrlRead($IGUID)`.
    pub guid: String,
}

/// An editor whose buttons and menu drive the shared history window.
pub(crate) trait HistoryHost {
    fn history_context(&self) -> HistoryContext<'_>;
    /// `LOADOBJECT($GUID)` (72105).
    fn load_from_history(&mut self, guid: &str);

    /// `HISTADDTHIS` after an object was loaded or saved.
    fn add_to_history(&self, guid: &str) {
        let context = self.history_context();
        SIDE.with_borrow_mut(|side| match side.panel.as_mut() {
            Some(panel) => {
                panel.set_current_guid(guid);
                let mut wanted = panel.history().clone();
                wanted.add(guid);
                panel.set_lookup(Box::new(lookup(&context, &wanted)));
                panel.add_guid(guid);
            }
            None => {
                side.history.add(guid);
            }
        });
    }

    /// `$BTFINDERCUR`: show or hide the window (58590–58595).
    fn toggle_history(&self) {
        let context = self.history_context();
        let error = SIDE.with_borrow_mut(|side| {
            if let Some(panel) = side.panel.as_mut().filter(|panel| panel.form.is_alive()) {
                panel.toggle_visible();
                return None;
            }
            let history = side.history().clone();
            let options = HistoryOptions::new()
                .with_workspace_dir(crate::paths::home(context.resources).join("Workspace"))
                .with_current_guid(context.guid.clone())
                .with_lookup(Box::new(lookup(&context, &history)))
                .with_editor_window(context.window)
                .with_history(history);
            match HistoryPanel::open(
                std::ptr::null_mut(),
                context.lang,
                context.resources,
                options,
            ) {
                Ok(panel) => {
                    side.panel = Some(panel);
                    None
                }
                Err(error) => Some(error),
            }
        });
        if let Some(error) = error {
            message_box(context.window, &error, APP_TITLE, 0x30);
        }
    }

    /// `$M_HIST_DEL`: keep only the current object (58582–58589).
    fn clear_history(&self) {
        let guid = self.history_context().guid;
        SIDE.with_borrow_mut(|side| match side.panel.as_mut() {
            Some(panel) => {
                panel.set_current_guid(&guid);
                panel.clear_history();
            }
            None => side.history.clear_to(&guid),
        });
    }

    /// `$M_HIST_SHOW`: choose an entry from a list and load it (58599–58606).
    fn choose_from_history(&mut self) {
        let choices = entries();
        let context = self.history_context();
        let params = QuickChoiceParams {
            parent: context.window,
            lang: context.lang,
            title0: &translate(context.lang, "History"),
            title1: &translate(context.lang, "Load object"),
            choices: &choices,
            numsel: 1,
            checkboxes: 0,
            width: 300,
            height: 400,
            sort: false,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: context.texts,
        };
        let chosen = match QuickChoice::open(params, context.resources) {
            Ok(choice) => choice.run(context.window),
            Err(error) => {
                message_box(context.window, &error, APP_TITLE, 0x30);
                None
            }
        };
        if let Some(guid) = chosen.filter(|guid| !guid.is_empty()) {
            self.load_from_history(&guid);
        }
    }

    /// Handle an event of the history window; `false` when it is not for it.
    fn history_event(&mut self, event: &UiEvent) -> bool {
        // The panel leaves the cell while it runs: Save and Load open further
        // windows with their own message loop.
        let Some(mut panel) = SIDE.with_borrow_mut(|side| {
            side.panel
                .take_if(|panel| panel.is_panel_window(event.window()))
        }) else {
            return false;
        };
        let before = panel.history().entries().to_vec();
        panel.set_current_guid(&self.history_context().guid);
        panel.handle_event(*event);
        panel.acknowledge();
        if panel.history().entries() != before {
            let found = lookup(&self.history_context(), panel.history());
            panel.set_lookup(Box::new(found));
            panel.refresh();
        }
        let load = panel.take_load_request();
        SIDE.with_borrow_mut(|side| {
            if panel.form.is_alive() {
                side.panel = Some(panel);
            } else {
                side.history = panel.history().clone();
            }
        });
        if let Some(guid) = load {
            self.load_from_history(&guid);
        }
        true
    }
}

/// All stored GUIDs, oldest first.
pub fn entries() -> Vec<String> {
    SIDE.with_borrow(|side| side.history().entries().to_vec())
}

/// Listed objects while the window is shown.
#[cfg(test)]
pub(crate) fn visible_rows() -> Option<usize> {
    SIDE.with_borrow(|side| {
        side.panel
            .as_ref()
            .filter(|panel| panel.is_visible())
            .map(|panel| panel.rows().len())
    })
}

/// Closes the window when the program ends.
pub struct CloseOnExit;

impl Drop for CloseOnExit {
    fn drop(&mut self) {
        close();
    }
}

/// Close the window but keep the list (`EXITAPP` → `HIDEHISTORY` 61314).
pub fn close() {
    let panel = SIDE.with_borrow_mut(|side| {
        let panel = side.panel.take()?;
        side.history = panel.history().clone();
        Some(panel)
    });
    drop(panel);
}

/// Take over the list of the last session (`CREATEDICTIONARIES` 44441).
pub(crate) fn restore(home: &Path) {
    let file = home.join("Temp").join(HISTORY_CACHE_FILE);
    if let Ok(text) = fs::read_to_string(file) {
        let (history, _, _) = History::from_cache(&text);
        SIDE.with_borrow_mut(|side| side.history = history);
    }
}

/// Keep the list for the next session (`CACHEFILES` 61355).
pub(crate) fn store(home: &Path) {
    let history = SIDE.with_borrow(|side| side.history().clone());
    if let Err(error) = write_temp_history_cache(home, &history, 0) {
        eprintln!("warning: {error}");
    }
}

/// Name, template, region and origin of every entry (`REFRESHHISTORY`
/// 58610–58627).
fn lookup(context: &HistoryContext<'_>, history: &History) -> MemoryLookup {
    let mut lookup = MemoryLookup::new();
    let Some(loaded) = context.loaded else {
        return lookup;
    };
    let wanted: HashSet<&str> = history.entries().iter().map(String::as_str).collect();
    let edited = edited_originals(context.resources, &wanted);
    let mut found = HashMap::new();
    for (index, asset) in loaded.catalog.assets.iter().enumerate() {
        if wanted.contains(asset.guid.as_str()) {
            found.entry(asset.guid.as_str()).or_insert(index);
        }
    }
    for (guid, index) in found {
        let asset = &loaded.catalog.assets[index];
        let template = if asset.effective_template.is_empty() {
            &asset.template
        } else {
            &asset.effective_template
        };
        lookup.insert_with_mod_flag(
            guid,
            &context.texts.text_for_id(guid),
            template,
            &region(loaded, index),
            edited.contains(guid),
        );
    }
    lookup
}

/// `MODGETREGION` (43978–44009): the game's own region names.
fn region(loaded: &LoadedCatalog, index: usize) -> String {
    let asset = &loaded.catalog.assets[index];
    let Some(node) = loaded.index.node_for_record(index, asset) else {
        return String::new();
    };
    [
        ["Values", "Building", "AssociatedRegions"],
        ["Values", "Product", "AssociatedRegion"],
    ]
    .iter()
    .find_map(|path| {
        let node = loaded.document.find_path(node, path)?;
        loaded.document.text_content(node)
    })
    .map(|text| text.trim().trim_end_matches(';').to_owned())
    .unwrap_or_default()
}

/// Game objects that have a `<GUID> …_MOD].xml` file (`ASSETTYPE` 67514).
fn edited_originals(resources: &Resources, wanted: &HashSet<&str>) -> HashSet<String> {
    let is_original =
        |guid: &&str| asset_origin(guid, true) == modtool_features::history::AssetOrigin::Edited;
    if !wanted.iter().any(is_original) {
        return HashSet::new();
    }
    let Some(entries) = resources
        .editor_files
        .as_ref()
        .and_then(|dir| fs::read_dir(dir.join("_tAll")).ok())
    else {
        return HashSet::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.to_ascii_lowercase().ends_with("_mod].xml"))
        .filter_map(|name| name.split(' ').next().map(str::to_owned))
        .filter(|guid| wanted.contains(guid.as_str()))
        .collect()
}
