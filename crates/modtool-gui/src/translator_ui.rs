//! Native Win32 port of the `GUITRANSLATOR` GUI translation editor panel (F56).
//!
//! AutoIt: `GUITRANSLATOR` 74582, `REFRESHTRANSLIST` 74499,
//! `CREATELANGXML` 74515, `CREATEWINDOW` 67711

use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetAsyncKeyState, VK_LBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, SetForegroundWindow,
    SetWindowTextW,
};
use windows_sys::core::BOOL;

use modtool_features::translation::{
    ControlEditOutcome, GuiTranslations, Language, create_language_xml, local_translation_path,
    reset_language_file,
};

use crate::desaturate::ModalDesaturation;
use crate::form::{Lang, translate};
use crate::form_data_extra;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box};
use crate::resources::Resources;

/// `$GUIW` (74585).
pub const TRANSLATOR_WIDTH: i32 = 400;
/// `$GUIH = $G_GUI_H` (74586).
pub const TRANSLATOR_HEIGHT: i32 = 692;
/// `$G_GUI_W` of the main shell used for `$GX = $G_GUI_X + $G_GUI_W` (74597).
const MAIN_W: i32 = 1600;
const VK_ESCAPE: u32 = 0x1B;
const VK_RETURN: u32 = 0x0D;
/// `NM_DBLCLK` (`commctrl.h`: `NM_FIRST - 3`).
const NM_DBLCLK: i32 = -3;
/// `GETUSERVALUE` prompt title (74638, 74677, 74684, 74694).
const ENTER_TRANSLATION: &str = "Enter translation";

fn language_for(lang: Lang) -> Language {
    lang
}

fn live_parent(parent: HWND) -> Option<HWND> {
    if !parent.is_null() && unsafe { IsWindow(parent) != 0 } {
        Some(parent)
    } else {
        None
    }
}

/// Panel position: `$GX = $G_GUI_X + $G_GUI_W`, decremented while
/// `$GX + $GUIW > @DesktopWidth`; `y = $G_GUI_Y + ($G_GUI_H - $GUIH) / 2` =
/// `$G_GUI_Y` because `$GUIH = $G_GUI_H` (74597–74612).
fn panel_position(parent: Option<HWND>) -> (i32, i32) {
    let (base_x, base_y) = match parent {
        Some(parent) => {
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            unsafe { GetWindowRect(parent, &mut rect) };
            (rect.left, rect.top)
        }
        None => (0, 0),
    };
    let screen_w = unsafe { GetSystemMetrics(0) };
    let mut gx = base_x + MAIN_W;
    while gx + TRANSLATOR_WIDTH > screen_w {
        gx -= 1;
    }
    (gx, base_y)
}

/// `GETUSERVALUE("Enter translation", GETPARENTGUI(), $OLD, 0)` (74638,
/// 74677, 74684, 74694): the ported single-input prompt from `app.rs`, with
/// the translator window disabled while the prompt is open.
fn run_translation_prompt(
    resources: &Resources,
    lang: Lang,
    owner: HWND,
    old: &str,
) -> Option<String> {
    let message = translate(lang, ENTER_TRANSLATION);
    let mut prompt =
        crate::value_prompt::build_prompt(resources, lang, owner, &message, old).ok()?;
    let owner_alive = !owner.is_null() && unsafe { IsWindow(owner) != 0 };
    if owner_alive {
        unsafe {
            EnableWindow(owner, 0);
        }
    }
    let mut quit = false;
    while !prompt.done {
        let (q, events) = crate::native::pump_shortcuts(&[VK_RETURN, VK_ESCAPE], 10);
        if q {
            quit = true;
            break;
        }
        for event in events {
            prompt.handle_event(event);
            if prompt.done {
                break;
            }
        }
    }
    if quit && !prompt.done {
        prompt.done = true;
        prompt.accepted = false;
    }
    let accepted = prompt.accepted;
    let value = prompt.value.clone();
    drop(prompt);
    if owner_alive {
        unsafe {
            EnableWindow(owner, 1);
            SetForegroundWindow(owner);
        }
    }
    if accepted { Some(value) } else { None }
}

