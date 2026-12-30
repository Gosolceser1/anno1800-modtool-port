//! The history (`$G_HISTORY`): every object that was opened or saved, and its
//! window beside the editor (`CHECKHISTORY` 58472, `CREATEHISTORYGUI` 58641).
//!
//! It is shared by the six main editors: the window stays open when another
//! object or editor is opened. World Map, Docklands and Research have none.

use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_features::history::{AssetOrigin, History, asset_origin, ensure_workspace_extension};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::HWND_DESKTOP;

use crate::editors::object_icon::IconContext;
use crate::program::app::APP_TITLE;
use crate::program::resources::Resources;
use crate::ui::form::{COL_BACKCOLOR, COL_MODCOLOR, COL_ORGCOLOR, translate};
use crate::ui::native::{CreateOptions, NativeForm, UiEvent, editor_origin, message_box, status};
use crate::ui::tool_dialog::NM_DBLCLK;
use crate::windows::popups::{Choice, YesNoOptions, YesNoResult, choose, choose_file, yes_no};

const LIST: &str = "$LHHISTORYLIST";
const CACHE_FILE: &str = "Temp/history.cache";
/// The editor's width; the window opens at its right edge.
const EDITOR_WIDTH: i32 = 1600;

/// `$HISTORYGUI`
struct Window {
    form: NativeForm,
    /// `$H_LEGEND`: the list is long and hides the meaning of the colours.
    long_list: bool,
    on_top: bool,
}

#[derive(Default)]
struct State {
    history: History,
    window: Option<Window>,
}

/// The program closes the window itself ([`CloseOnExit`]). When the thread ends
/// first, Windows does it: `NativeForm` needs thread data that is gone by then.
impl Drop for State {
    fn drop(&mut self) {
        std::mem::forget(self.window.take());
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// What the history needs from the editor that is open.
pub(crate) struct HistoryContext<'a> {
    pub window: HWND,
    pub objects: IconContext<'a>,
    /// `GUICtrlRead($IGUID)`
    pub guid: String,
}

/// `HISTADDTHIS` (52068)
pub(crate) fn add(guid: &str, objects: &IconContext) {
    STATE.with_borrow_mut(|state| {
        state.history.add(guid);
        state.refresh(objects);
    });
}

/// An editor whose buttons and menu control the history.
pub(crate) trait HistoryHost {
    fn history_context(&self) -> HistoryContext<'_>;
    /// `LOADOBJECT($GUID)` (72105)
    fn load_from_history(&mut self, guid: &str);

    /// After an object was loaded.
    fn add_to_history(&self, guid: &str) {
        add(guid, &self.history_context().objects);
    }

    /// `$BTFINDERCUR` (58590): show or hide the window.
    fn toggle_history(&self) {
        let context = self.history_context();
        let shown = STATE.with_borrow_mut(|state| state.toggle(&context.objects));
        if let Err(error) = shown {
            message_box(context.window, &error, APP_TITLE, 0x30);
        }
    }

    /// `$M_HIST_DEL` (58582): keep only the current object.
    fn clear_history(&self) {
        let context = self.history_context();
        STATE.with_borrow_mut(|state| {
            state.history.clear_to(&context.guid);
            state.refresh(&context.objects);
        });
    }

    /// `$M_HIST_SHOW` (58599): choose an object from a list.
    fn choose_from_history(&mut self) {
        let guids = entries();
        let context = self.history_context();
        let lang = context.objects.lang;
        let choice = Choice {
            title: &translate(lang, "History"),
            subtitle: &translate(lang, "Load object"),
            size: (300, 400),
            sort: false,
            ..Choice::new(&guids)
        };
        let chosen = choose(context.window, &context.objects, &choice);
        if let Some(guid) = chosen.and_then(|mut chosen| chosen.pop()) {
            self.load_from_history(&guid);
        }
    }

