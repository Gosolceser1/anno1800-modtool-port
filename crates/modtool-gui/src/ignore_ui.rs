//! Native port of the "Ignore mods" dialog (`CREATEIGNOREGUI`, form **F27**).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! SHA-256 `0D2723C6…EF22F716`). Every line reference below is to that file.
//!
//! | AutoIt function | Lines | Rust entry point |
//! |---|---|---|
//! | `CREATEIGNOREGUI` | 58370–58471 | [`IgnoreModsDialog`], [`create_ignore_gui`] |
//! | `REREADIGNOREGUI` | 58204–58233 | [`IgnoreModsDialog::reread_ignore_ui`] |
//! | `CREATEWINDOW` | 67711–67732 | generated F27 controls `F27-I0001..I0008` |
//! | `ignore.cache` load/save | 44432–44439 / 61361–61365 | [`load_ignore_cache`] / [`save_ignore_cache`] |
//! | `UPDATEBUILDMENUS` ignore list | 74426–74431 | [`update_build_menus`] (`ignore_mods`) |
//! | `INFOBOX("#ignorelist")` | 58418–58419 | native F49 `HtmlPanel` (`html_ui::show_info_box`) |
//!
//! # Behaviour
//!
//! * Native 500×600 layered popup (owned by the parent at the source offset
//!   `((1600-500)/2, (692-600)/2) = (550, 46)`), `CREATEWINDOW` border
//!   pictures, yellow "Ignore mods" title (20 pt bold Bookman), `$BTOK` /
//!   `$BTCANCEL` and the `$LIGNORELIST` ListView
//!   (`Anno 1800\mods|Origin`, `LVS_EX_FULLROWSELECT | LVS_EX_CHECKBOXES`,
//!   column widths `500-128 = 372` and `500-64 = 436`), plus the five 24×24
//!   bitmap buttons with source tooltips (Help, Disable mod, Enable mod,
//!   Ignore mod, Un-ignore mod).
//! * `REREADIGNOREGUI` lists the folders in `<game>\mods`: folders starting
//!   with `.` are skipped; a folder containing `modtool.tag` has origin
//!   `ModTool`, every other folder `Alien`; folders starting with `-` are
//!   shown red (`$COL_RED` 15 769 760) and are the disabled mods. Rows listed
//!   in `$G_IGNORE_ARR` (loaded from `Temp\ignore.cache`) are checked.
//! * `$BTIGNOREDISABLE` renames every selected folder `X` to `-X`;
//!   `$BTIGNOREENABLE` renames `-X` back to `X`; `$BTIGNORESELALL` /
//!   `$BTIGNORESELNONE` check / uncheck all rows (`_GUICtrlListView_SetItemChecked`).
//! * `$BTOK` rebuilds `$G_IGNORE_ARR` from the checked rows' folder column,
//!   writes `Temp\ignore.cache`, then calls `UPDATEBUILDMENUS()` with the
//!   ignore list wired into the real build-menu backend
//!   (`modtool_features::buildmenu::update_build_menus`); returns 1.
//! * `$BTCANCEL` returns 0. `$BTIGNOREHELP` opens `INFOBOX("#ignorelist")`
//!   (58418–58419) in the in-process native F49 `HtmlPanel`.
//!
//! # Authority of the backend
//!
//! The ignore list is consumed by the build-menu scanner exactly where the
//! original uses it: `UPDATEBUILDMENUS` skips every mod whose folder name
//! matches an entry of `$G_IGNORE_ARR` (case-insensitive,
//! `UpdateBuildMenusOptions::ignore_mods`, 74426–74431). The dialog therefore
//! persists the list and refreshes the build-menu database through that
//! backend; no second ignore-list implementation exists. `IgnoreModsOptions`
//! carries an optional [`BuildMenuLayout`] because the shipped
//! `ModTool_5.5/ModTool` tree is read-only in the Rust workspace: the sandbox
//! constructor copies the two pristine inputs (`_lGlobalBuildMenu\org\…` and
//! `Population\…`) into a writable layout under `target/modtool-work`.
//!
//! # Deliberate deviations / fixed defects
//!
//! 1. **Help (`INFOBOX("#ignorelist")`, 58418–58419)** opens the in-process
//!    native F49 `HtmlPanel` (`html_ui::show_info_box`) at `#ignorelist`,
//!    owned by the dialog and routed through `handle_event` (Close button /
//!    `Esc`). A missing help HTML file records and shows an honest
//!    `message_box` notice naming `settings::HelpAnchor::IgnoreList` (no
//!    browser fallback).
//! 2. **Window close** — the original loop has no `$GUI_EVENT_CLOSE` case
//!    (closing the popup with X left the AutoIt loop spinning). The port
//!    treats `WM_CLOSE` as Cancel (returns 0), like `$BTCANCEL`.
//! 3. **Keyboard** — the original has no key handling; the port maps Esc to
//!    Cancel and Enter to OK so the dialog is operable from the keyboard.
//! 4. **`GUICtrlSetBkColor($NEWITEM, $COL_RED)` (58221)** — disabled rows are
//!    painted red on `$LIGNORELIST` through the native ListView row-colour
//!    custom draw (`listview_set_row_color`, RGB `$COL_RED` 15 769 760); the
//!    row metadata (disabled/colour) stays available in [`IgnoreRow`] /
//!    [`IgnoreModsDialog::row_background`].
//! 5. **`_FILELISTTOARRAY` ordering** — folders are listed alphabetically
//!    (case-insensitive), matching `_FileListToArray` on Windows.
//! 6. **Case-insensitive ignore match** — `_ARRAYSEARCH` defaults to
//!    case-insensitive, and the build-menu backend also compares ignored
//!    names case-insensitively; the cache round-trip keeps the exact folder
//!    spelling and matches case-insensitively.
//! 7. **`UPDATEMENUPREVIEW()`** (58463) belongs to the caller's Farm/Factory/
//!    Public editor: after [`IgnoreModsDialog::run`] returns `true`, the
//!    caller refreshes its preview. The dialog cannot reach another window's
//!    controls.
//! 8. **`$MODE = 1` (`WinSetOnTop`)** — the shared runtime creates owned
//!    popups; topmost z-order is approximated by the owner relationship (the
//!    same convention as the other ported dialogs).
//! 9. **Language switch** — F7 rebuilds the form in the other language while
//!    preserving the checked rows and the in-memory ignore list (the source
//!    rebuilds the main shell on F7; dialogs are recreated).
//! 10. **`DESATURATEGUI_ON/OFF`** (58371 / 58460 / 58466) — adopted in the
//!     blocking [`IgnoreModsDialog::run`] loop through
//!     `dialogs::ModalDesaturation::on(parent, resources)`:
//!     `DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE)` (default step `-20`),
//!     gated by the INI `desaturate_value` setting (0 = no-op like 74560).
//!     The guard covers the modal loop and is released on every exit (OK,
//!     Cancel, the added Close/Esc handling, parent close, `WM_QUIT`, drop)
//!     before the parent is explicitly re-enabled; guard-only fallback when
//!     capture fails/blank (`painted() == false`, parent still
//!     disabled/restored). Non-blocking [`IgnoreModsDialog::open`] creates no
//!     guard.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsWindow, PostMessageW, SetForegroundWindow, WM_CLOSE,
};