/// Test/embedding hook replacing `GETUSERVALUE("Enter translation", …)`:
/// receives the current text and returns the new text (`None` = cancel).
pub type EditPromptFn<'a> = &'a dyn Fn(&str) -> Option<String>;
/// `GETCURRENTCONTROL` (the control below the mouse) of the editor, which is
/// disabled while the panel is open: the smallest visible control at the
/// screen position, with its text.
fn control_at(editor: HWND, point: POINT) -> Option<(HWND, String)> {
    unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> BOOL {
        unsafe { (*(found as *mut Vec<HWND>)).push(window) };
        1
    }
    let mut windows: Vec<HWND> = Vec::new();
    unsafe { EnumChildWindows(editor, Some(collect), &raw mut windows as LPARAM) };
    windows
        .into_iter()
        .filter(|&window| unsafe { IsWindowVisible(window) != 0 })
        .filter_map(|window| {
            let mut area: RECT = unsafe { std::mem::zeroed() };
            unsafe { GetWindowRect(window, &mut area) };
            let inside = (area.left..area.right).contains(&point.x)
                && (area.top..area.bottom).contains(&point.y);
            let size = (area.right - area.left) * (area.bottom - area.top);
            inside.then_some((size, window))
        })
        .min_by_key(|(size, _)| *size)
        .map(|(_, window)| (window, window_text(window)))
}

fn window_text(window: HWND) -> String {
    let mut text = [0_u16; 512];
    let length = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

/// Where the left mouse button was pressed and let go, while this program is
/// in front.
fn mouse_click() -> Option<POINT> {
    let held = || unsafe { GetAsyncKeyState(VK_LBUTTON.into()) < 0 };
    if !held() {
        return None;
    }
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    let mut point = POINT { x: 0, y: 0 };
    if process != std::process::id() || unsafe { GetCursorPos(&mut point) } == 0 {
        return None;
    }
    while held() {
        crate::native::pump_messages(10);
    }
    Some(point)
}

/// `SETLANG($G_LANG)` hook (74642, 74650, 74682, 74688, 74701).
pub type SetLangFn<'a> = &'a dyn Fn();

/// Inputs of [`TranslatorUi::open`] / [`gui_translator`].
pub struct TranslatorOptions<'a> {
    /// Writable `@ScriptDir` equivalent: the panel reads/writes
    /// `app_dir/local/trans_<suffix>.xml` (74591, 74516).
    pub app_dir: &'a Path,
    /// `$APPRES` equivalent (directory containing the seed `trans_ger.xml`);
    /// defaults to `resources.res_dir`.
    pub res_dir: Option<&'a Path>,
    /// Prompt hook; see [`EditPromptFn`].
    pub edit_prompt: Option<EditPromptFn<'a>>,
    /// `SETLANG($G_LANG)` hook; see [`SetLangFn`].
    pub set_lang: Option<SetLangFn<'a>>,
}

impl<'a> TranslatorOptions<'a> {
    /// Options with defaults for `app_dir` and no hooks.
    pub fn new(app_dir: &'a Path) -> Self {
        Self {
            app_dir,
            res_dir: None,
            edit_prompt: None,
            set_lang: None,
        }
    }
}

/// Result of the blocking [`gui_translator`] helper / [`TranslatorUi::run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslatorOutcome {
    /// At least one translation edit or a reset was applied (the caller
    /// should reload its dictionary like `SETLANG($G_LANG)`).
    pub changed: bool,
    /// Number of successful `$RELOAD` resets.
    pub resets: usize,
    /// `local/trans_<suffix>.xml` path that was read/written.
    pub file: PathBuf,
}

/// Non-blocking `GUITRANSLATOR` panel core.
pub struct TranslatorUi<'a> {
    pub form: NativeForm,
    pub parent: HWND,
    pub lang: Lang,
    resources: &'a Resources,
    /// `@ScriptDir\local\trans_<suffix>.xml` (74591).
    pub local_file: PathBuf,
    /// `$APPRES` directory with the `trans_ger.xml` seed.
    pub res_dir: PathBuf,
    /// Loaded `local/trans_<suffix>.xml`.
    pub translations: GuiTranslations,
    /// Current `$LTRANS` rows (`<gui>`, `<trans>`) in file order.
    pub rows: Vec<(String, String)>,
    pub done: bool,
    /// A translation edit or reset was applied.
    pub changed: bool,
    /// Successful `$RELOAD` resets.
    pub resets: usize,
    notice: Option<String>,
    edit_prompt: Option<EditPromptFn<'a>>,
    set_lang: Option<SetLangFn<'a>>,
}