    /// Handle an event of the history window; `false` when it is not for it.
    fn history_event(&mut self, event: &UiEvent) -> bool {
        // The state is free again before a question opens: that runs a message
        // loop of its own.
        let resources = self.history_context().objects.resources;
        let clicked = STATE.with_borrow_mut(|state| {
            let window = state.window.as_mut()?;
            if window.form.hwnd as isize != event.window() {
                return None;
            }
            Some(window.clicked(event, resources))
        });
        let Some(clicked) = clicked else {
            return false;
        };
        match clicked {
            Some(LIST) => {
                let guid = STATE.with_borrow(|state| {
                    let form = &state.window.as_ref()?.form;
                    let row = form.listview_selected(LIST)?;
                    Some(form.listview_cell(LIST, row, 1))
                });
                if let Some(guid) = guid {
                    crate::windows::quickload::prefer_mods();
                    self.load_from_history(&guid);
                }
            }
            Some("$BTHDELETE") => {
                STATE.with_borrow_mut(State::delete_selected);
            }
            Some("$BTHCLEAR") => self.clear_history(),
            Some("$BTHSAVE") => save_workspace(&self.history_context().objects),
            Some("$BTHLOAD") => load_workspace(&self.history_context().objects),
            _ => {}
        }
        true
    }
}

impl Window {
    fn open(objects: &IconContext<'_>) -> Result<Self, String> {
        let spec = crate::tables::form("F28").ok_or("form F28 is not defined")?;
        let (x, y) = editor_origin();
        let options = CreateOptions {
            position: Some((x + EDITOR_WIDTH, y)),
            hidden: true,
            ..CreateOptions::default()
        };
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            objects.resources,
            objects.lang,
            options,
        )?;
        for (column, width) in [126, 42, 42, 42].into_iter().enumerate() {
            form.listview_set_column_width(LIST, column, width);
        }
        Ok(Self {
            form,
            long_list: true,
            on_top: false,
        })
    }

    /// Do what concerns only the window; returns the control that was clicked,
    /// or the list for a double click. Esc does not close it: `CHECKHISTORY`
    /// (58455) has no case for `$GUI_EVENT_CLOSE`.
    fn clicked(&mut self, event: &UiEvent, resources: &Resources) -> Option<&'static str> {
        let var = match *event {
            UiEvent::Command { id, code: 0, .. } => self.form.var_by_control_id(id),
            UiEvent::Notify { id, code, .. } if code == NM_DBLCLK => {
                self.form.var_by_control_id(id).filter(|&var| var == LIST)
            }
            _ => None,
        }?;
        match var {
            "$BTHCLOSE" => self.form.hide(),
            // The original also changes "Always on top" here.
            "$BTHLEGEND" => {
                self.long_list = !self.long_list;
                let (height, image) = if self.long_list {
                    (592, "bt_help_24.bmp")
                } else {
                    (500, "bt_onlinehelp_24.bmp")
                };
                if let Some(list) = self.form.hwnd_by_var(LIST) {
                    self.form.set_rect(list, 8, 48, 252, height);
                }
                self.form.set_image(var, resources, image);
            }
            "$BTHONTOP" => {
                self.on_top = !self.on_top;
                self.form.set_topmost(self.on_top);
                let image = if self.on_top {
                    "bt_pin.bmp"
                } else {
                    "bt_pin_d.bmp"
                };
                self.form.set_image(var, resources, image);
            }
            _ => {}
        }
        Some(var)
    }
}

impl State {
    fn toggle(&mut self, objects: &IconContext<'_>) -> Result<(), String> {
        if let Some(window) = self.window.as_ref().filter(|window| window.form.is_alive()) {
            if window.form.is_visible() {
                window.form.hide();
            } else {
                window.form.show();
            }
            return Ok(());
        }
        self.window = Some(Window::open(objects)?);
        self.refresh(objects);
        if let Some(window) = &self.window {
            window.form.show();
        }
        Ok(())
    }

    /// `REFRESHHISTORY` (58610)
    fn refresh(&self, objects: &IconContext<'_>) {
        let Some(form) = self.window.as_ref().map(|window| &window.form) else {
            return;
        };
        let changed = mod_files(objects.resources);
        let selected = form.listview_selected(LIST);
        form.listview_clear(LIST);
        for guid in self.history.entries() {
            let template = objects.template_of(guid);
            if template.is_empty() {
                continue;
            }
            let name = objects.texts.text_for_id(guid);
            let cells = [name, guid.clone(), template, objects.region_names_of(guid)];
            form.listview_add_row(LIST, &cells);
            let row = form.listview_count(LIST) - 1;
            // COLORCTRL (67504)
            let color = match asset_origin(guid, changed.contains(guid)) {
                AssetOrigin::Original => COL_BACKCOLOR,
                AssetOrigin::Edited => COL_ORGCOLOR,
                AssetOrigin::Created => COL_MODCOLOR,
            };
            form.listview_set_row_color(LIST, row, color);
        }
        // 58626: the first row when none was selected
        let row = selected.unwrap_or(0);
        if form.is_visible() && row < form.listview_count(LIST) {
            form.listview_select(LIST, row);
        }
    }

    fn delete_selected(&mut self) {
        let Some(form) = self.window.as_ref().map(|window| &window.form) else {
            return;
        };
        for row in form.listview_selected_rows(LIST) {
            self.history.remove(&form.listview_cell(LIST, row, 1));
        }
        form.listview_delete_selected(LIST);
    }
}