use modtool_features::buildmenu::{
    BuildMenuLayout, UpdateBuildMenusOptions, UpdateBuildMenusReport, update_build_menus,
};
use modtool_features::settings::HelpAnchor;

use crate::APP_TITLE;
use crate::dialogs::ModalDesaturation;
use crate::form::Lang;
use crate::form_data_extra;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::resources::Resources;

/// Inventory form id of `CREATEIGNOREGUI`.
pub const FORM_ID: &str = "F27";
/// `$COL_RED` (38603) — background of disabled (`-name`) rows.
pub const COL_RED: u32 = 15_769_760;
/// `$COL_BACKCOLOR` (38611).
pub const BACKCOLOR: u32 = 14_340_007;
/// Source window geometry (58372–58373).
pub const WINDOW_W: i32 = 500;
pub const WINDOW_H: i32 = 600;
/// Owner offset (`$G_GUI_X + (1600 - 500) / 2`, `$G_GUI_Y + (692 - 600) / 2`, 58374–58375).
pub const OWNER_OFFSET: (i32, i32) = ((1600 - WINDOW_W) / 2, (692 - WINDOW_H) / 2);
/// Column widths set by `_GUICtrlListView_SetColumnWidth` (58392–58393).
pub const COL_FOLDER_W: i32 = WINDOW_W - 128;
pub const COL_ORIGIN_W: i32 = WINDOW_W - 64;
/// Literal `modtool.tag` origin / `$IGNORIGIN` strings (58213–58217).
pub const ORIGIN_MODTOOL: &str = "ModTool";
pub const ORIGIN_ALIEN: &str = "Alien";