impl<'a> TranslatorUi<'a> {
    /// Create the panel: run `CREATELANGXML` (74515–74533), load the file,
    /// build the F56 window (74612–74624) and run `REFRESHTRANSLIST`
    /// (74499–74514).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &'a Resources,
        options: &TranslatorOptions<'a>,
    ) -> Result<Self, String> {
        let spec = form_data_extra::form("F56").ok_or("F56 GUITRANSLATOR spec missing")?;
        let language = language_for(lang);
        let res_dir = options
            .res_dir
            .map(Path::to_path_buf)
            .or_else(|| resources.res_dir.clone())
            .ok_or("resources res directory (trans_ger.xml seed) not found")?;
        let seed = res_dir.join("trans_ger.xml");
        if !seed.is_file() {
            return Err(format!(
                "translation seed {} not found (cannot run CREATELANGXML)",
                seed.display()
            ));
        }
        let local_file = local_translation_path(options.app_dir, language);
        create_language_xml(&local_file, &seed).map_err(|error| error.to_string())?;
        let translations = GuiTranslations::load(&local_file).map_err(|error| error.to_string())?;
        let rows = translations.translation_rows();

        let owner = live_parent(parent);
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            resources,
            lang,
            CreateOptions {
                position: Some(panel_position(owner)),
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        // `_GUICtrlListView_SetColumnWidth($LTRANS, 0/1, 192)` (74621–74622).
        form.listview_set_column_width("$LTRANS", 0, 192);
        form.listview_set_column_width("$LTRANS", 1, 192);
        let mut panel = Self {
            form,
            parent,
            lang,
            resources,
            local_file,
            res_dir,
            translations,
            rows,
            done: false,
            changed: false,
            resets: 0,
            notice: None,
            edit_prompt: options.edit_prompt,
            set_lang: options.set_lang,
        };
        panel.refresh_list();
        panel.form.show();
        panel.form.foreground();
        Ok(panel)
    }

    /// `REFRESHTRANSLIST` (74499–74514): reload rows from the loaded document
    /// and repopulate `$LTRANS`.
    pub fn refresh_list(&mut self) {
        self.rows = self.translations.translation_rows();
        self.form.listview_clear("$LTRANS");
        for (gui, trans) in &self.rows {
            self.form
                .listview_add_row("$LTRANS", &[gui.clone(), trans.clone()]);
        }
    }

    /// Pending user-facing notice (reset errors), shown by [`Self::run`] and
    /// inspectable by non-blocking callers/tests.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    fn notify_language_changed(&self) {
        if let Some(hook) = self.set_lang {
            hook();
        }
    }

    /// Prompt for a new translation of `old` (test hook or real
    /// `GETUSERVALUE` prompt).
    fn prompt_for(&self, old: &str) -> Option<String> {
        match self.edit_prompt {
            Some(prompt) => prompt(old),
            None => run_translation_prompt(self.resources, self.lang, self.form.hwnd, old),
        }
    }

    /// Double-click branch (74633–74647): edit the selected row's translation.
    /// Returns `true` when a non-empty translation was applied.
    pub fn edit_selected(&mut self) -> bool {
        let Some(row) = self.form.listview_selected("$LTRANS") else {
            return false; // fixed: no selection -> no prompt/edit
        };
        let Some((_, old)) = self.rows.get(row).cloned() else {
            return false;
        };
        let Some(new_text) = self.prompt_for(&old) else {
            return false;
        };
        if new_text.is_empty() {
            return false; // NOTEMPTY($NEW) (74639)
        }
        match self.edit_row(row, &new_text) {
            Ok(applied) => applied,
            Err(error) => {
                self.notice = Some(error);
                false
            }
        }
    }

    /// Apply `new_text` to row `row`: `_GUICtrlListView_SetItemText($LTRANS,
    /// $INDEX, $NEW, 1)`, `_XMLUPDATEFIELD("//Item[gui='$TGUI']/trans", $NEW)`
    /// and `SETLANG($G_LANG)` (74640–74642).
    pub fn edit_row(&mut self, row: usize, new_text: &str) -> Result<bool, String> {
        if new_text.is_empty() {
            return Ok(false);
        }
        let Some((gui, old)) = self.rows.get(row).cloned() else {
            return Err(format!("no translation row {row}"));
        };
        self.translations
            .update_translation_by_gui(&gui, new_text)
            .map_err(|error| error.to_string())?;
        self.form.listview_set_cell("$LTRANS", row, 1, new_text);
        if let Some(slot) = self.rows.get_mut(row) {
            slot.1 = new_text.to_owned();
        }
        let _ = old;
        if !self.changed {
            self.changed = true;
        }
        self.notify_language_changed();
        Ok(true)
    }

    /// Parent-control edit branch (74671–74708) with an already supplied new
    /// text: update by old translation value, else by GUI key, else append a
    /// new mapping (`GuiTranslations::apply_control_edit`), then
    /// `REFRESHTRANSLIST` + `SETLANG`.
    pub fn control_clicked(
        &mut self,
        old_text: &str,
        new_text: &str,
    ) -> Result<ControlEditOutcome, String> {
        let outcome = self
            .translations
            .apply_control_edit(old_text, new_text)
            .map_err(|error| error.to_string())?;
        if outcome != ControlEditOutcome::EmptyInput {
            self.refresh_list();
            self.changed = true;
            self.notify_language_changed();
        }
        Ok(outcome)
    }

    /// Parent-control edit branch with the `GETUSERVALUE` prompt.
    pub fn prompt_and_edit_control(
        &mut self,
        old_text: &str,
    ) -> Option<Result<ControlEditOutcome, String>> {
        let new_text = self.prompt_for(old_text)?;
        if new_text.is_empty() {
            return None;
        }
        Some(self.control_clicked(old_text, &new_text))
    }

    /// A click on the editor at the screen position `point` (74671): asks for
    /// another text for the control below it. Texts the program does not
    /// translate (names, numbers) are left alone.
    pub fn click_editor(&mut self, point: POINT) -> bool {
        let Some((control, old)) = control_at(self.parent, point) else {
            return false;
        };
        if old.is_empty() || !self.is_program_text(&old) {
            return false;
        }
        let Some(new) = self.prompt_for(&old).filter(|new| !new.is_empty()) else {
            return false;
        };
        if let Err(error) = self.control_clicked(&old, &new) {
            self.notice = Some(error);
            return false;
        }
        let text: Vec<u16> = new.encode_utf16().chain([0]).collect();
        unsafe { SetWindowTextW(control, text.as_ptr()) };
        true
    }

    /// In this language's list, or in the German one (74692).
    fn is_program_text(&self, text: &str) -> bool {
        let listed = |rows: &[(String, String)]| {
            rows.iter().any(|(gui, trans)| gui == text || trans == text)
        };
        listed(&self.rows)
            || GuiTranslations::load(&self.res_dir.join("trans_ger.xml"))
                .is_ok_and(|german| german.translation_rows().iter().any(|(gui, _)| gui == text))
    }

    /// `$RELOAD` ("Reset", 74660–74669): German copies the seed bytes over
    /// `local/trans_ger.xml`; other languages regenerate the skeleton.
    pub fn reset(&mut self) -> Result<(), String> {
        let language = language_for(self.lang);
        reset_language_file(&self.local_file, &self.res_dir, language)
            .map_err(|error| error.to_string())?;
        self.translations =
            GuiTranslations::load(&self.local_file).map_err(|error| error.to_string())?;
        self.refresh_list();
        self.resets += 1;
        self.changed = true;
        Ok(())
    }

    fn contains(&self, point: POINT) -> bool {
        let mut area: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetWindowRect(self.form.hwnd, &mut area) };
        (area.left..area.right).contains(&point.x) && (area.top..area.bottom).contains(&point.y)
    }

    fn finish(&mut self) {
        if !self.done {
            self.done = true;
            // `$CLOSESAVE`: `SETLANG($G_LANG)` before closing (74650).
            self.notify_language_changed();
        }
    }

    /// Process one UI event; returns `true` when the panel is finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.finish();
                true
            }
            UiEvent::Key { vk, .. } => {
                if vk == VK_ESCAPE {
                    self.finish();
                }
                self.done
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                let list_id = self.form.control_id_for_var("$LTRANS");
                if Some(id) == list_id && code as i32 == NM_DBLCLK {
                    self.edit_selected();
                }
                self.done
            }
            UiEvent::Command { window, id, code } if window == hwnd && code == 0 => {
                match self.form.var_by_control_id(id) {
                    Some("$CLOSESAVE") => {
                        self.finish();
                        true
                    }
                    Some("$RELOAD") => {
                        if let Err(error) = self.reset() {
                            self.notice = Some(format!("Reset failed: {error}"));
                        }
                        false
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Blocking modal loop; returns the same value as [`gui_translator`].
    pub fn run(mut self) -> TranslatorOutcome {
        let parent = self.parent;
        let _ = drain_events();
        // 74593-74611
        let desaturation = ModalDesaturation::unconditional(parent, -100, -5);
        self.form.show();
        self.form.foreground();
        let mut quit = false;
        while !self.done {
            let (q, events) = crate::native::pump_shortcuts(&[VK_ESCAPE], 10);
            if q {
                quit = true;
                break;
            }
            if let Some(point) = mouse_click()
                && !self.contains(point)
            {
                self.click_editor(point);
            }
            for event in events {
                self.handle_event(event);
                if let Some(notice) = self.take_notice() {
                    message_box(self.form.hwnd, &notice, crate::app::APP_TITLE, 0x30);
                }
                if self.done {
                    break;
                }
            }
        }
        if quit && !self.done {
            self.done = true;
        }
        let outcome = TranslatorOutcome {
            changed: self.changed,
            resets: self.resets,
            file: self.local_file.clone(),
        };
        drop(desaturation);
        drop(self);
        outcome
    }
}

/// Blocking `GUITRANSLATOR` (74582–74710): opens the translation panel,
/// disables the parent while it is open, pumps messages until Close/Esc/close
/// and returns the outcome (`SETLANG` equivalent: reload when `changed`).
pub fn gui_translator(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &TranslatorOptions<'_>,
) -> Result<TranslatorOutcome, String> {
    let panel = TranslatorUi::open(parent, lang, resources, options)?;
    Ok(panel.run())
}