/// The GUIDs with a file `<GUID> [<name>_MOD].xml`.
fn mod_files(resources: &Resources) -> HashSet<String> {
    let folder = resources.editor_files.as_ref();
    let files = folder.and_then(|folder| fs::read_dir(folder.join("_tAll")).ok());
    files
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.to_lowercase().ends_with("_mod].xml"))
        .filter_map(|name| Some(name.split_once(' ')?.0.to_owned()))
        .collect()
}

fn window_handle() -> HWND {
    STATE.with_borrow(|state| {
        let window = state.window.as_ref();
        window.map_or(HWND_DESKTOP, |window| window.form.hwnd)
    })
}

/// `FILEDLG(…, $APPWSP, "*.wsp")`
fn workspace_file(objects: &IconContext<'_>, title: &str) -> Option<PathBuf> {
    let folder = crate::program::paths::home(objects.resources).join("Workspace");
    let (lang, resources) = (objects.lang, objects.resources);
    choose_file(window_handle(), lang, resources, title, &folder, "wsp")
}

/// `$BTHSAVE` (58505)
fn save_workspace(objects: &IconContext<'_>) {
    let Some(file) = workspace_file(objects, "Save workspace") else {
        return;
    };
    let file = ensure_workspace_extension(&file);
    if file.exists() {
        let question = YesNoOptions {
            text: &translate(objects.lang, "Overwrite"),
            cancel: true,
            ..YesNoOptions::default()
        };
        let window = window_handle();
        if yes_no(window, objects.lang, objects.resources, &question) != YesNoResult::Yes {
            return;
        }
    }
    let written = STATE.with_borrow(|state| state.history.write_workspace(&file));
    report(objects, "ERROR writing to ", &file, written.is_ok());
}

/// `$BTHLOAD` (58530)
fn load_workspace(objects: &IconContext<'_>) {
    let Some(file) = workspace_file(objects, "Load workspace") else {
        return;
    };
    let history = History::read_workspace(&file);
    report(objects, "ERROR reading from ", &file, history.is_ok());
    if let Ok(history) = history {
        STATE.with_borrow_mut(|state| {
            state.history = history;
            state.refresh(objects);
        });
    }
}

fn report(objects: &IconContext<'_>, error: &str, file: &Path, done: bool) {
    if done {
        status(&translate(objects.lang, "Success."), 1000);
    } else {
        status(&format!("{error}{}", file.display()), 3000);
    }
}

/// All GUIDs, oldest first.
pub(crate) fn entries() -> Vec<String> {
    STATE.with_borrow(|state| state.history.entries().to_vec())
}

/// Closes the window when the program ends.
pub(crate) struct CloseOnExit;

impl Drop for CloseOnExit {
    fn drop(&mut self) {
        close();
    }
}

/// Close the window but keep the list.
pub(crate) fn close() {
    drop(STATE.with_borrow_mut(|state| state.window.take()));
}

/// Take over the list of the last session (`CREATEDICTIONARIES` 44441).
pub(crate) fn restore(home: &Path) {
    if let Ok(text) = modtool_core::autoit::read_text(home.join(CACHE_FILE)) {
        STATE.with_borrow_mut(|state| state.history = History::from_cache(&text));
    }
}

/// Keep the list for the next session (`CACHEFILES` 61355).
pub(crate) fn store(home: &Path) {
    let history = STATE.with_borrow(|state| state.history.to_cache());
    if let Err(error) = fs::write(home.join(CACHE_FILE), history) {
        eprintln!("warning: history: {error}");
    }
}