/// One folder found by [`scan_mods_dir`] (`REREADIGNOREGUI`, 58205–58231).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedMod {
    /// Folder name (`Anno 1800\mods` column; disabled folders keep the `-`).
    pub folder: String,
    /// `ModTool` when `<folder>\modtool.tag` exists, otherwise `Alien`.
    pub origin: &'static str,
    /// Folder name starts with `-`.
    pub disabled: bool,
    /// `$COL_RED` for disabled rows.
    pub colour: Option<u32>,
}

/// One listed row of `$LIGNORELIST` (`REREADIGNOREGUI`, 58219–58229).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoreRow {
    /// Folder name (`Anno 1800\mods` column; disabled folders keep the `-`).
    pub folder: String,
    /// `ModTool` when `<folder>\modtool.tag` exists, otherwise `Alien`.
    pub origin: &'static str,
    /// Folder name starts with `-` (disabled mod, red row).
    pub disabled: bool,
    /// `$COL_RED` for disabled rows, `None` for normal rows.
    pub colour: Option<u32>,
    /// Checkbox state applied at population time.
    pub checked: bool,
}

/// Inputs of [`IgnoreModsDialog::open`] / [`create_ignore_gui`].
#[derive(Debug, Clone)]
pub struct IgnoreModsOptions {
    /// Parent window (`$PARENT` in `CREATEIGNOREGUI`).
    pub parent: HWND,
    pub lang: Lang,
    /// `<game>\mods` — the folder listed and renamed by disable/enable
    /// (`$GGANNOPATH & "\mods"`, 58205 / 58426 / 58436).
    pub mods_dir: PathBuf,
    /// `$APPTEMP & "ignore.cache"` (44432 / 61361).
    pub cache_path: PathBuf,
    /// Optional writable build-menu layout; when set, `$BTOK` refreshes the
    /// working build-menu database with the ignore list (`UPDATEBUILDMENUS`,
    /// 58462 / 74426–74431).
    pub build_menu: Option<BuildMenuLayout>,
    /// `$MODE = 1` → `WinSetOnTop` (58412).
    pub on_top: bool,
    /// Test/automation option: suppress blocking message boxes and record
    /// notices in [`IgnoreModsDialog::last_notice`] instead.
    pub suppress_dialogs: bool,
}

impl IgnoreModsOptions {
    /// Sandbox options used by the Rust GUI: `<workspace>/target/modtool-work`
    /// is a writable stand-in for the read-only `ModTool_5.5/ModTool` tree
    /// and `MODTOOL_GAME_DIR` (or `<workspace>/target/worldmap-game`) stands
    /// in for `$GGANNOPATH`.
    pub fn sandbox(parent: HWND, lang: Lang, resources: &Resources) -> Self {
        let workspace = resources
            .workspace_root
            .clone()
            .unwrap_or_else(|| PathBuf::from("."));
        let app_dir = workspace
            .join("target")
            .join("modtool-work")
            .join("ModTool");
        let game_dir = std::env::var_os("MODTOOL_GAME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| workspace.join("target").join("worldmap-game"));
        let mods_dir = game_dir.join("mods");
        let cache_path = app_dir.join("Temp").join("ignore.cache");
        let build_menu = prepare_sandbox_build_menu(resources, &app_dir, &mods_dir);
        Self {
            parent,
            lang,
            mods_dir,
            cache_path,
            build_menu,
            on_top: false,
            suppress_dialogs: false,
        }
    }
}

/// Copy the two pristine build-menu inputs into the writable sandbox layout.
fn prepare_sandbox_build_menu(
    resources: &Resources,
    app_dir: &Path,
    mods_dir: &Path,
) -> Option<BuildMenuLayout> {
    let source = resources.editor_files.as_ref()?;
    let files = [
        (
            Path::new("_lGlobalBuildMenu")
                .join("org")
                .join("000000 BuildMenus.xml"),
            Path::new("_lGlobalBuildMenu")
                .join("org")
                .join("000000 BuildMenus.xml"),
        ),
        (
            Path::new("Population").join("000000 [Demands].xml"),
            Path::new("Population").join("000000 [Demands].xml"),
        ),
    ];
    for (relative, _) in &files {
        let from = source.join(relative);
        if !from.is_file() {
            return None;
        }
        let to = app_dir.join("EditorFiles").join(relative);
        if !to.is_file() {
            if let Some(parent) = to.parent() {
                if fs::create_dir_all(parent).is_err() {
                    return None;
                }
            }
            if fs::copy(&from, &to).is_err() {
                return None;
            }
        }
    }
    Some(BuildMenuLayout::new(app_dir, mods_dir))
}

/// Load `ignore.cache` (44432–44439): one mod folder name per line.
///
/// Blank lines and duplicates (case-insensitive) are ignored; the first
/// spelling of each name wins.
pub fn load_ignore_cache(path: &Path) -> Vec<String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(_) => return Vec::new(),
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut names: Vec<String> = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        let line = if index == 0 {
            line.trim_start_matches('\u{feff}')
        } else {
            line
        };
        let name = line.trim_end_matches('\r').trim();
        if name.is_empty() {
            continue;
        }
        if names
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(name))
        {
            continue;
        }
        names.push(name.to_owned());
    }
    names
}