/// Listed objects while the window is shown.
#[cfg(test)]
pub(crate) fn visible_rows() -> Option<usize> {
    STATE.with_borrow(|state| {
        let form = &state.window.as_ref()?.form;
        form.is_visible().then(|| form.listview_count(LIST))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::texts::GameTexts;
    use crate::test_drive::{ESCAPE, then, then_choose, then_click};
    use crate::ui::form::Lang;

    struct Host {
        resources: Resources,
        texts: GameTexts,
        loaded: Vec<String>,
    }

    impl HistoryHost for Host {
        fn history_context(&self) -> HistoryContext<'_> {
            HistoryContext {
                window: HWND_DESKTOP,
                objects: IconContext {
                    loaded: None,
                    resources: &self.resources,
                    texts: &self.texts,
                    lang: Lang::English,
                },
                guid: "101".to_owned(),
            }
        }

        fn load_from_history(&mut self, guid: &str) {
            self.loaded.push(guid.to_owned());
        }
    }

    impl Host {
        fn send(&mut self, var: &str, double_click: bool) {
            let (window, id) = STATE.with_borrow(|state| {
                let form = &state.window.as_ref().expect("window").form;
                let id = form.control_id_for_var(var).expect("control");
                (form.hwnd as isize, id)
            });
            let event = if double_click {
                UiEvent::Notify {
                    window,
                    id,
                    code: NM_DBLCLK,
                }
            } else {
                UiEvent::Command {
                    window,
                    id,
                    code: 0,
                }
            };
            assert!(self.history_event(&event));
        }
    }

    fn with_list<T>(read: impl FnOnce(&NativeForm) -> T) -> T {
        STATE.with_borrow(|state| read(&state.window.as_ref().expect("window").form))
    }

    #[test]
    fn the_window_lists_colours_deletes_and_loads() {
        let dir = tempfile::tempdir().expect("tempdir");
        let all = dir.path().join("_tAll");
        fs::create_dir_all(&all).expect("folder");
        let xml = "<ModOps><ModOp><Asset><Template>Product</Template><Values><Building>\
                   <AssociatedRegions>Moderate;Colony01</AssociatedRegions>\
                   </Building></Values></Asset></ModOp></ModOps>";
        for file in [
            "101 [A].xml",
            "102 [B].xml",
            "102 [B_MOD].xml",
            "1500000001 [C_MOD].xml",
        ] {
            fs::write(all.join(file), xml).expect("object");
        }
        let mut resources = Resources::discover(None, None, None, None, None);
        resources.editor_files = Some(dir.path().to_owned());
        let mut host = Host {
            resources,
            texts: GameTexts::default(),
            loaded: Vec::new(),
        };
        host.resources.workspace_root = Some(dir.path().to_owned());
        host.add_to_history("101");
        host.toggle_history();
        let label_visible = || {
            with_list(|form| {
                let label = form.hwnd_by_instance("F28-I0020").expect("label");
                unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(label) != 0 }
            })
        };
        assert!(label_visible(), "it is below the list");
        // Without a file there is no template, so 999 is not listed.
        for guid in ["102", "999", "1500000001", "102"] {
            host.add_to_history(guid);
        }
        assert_eq!(entries(), ["101", "102", "999", "1500000001"]);
        with_list(|form| {
            assert_eq!(form.listview_count(LIST), 3);
            let cells = form.listview_cells(LIST, 1, 4);
            assert_eq!(cells, ["102", "102", "Product", "Moderate;Colony01"]);
            let colors = [COL_BACKCOLOR, COL_ORGCOLOR, COL_MODCOLOR];
            for (row, color) in colors.into_iter().enumerate() {
                assert_eq!(form.listview_row_color(LIST, row), Some(color));
            }
            form.listview_select(LIST, 1);
        });
        host.send(LIST, true);
        assert_eq!(host.loaded, ["102"]);
        then_choose("$QPICKLIST2", 0);
        host.choose_from_history();
        assert_eq!(host.loaded, ["102", "101"]);

        // A workspace keeps the list.
        let type_name = || {
            then(|form| {
                form.set_text("$INPUT", "mine");
                None
            });
        };
        type_name();
        then_click("$BT_OK");
        host.send("$BTHSAVE", false);
        type_name();
        then_click("$BT_OK");
        then_click("$_NO");
        host.send("$BTHSAVE", false);
        host.send("$BTHDELETE", false);
        assert_eq!(entries(), ["101", "999", "1500000001"]);
        assert_eq!(with_list(|form| form.listview_selected(LIST)), None);
        then(|form| {
            form.set_text("$INPUT", "mine.wsp");
            None
        });
        then_click("$BT_OK");
        host.send("$BTHLOAD", false);
        assert_eq!(entries(), ["101", "102", "999", "1500000001"]);
        host.send("$BTHLEGEND", false);
        host.send("$BTHONTOP", false);
        host.send("$BTHCLEAR", false);
        assert_eq!(entries(), ["101"]);
        assert_eq!(visible_rows(), Some(1));
        assert_eq!(with_list(|form| form.listview_selected(LIST)), Some(0));
        host.send("$BTHCLOSE", false);
        assert_eq!(visible_rows(), None);
        host.toggle_history();
        assert_eq!(visible_rows(), Some(1));
        let window = with_list(|form| form.hwnd as isize);
        let escape = UiEvent::Key {
            vk: ESCAPE,
            ctrl: false,
            window,
        };
        for event in [UiEvent::Close { window }, escape] {
            assert!(host.history_event(&event));
            assert_eq!(visible_rows(), Some(1), "only its button closes it");
        }
        host.toggle_history();
        assert_eq!(visible_rows(), None);
        assert!(!host.history_event(&UiEvent::Close { window: 1 }));
        close();
    }
}