/// Write `ignore.cache` (`FileWriteLine($FFILE, $G_IGNORE_ARR[$T])`, 61361–61365).
pub fn save_ignore_cache(path: &Path, names: &[String]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let mut text = String::new();
    for name in names {
        text.push_str(name.trim());
        text.push_str("\r\n");
    }
    // Write through a sibling temp file and rename so a crash never leaves a
    // truncated cache behind (the original overwrote in place).
    let tmp = path.with_extension("cache.tmp");
    fs::write(&tmp, text.as_bytes())
        .map_err(|error| format!("cannot write {}: {error}", tmp.display()))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path).map_err(|error| format!("cannot replace {}: {error}", path.display()))
}

/// List the mod folders of `REREADIGNOREGUI` (58204–58233).
///
/// `alien_only`: 0 = all mods, 1 = only folders without `modtool.tag`
/// (`$ALIENONLY = 1`), 2 = only folders with `modtool.tag` (`$ALIENONLY = 2`).
/// Returns `(folder, origin, disabled, colour)` in alphabetical order.
pub fn scan_mods_dir(mods_dir: &Path, alien_only: u8) -> (Vec<ScannedMod>, Vec<String>) {
    let mut rows = Vec::new();
    let mut warnings = Vec::new();
    let entries = match fs::read_dir(mods_dir) {
        Ok(entries) => entries,
        Err(error) => {
            if mods_dir.exists() {
                warnings.push(format!("cannot read {}: {error}", mods_dir.display()));
            }
            return (rows, warnings);
        }
    };
    let mut folders: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue; // 58211: StringLeft($FARR[$T], 1) <> "."
        }
        folders.push(name);
    }
    folders.sort_by_key(|name| name.to_lowercase());

    for name in folders {
        let has_tag = mods_dir.join(&name).join("modtool.tag").is_file();
        let origin = if has_tag {
            ORIGIN_MODTOOL
        } else {
            ORIGIN_ALIEN
        };
        // 58214 / 58217: $ALIENONLY = 1 skips ModTool mods, = 2 skips alien mods.
        if alien_only == 1 && has_tag {
            continue;
        }
        if alien_only == 2 && !has_tag {
            continue;
        }
        let disabled = name.starts_with('-');
        rows.push(ScannedMod {
            folder: name,
            origin,
            disabled,
            colour: if disabled { Some(COL_RED) } else { None },
        });
    }
    (rows, warnings)
}

/// Non-blocking core of the native "Ignore mods" dialog (F27).
pub struct IgnoreModsDialog {
    pub form: NativeForm,
    pub lang: Lang,
    resources: Resources,
    opts: IgnoreModsOptions,
    /// `$G_IGNORE_ARR` (entries without the AutoIt 1-based count slot).
    pub ignored: Vec<String>,
    /// Rows of `$LIGNORELIST` in display order.
    pub rows: Vec<IgnoreRow>,
    /// Last confirmation / error / help notice (tests avoid modal boxes).
    pub last_notice: Option<String>,
    /// Result of the `UPDATEBUILDMENUS()` call performed on `$BTOK`.
    pub last_update: Option<Result<UpdateBuildMenusReport, String>>,
    /// `Some(true)` after OK, `Some(false)` after Cancel/Close, `None` while open.
    pub result: Option<bool>,
    pub done: bool,
    /// Filesystem warnings from rename / scan operations.
    pub warnings: Vec<String>,
    /// In-process `INFOBOX` help panel (`#ignorelist`), F49 `html_ui`.
    help_panel: Option<crate::html_ui::HtmlPanel>,
}

impl IgnoreModsDialog {
    /// Create the hidden native form, load the ignore cache, populate the
    /// ListView (`REREADIGNOREGUI`, 58410), then show it (58411).
    pub fn open(resources: &Resources, options: IgnoreModsOptions) -> Result<Self, String> {
        let spec = form_data_extra::form(FORM_ID)
            .ok_or_else(|| format!("{FORM_ID} missing from form_data_extra"))?;
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            resources,
            options.lang,
            CreateOptions {
                position: None,
                owner: if options.parent.is_null() {
                    None
                } else {
                    Some(options.parent)
                },
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(OWNER_OFFSET),
            },
        )?;
        let ignored = load_ignore_cache(&options.cache_path);
        let mut dialog = Self {
            form,
            lang: options.lang,
            resources: resources.clone(),
            opts: options,
            ignored,
            rows: Vec::new(),
            last_notice: None,
            last_update: None,
            result: None,
            done: false,
            warnings: Vec::new(),
            help_panel: None,
        };
        dialog.install_listview();
        dialog.reread_ignore_ui(0);
        dialog.form.show();
        Ok(dialog)
    }

    /// Column widths (58392–58393), extended style
    /// `LVS_EX_FULLROWSELECT | LVS_EX_CHECKBOXES` and background (58391).
    fn install_listview(&self) {
        self.form
            .listview_set_column_width("$LIGNORELIST", 0, COL_FOLDER_W);
        self.form
            .listview_set_column_width("$LIGNORELIST", 1, COL_ORIGIN_W);
        self.form.listview_enable_checkboxes("$LIGNORELIST");
    }

    /// `REREADIGNOREGUI($LIGNORELIST, $ALIENONLY)` (58204–58233): repopulate
    /// the ListView from `<game>\mods`, check rows listed in `$G_IGNORE_ARR`.
    pub fn reread_ignore_ui(&mut self, alien_only: u8) {
        let (scanned, warnings) = scan_mods_dir(&self.opts.mods_dir, alien_only);
        self.warnings.extend(warnings);
        self.form.listview_clear("$LIGNORELIST");
        self.rows.clear();
        for (index, row) in scanned.into_iter().enumerate() {
            let checked = self
                .ignored
                .iter()
                .any(|entry| entry.eq_ignore_ascii_case(&row.folder));
            self.form
                .listview_add_row("$LIGNORELIST", &[row.folder.clone(), row.origin.to_owned()]);
            if let Some(colour) = row.colour {
                // `GUICtrlSetBkColor($NEWITEM, $COL_RED)` (58221).
                self.form
                    .listview_set_row_color("$LIGNORELIST", index, colour);
            }
            if checked {
                self.form.listview_set_checked("$LIGNORELIST", index, true);
            }
            self.rows.push(IgnoreRow {
                folder: row.folder,
                origin: row.origin,
                disabled: row.disabled,
                colour: row.colour,
                checked,
            });
        }
    }

    /// `$COL_RED` for disabled (`-name`) rows (58220–58222), painted on
    /// `$LIGNORELIST` with `listview_set_row_color`; this accessor exposes the
    /// same RGB metadata.
    pub fn row_background(&self, row: usize) -> Option<u32> {
        self.rows.get(row).and_then(|row| row.colour)
    }

    /// Folder names of the rows whose checkbox is currently checked.
    pub fn checked_folders(&self) -> Vec<String> {
        let count = self.form.listview_count("$LIGNORELIST");
        let mut names = Vec::new();
        for row in 0..count {
            if self.form.listview_is_checked("$LIGNORELIST", row) {
                let name = self.form.listview_cell("$LIGNORELIST", row, 0);
                if !name.is_empty() {
                    names.push(name);
                }
            }
        }
        names
    }

    /// `$BTIGNORESELALL` (58440–58444): check every row.
    pub fn check_all(&mut self) {
        let count = self.form.listview_count("$LIGNORELIST");
        for row in 0..count {
            self.form.listview_set_checked("$LIGNORELIST", row, true);
        }
    }

    /// `$BTIGNORESELNONE` (58445–58449): uncheck every row.
    pub fn uncheck_all(&mut self) {
        let count = self.form.listview_count("$LIGNORELIST");
        for row in 0..count {
            self.form.listview_set_checked("$LIGNORELIST", row, false);
        }
    }

    /// `$BTIGNOREDISABLE` / `$BTIGNOREENABLE` (58420–58439): rename the
    /// selected mod folders with a leading `-` / strip it, then reread.
    fn rename_selected(&mut self, disable: bool) {
        let selected = self.form.listview_selected_rows("$LIGNORELIST");
        let mut names = Vec::new();
        for row in selected {
            let name = self.form.listview_cell("$LIGNORELIST", row, 0);
            if !name.is_empty() {
                names.push(name);
            }
        }
        for name in names {
            let target = if disable {
                if name.starts_with('-') {
                    continue;
                }
                format!("-{name}")
            } else {
                match name.strip_prefix('-') {
                    Some(stripped) if !stripped.is_empty() => stripped.to_owned(),
                    _ => continue,
                }
            };
            let from = self.opts.mods_dir.join(&name);
            let to = self.opts.mods_dir.join(&target);
            match fs::rename(&from, &to) {
                Ok(()) => {}
                Err(error) => {
                    let message = format!("Could not rename {name} to {target}: {error}");
                    self.warnings.push(message.clone());
                    self.notice(&message);
                }
            }
        }
        self.reread_ignore_ui(0);
    }

    /// `$BTOK` (58450–58464): persist the checked rows and refresh the build
    /// menus.
    pub fn accept(&mut self) {
        if self.done {
            return;
        }
        self.ignored = self.checked_folders();
        if let Err(error) = save_ignore_cache(&self.opts.cache_path, &self.ignored) {
            self.warnings.push(error.clone());
            self.notice(&error);
        }
        if let Some(layout) = &self.opts.build_menu {
            let report = update_build_menus(
                layout,
                &UpdateBuildMenusOptions {
                    folder: None,
                    root_folder: Some(&self.opts.mods_dir),
                    only_pop: false,
                    use_global_menu: true,
                    ignore_mods: &self.ignored,
                },
            );
            match report {
                Ok(report) => {
                    for warning in &report.warnings {
                        self.warnings.push(warning.clone());
                    }
                    self.last_update = Some(Ok(report));
                }
                Err(error) => {
                    let message = format!("Build-menu refresh failed: {error}");
                    self.warnings.push(message.clone());
                    self.last_update = Some(Err(error.to_string()));
                    self.notice(&message);
                }
            }
        }
        self.result = Some(true);
        self.done = true;
    }

    /// `$BTCANCEL` (58465–58468) / window close: discard the checked state and
    /// return 0.
    pub fn cancel(&mut self) {
        self.result = Some(false);
        self.done = true;
    }

    /// `$BTIGNOREHELP` (58418–58419): `INFOBOX("#ignorelist")` opens the native
    /// F49 `HtmlPanel` at `#ignorelist`; a missing help file records an honest
    /// notice naming the anchor (no browser fallback).
    fn show_help(&mut self) {
        if let Err(error) = crate::html_ui::show_info_box(
            &mut self.help_panel,
            &self.resources,
            self.lang,
            "#ignorelist",
            self.form.hwnd,
        ) {
            self.notice(&format!(
                "Help {} is not available: {error}",
                HelpAnchor::IgnoreList
            ));
        }
    }

    /// Active native `INFOBOX` help panel (F49), when open.
    pub fn help_panel(&self) -> Option<&crate::html_ui::HtmlPanel> {
        self.help_panel.as_ref()
    }

    fn notice(&mut self, message: &str) {
        self.last_notice = Some(message.to_owned());
        if self.opts.suppress_dialogs {
            eprintln!("{message}");
        } else {
            message_box(self.form.hwnd, message, APP_TITLE, 0x40);
        }
    }

    /// Rebuild the form in `lang` while keeping the checked rows, the current
    /// ignore list and the rows/selection metadata.
    pub fn switch_language(&mut self, lang: Lang, resources: &Resources) -> Result<(), String> {
        if self.done {
            return Ok(());
        }
        let checked = self.checked_folders();
        let selected = self.form.listview_selected("$LIGNORELIST");
        let spec = form_data_extra::form(FORM_ID)
            .ok_or_else(|| format!("{FORM_ID} missing from form_data_extra"))?;
        let new_form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            resources,
            lang,
            CreateOptions {
                position: None,
                owner: if self.opts.parent.is_null() {
                    None
                } else {
                    Some(self.opts.parent)
                },
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(OWNER_OFFSET),
            },
        )?;
        crate::html_ui::close_info_box(&mut self.help_panel);
        let old = std::mem::replace(&mut self.form, new_form);
        drop(old);
        self.lang = lang;
        self.resources = resources.clone();
        self.install_listview();
        // The freshly loaded cache list is replaced by the in-memory state
        // (which accepted edits keep); the visible checkboxes win because
        // they are the live user state.
        self.ignored = checked.clone();
        self.reread_ignore_ui(0);
        let count = self.form.listview_count("$LIGNORELIST");
        for row in 0..count {
            let folder = self.form.listview_cell("$LIGNORELIST", row, 0);
            let is_checked = checked
                .iter()
                .any(|entry| entry.eq_ignore_ascii_case(&folder));
            self.form
                .listview_set_checked("$LIGNORELIST", row, is_checked);
        }
        if let Some(row) = selected {
            if row < count {
                self.form.listview_select("$LIGNORELIST", row);
            }
        }
        self.form.show();
        Ok(())
    }

    /// Process a UI event; returns `true` once the dialog is finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        if crate::html_ui::dispatch_info_box(&mut self.help_panel, event) {
            return false;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                crate::html_ui::close_info_box(&mut self.help_panel);
                self.cancel();
                true
            }
            UiEvent::Key { vk, .. } => match vk {
                0x0D => {
                    crate::html_ui::close_info_box(&mut self.help_panel);
                    self.accept();
                    true
                }
                0x1B => {
                    crate::html_ui::close_info_box(&mut self.help_panel);
                    self.cancel();
                    true
                }
                _ => false,
            },
            UiEvent::Command { window, id, .. } if window == hwnd => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match var {
                    "$BTIGNOREHELP" => self.show_help(),
                    "$BTIGNOREDISABLE" => self.rename_selected(true),
                    "$BTIGNOREENABLE" => self.rename_selected(false),
                    "$BTIGNORESELALL" => self.check_all(),
                    "$BTIGNORESELNONE" => self.uncheck_all(),
                    "$BTOK" => {
                        crate::html_ui::close_info_box(&mut self.help_panel);
                        self.accept();
                    }
                    "$BTCANCEL" => {
                        crate::html_ui::close_info_box(&mut self.help_panel);
                        self.cancel();
                    }
                    _ => {}
                }
                self.done
            }
            _ => false,
        }
    }

    /// Blocking modal loop: create the `DESATURATEGUI_ON` guard (58371),
    /// disable the parent, pump messages until the dialog finishes, drop the
    /// form and guard, re-enable and foreground the parent. Returns the AutoIt
    /// return value (true = 1 after OK, false = 0 on Cancel).
    pub fn run(mut self) -> bool {
        let parent = self.opts.parent;
        let parent_alive = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
        // DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE) (58371), gated by the
        // INI desaturate_value setting (0 = no-op like 74560).
        let desaturation = if parent_alive {
            Some(ModalDesaturation::on(parent, &self.resources))
        } else {
            None
        };
        if parent_alive {
            unsafe {
                EnableWindow(parent, 0);
            }
        }
        let _ = drain_events();
        self.form.show();
        self.form.foreground();
        let mut parent_close = false;
        while !self.done {
            if !pump_messages(15) {
                break;
            }
            for event in drain_events() {
                if parent_alive
                    && matches!(event, UiEvent::Close { window } if window == parent as isize)
                {
                    parent_close = true;
                    self.cancel();
                    break;
                }
                if self.handle_event(event) {
                    break;
                }
            }
            if !self.done && !self.form.is_alive() {
                break;
            }
        }
        let result = self.result.unwrap_or(false);
        drop(self);
        // DESATURATEGUI_OFF($ISDESAT, 1, $IGNOREGUI) (58460/58466) plus the
        // port's Close/Esc/WM_QUIT/drop exit paths.
        drop(desaturation);
        if parent_alive {
            unsafe {
                EnableWindow(parent, 1);
                SetForegroundWindow(parent);
                if parent_close {
                    PostMessageW(parent, WM_CLOSE, 0, 0);
                }
            }
        }
        result
    }
}

/// Blocking `CREATEIGNOREGUI($PARENT, $MODE = 0)` (58370–58471): opens the
/// dialog and runs its modal loop; returns `true` (AutoIt 1) after OK and
/// `false` (AutoIt 0) after Cancel/Close.
pub fn create_ignore_gui(options: IgnoreModsOptions, resources: &Resources) -> bool {
    let suppress = options.suppress_dialogs;
    match IgnoreModsDialog::open(resources, options) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            let message = format!("Could not open the Ignore mods dialog: {error}");
            eprintln!("warning: {message}");
            if !suppress {
                message_box(std::ptr::null_mut(), &message, APP_TITLE, 0x30);
            }
            false
        }
    }
}

/// Group checked rows by origin (`ModTool` / `Alien`) for tests/reports.
pub fn count_origins(rows: &[IgnoreRow]) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for row in rows {
        *counts.entry(row.origin).or_insert(0) += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::translate;

    #[test]
    fn cache_roundtrip_and_scan_filtering() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("Temp").join("ignore.cache");
        let names = vec!["ModA".to_owned(), "Other Mod".to_owned()];
        save_ignore_cache(&cache, &names).unwrap();
        assert_eq!(load_ignore_cache(&cache), names);
        // BOM, CRLF, blanks and case-insensitive duplicates.
        fs::write(&cache, "\u{feff}ModA\r\n\r\nmoda\r\nOther Mod\r\n").unwrap();
        assert_eq!(
            load_ignore_cache(&cache),
            vec!["ModA".to_owned(), "Other Mod".to_owned()]
        );
        assert!(load_ignore_cache(&dir.path().join("missing.cache")).is_empty());

        let mods = dir.path().join("mods");
        fs::create_dir_all(mods.join("beta")).unwrap();
        fs::create_dir_all(mods.join("Alpha")).unwrap();
        fs::create_dir_all(mods.join("-Disabled")).unwrap();
        fs::create_dir_all(mods.join(".hidden")).unwrap();
        fs::write(
            mods.join("Alpha").join("modtool.tag"),
            "[ModTool]\nProduct\n",
        )
        .unwrap();
        let (rows, warnings) = scan_mods_dir(&mods, 0);
        assert!(warnings.is_empty());
        let names: Vec<&str> = rows.iter().map(|row| row.folder.as_str()).collect();
        assert_eq!(names, vec!["-Disabled", "Alpha", "beta"]);
        assert_eq!(rows[0].origin, ORIGIN_ALIEN);
        assert!(rows[0].disabled);
        assert_eq!(rows[0].colour, Some(COL_RED));
        assert_eq!(rows[1].origin, ORIGIN_MODTOOL);
        assert_eq!(rows[1].colour, None);
        assert_eq!(rows[2].origin, ORIGIN_ALIEN);

        let (only_alien, _) = scan_mods_dir(&mods, 1);
        assert_eq!(only_alien.len(), 2);
        assert!(only_alien.iter().all(|row| row.origin == ORIGIN_ALIEN));
        let (only_modtool, _) = scan_mods_dir(&mods, 2);
        assert_eq!(only_modtool.len(), 1);
        assert_eq!(only_modtool[0].folder, "Alpha");

        let (missing, warnings) = scan_mods_dir(&dir.path().join("nope"), 0);
        assert!(missing.is_empty());
        assert!(
            warnings.is_empty(),
            "missing dir is like @error of _FileListToArray"
        );
    }

    #[test]
    fn help_anchor_is_ignorelist() {
        assert_eq!(HelpAnchor::IgnoreList.as_str(), "ignorelist");
        assert_eq!(translate(Lang::German, "Ignore mods"), "Mods ignorieren");
    }
}
