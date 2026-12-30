//! Native Asset Splitter dialog (`CREATESPLITASSETSGUI`, F50, AutoIt
//! 68571-68690) on the ported `EXPORTTEMPLATES` (68539-68570) and `SPLITASSETS`
//! (68691-68743) data workflows in [`modtool_features::export`] /
//! [`modtool_anno::legacy_split`].
//!
//! Source: `_research/autoit/AssetEditor.decoded.au3` (SHA-256
//! `0D2723C6…EF22F716`). Every line number below refers to that file.
//!
//! # AutoIt line map
//!
//! | AutoIt function / branch | Lines | Rust |
//! |---|---|---|
//! | `CREATESPLITASSETSGUI` window + controls | 68571-68644 | [`SplitAssetsDialog::open`], `form_data_extra::form("F50")` |
//! | `CREATEWINDOW($GUIW, $GUIH, 1)` chrome | 67713-67732 (call 68584) | F50 rows `F50-I0001`..`F50-I0008` |
//! | source bootstrap `SOURCE_XML/assets.xml` / `RDAEXTRACTFILE()` | 68577-68579 | [`SplitAssetsDialog::open`] / `click_extract_assets` honest notice (no external RDA extraction) |
//! | event loop | 68645-68689 | [`SplitAssetsDialog::handle_event`] |
//! | `$BTSTANDARD` | 68649-68654 | `restore_standard_template_filter` |
//! | `$BTLISTTEMPLATES` | 68655-68656 | `ShellExecute(bin\assetsplit.txt)` |
//! | `$BTTARGETDIR` | 68657-68661 | [`FolderPicker`] / [`NativeFolderPicker`] |
//! | `$BTHELPSPLIT` | 68662-68663 | `INFOBOX("#splitter")` → [`HtmlPanel::info_box`] (F49, in-process) |
//! | `$BTEXTRACTTEMPLATES` | 68664-68674 | `export_templates` inside F38 [`ProgressOverlay`] + "[Show target folder?]" |
//! | `$BTCREATESPLITS` | 68675-68683 | `split_assets` inside F38 [`ProgressOverlay`] + "[Show target folder?]" |
//! | `$BTEXIT` | 68684-68687 | Esc / close → dialog finished (also closes the help panel) |
//! | `EXPORTTEMPLATES` | 68539-68570 | `ExportTemplatesOptions` / `export_templates` |
//! | `SPLITASSETS` | 68691-68743 | `SplitAssetsOptions` / `split_assets` |
//! | `_PROGRESSON` / `_PROGRESSSET` / `_PROGRESSOFF` | 63160-63186, 63217-63245, 68667-68669, 68708-68742 | [`ProgressOverlay`] (`ProgressKind::Main`, F38) + [`SplitProgress`] log (`progress_log`, `last_progress`) |
//! | `CHECKHTML` (`$NMSG` loop) | 68279-68340, 68647 | [`SplitAssetsDialog::handle_event`] forwards panel events (`$IDBUTTON_*`, close, Esc) |
//! | `SHOWINFOMSG` | 55457 (calls 68651/68653/68670/68673/68679/68682) | [`SplitNotice`] + `notify` (default `message_box`) |
//! | `YESNO("", "Show target folder?")` | 55523, calls 68671/68680 | `confirm_show_target` (default `message_box` `MB_YESNO`) |
//! | `INFOBOX` / `SHOWHTML` / `HIDEHTML` / `INITHTML` | 68268-68274 / 68423-68441 / 68275-68278 / 68345-68422 | [`HtmlPanel`] (F49), opened lazily by `$BTHELPSPLIT` |
//!
//! # Entry points
//!
//! * [`SplitAssetsDialog::open`] + [`SplitAssetsDialog::handle_event`] — the
//!   non-blocking dialog core (real Win32 controls, feeds on synthetic or
//!   native [`UiEvent`]s).
//! * [`open_split_assets`] — blocking modal helper: creates the dialog hidden
//!   with `owner: Some(parent)` and the source's centred `owner_offset`
//!   (`(1600 - 420) / 2, (692 - 440) / 2`), runs
//!   `DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE)` (68581) through
//!   `dialogs::ModalDesaturation::on(parent, resources)`, disables the parent,
//!   pumps messages until `$BTEXIT` / Esc / close (a `WM_CLOSE` on the parent
//!   cancels the dialog and is re-posted), drops the dialog and the guard
//!   (`DESATURATEGUI_OFF` 68685), re-enables and foregrounds the parent and
//!   returns the final [`SplitResult`].
//!
//! # Fixed legacy defects / deviations
//!
//! 1. **`EXPORTTEMPLATES` result ignored** (68664-68670): the source showed
//!    "Success." and the "Show target folder?" prompt even when
//!    `templates.xml` was missing or export failed. The port reports the
//!    backend error as an honest notice ([`NoticeKind::Error`]) and skips the
//!    prompt; success/failure comes from `export_templates`.
//! 2. **`$BTCREATESPLITS` opened `<target>/Templates`** (68680, copy-paste
//!    from the templates branch) although `SPLITASSETS` writes
//!    `<target>/Assets`. The port opens the actual output folder
//!    (`report.assets_dir`); the templates branch opens `report.templates_dir`.
//! 3. **`RDAEXTRACTFILE()` on open** (68577-68579): the original launched an
//!    external RDA unpacker when `SOURCE_XML/assets.xml` was missing. The port
//!    never starts external tools; the missing source files are reported
//!    honestly when "Extract assets" runs (prepare `source_xml/` with the CLI
//!    `extract-latest`, or pass [`SplitOptions::source`]).
//! 4. **`FileExists($FOLDER)` accepted files** (68666/68677): the port
//!    requires an existing directory before extracting; otherwise "Invalid
//!    output folder." is shown (the original failed later inside the splitter).
//! 5. **`FileSelectFolder`** is a native `SHBrowseForFolderW` folder picker
//!    ([`NativeFolderPicker`]); tests/embedding can inject [`FolderPicker`].
//! 6. **`ShellExecute`** on `bin/assetsplit.txt` / the target folder opens the
//!    path with the default shell handler (`shell_open` seam). The help button
//!    no longer launches the browser: it uses the in-process F49 [`HtmlPanel`]
//!    (`INFOBOX`, 68268-68274). A missing template-filter file is reported
//!    instead of silently failing.
//! 7. **Progress overlays** (`_PROGRESSON` / `_PROGRESSSET` / `_PROGRESSOFF`,
//!    63160-63186 / 63217-63245) are rendered with the real F38
//!    [`ProgressOverlay`] (`ProgressKind::Main`, 460×87, topmost, disables the
//!    splitter dialog while open). `EXPORTTEMPLATES` opens it with
//!    `"Extracting..."` / `"Reading templates.xml..."` (68667-68669);
//!    `SPLITASSETS` opens it with `"Extracting XML data..."` /
//!    `"Reading assets.xml..."` centered on the dialog and calls `_PROGRESSSET`
//!    for the three phases (`Extracting XML data...` / `Formatting XML
//!    data...` / `Completing inheritances...`, 68695-68742). The overlay is
//!    closed before any notice on success and error paths. The phase record
//!    stays in [`SplitAssetsDialog::progress_log`] / `last_progress`. AutoIt
//!    read dynamic percentages from the external `AssetSplit.exe` handshake
//!    `bin/fixer.txt`; the in-process Rust split has no such side channel, so
//!    the three phases use the fixed milestones in
//!    [`SPLIT_PROGRESS_PERCENTS`] (`0`, `50`, `100`) and the phase-2/3 subtext
//!    is the source's single-space `" "` (the log keeps the empty detail).
//!    `SplitOptions::progress_overlay = false` disables window creation and
//!    `SplitOptions::progress_hook` observes the real overlay at
//!    `Opened`/`Updated`/`Closed` (tests/embedding). A failed overlay creation
//!    never aborts the operation and is recorded in
//!    [`SplitAssetsDialog::progress_overlay_error`].
//! 8. **`SHOWINFOMSG` / `YESNO`** are replaced by stock `message_box`
//!    dialogs by default (fast transient info boxes are not ported, see F17).
//!    `notify` / `confirm_show_target` seams let tests and embedders observe
//!    the texts without modal dialogs.
//! 9. **Hidden creation** (as requested for the port): the window is created
//!    hidden, the `$ITARGETDIR` text (`@DesktopDir` or
//!    [`SplitOptions::target_dir`]) is filled in, then it is shown.
//! 10. **Keyboard**: Esc closes the dialog (`$BTEXIT`); Enter activates the
//!     focused child button (the original had no explicit key handling).
//! 11. **Source text language fallback** (55204): `texts_<ui language>.xml` in
//!     `source_xml` falls back to `texts_german.xml`, and localization is
//!     disabled (`LocalSource::texts = None`) when neither file exists, instead
//!     of letting the splitter fail on a missing `texts_*.xml`.
//! 12. **Template filter list**: `split_assets` with
//!     `SplitTemplateList::Default` uses `bin/assetsplit.txt` (edited by
//!     "Edit..." / restored by "Standard"), falling back to
//!     `bin/used_templates.txt` / bundled list (backend deviation 6).
//! 13. **Language switch**: no `RELOADAPP`; [`SplitAssetsDialog::set_language`]
//!     rebuilds the form in place preserving the target folder text and the
//!     checkbox states and closes the help panel (the source destroys
//!     `$HTMLGUI` in `SETLANG`); the next `$BTHELPSPLIT` opens it in the new
//!     language.
//! 14. **In-process help panel** (`$BTHELPSPLIT` → `INFOBOX("#splitter")`
//!     68662-68663, 68268-68274): the port opens the F49 [`HtmlPanel`] lazily
//!     on the first help click, reuses it for later clicks, and forwards
//!     panel events from [`SplitAssetsDialog::handle_event`] (matching
//!     `CHECKHTML($NMSG)` in the source loop, 68647): `$IDBUTTON_*` topic /
//!     Home / Content / Back / Forward navigation, Close (`$IDBUTTON_EXIT`),
//!     `WM_CLOSE` and Esc hide and drop the panel; Esc is consumed while the
//!     panel is visible and only closes the dialog afterwards. The panel is
//!     also closed on `$BTEXIT` / `WM_CLOSE` / language switch. `Website`
//!     (`$IDBUTTON_VIDEOS`) opens the URL in the default browser like
//!     `SHOWVIDEO` (68333-68334), never the help page itself. When
//!     `html/<lang>/modtool.htm` (or the `ger` fallback) is missing the
//!     button shows the honest error notice `"Help page not found
//!     (html/<lang>/modtool.htm)."` and opens no panel instead of handing a
//!     missing path to IE. The panel is positioned at `editor_rect`'s origin
//!     when provided, else the centred 1600×692 editor origin.
//! 15. **`DESATURATEGUI_ON/OFF`** (68581 / 68685): adopted in the blocking
//!     [`open_split_assets`] helper through
//!     `dialogs::ModalDesaturation::on(parent, resources)` —
//!     `DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE)` (default step `-20`),
//!     gated by the INI `desaturate_value` setting (0 = no-op like 74560).
//!     The guard is stored in [`SplitAssetsDialog::desaturation`] for the
//!     modal loop and released on every exit (`$BTEXIT`, Esc, close, parent
//!     close, `WM_QUIT`, drop) before the parent is explicitly re-enabled;
//!     guard-only fallback when capture fails/blank (`painted() == false`,
//!     parent still disabled/restored). Non-blocking
//!     [`SplitAssetsDialog::open`] creates no guard.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use modtool_anno::legacy_split::LocalSource;
use modtool_features::export::{
    ExportTemplatesOptions, ExportTemplatesReport, SplitAssetsOptions, SplitAssetsReport,
    export_templates, restore_standard_template_filter, split_assets, split_template_filter_path,
};
use modtool_features::translation::GameTextDictionary;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus};
use windows_sys::Win32::UI::Shell::{CSIDL_DESKTOPDIRECTORY, SHGetFolderPathW, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsChild, IsWindow, PostMessageW, PostQuitMessage, SendMessageW,
    SetForegroundWindow, WM_CLOSE,
};

use crate::app::APP_TITLE;
use crate::dialogs::ModalDesaturation;
use crate::form::{Kind, Lang, translate};
use crate::form_data_extra::{self, ExtraFormSpec};
use crate::html_ui::{HtmlCommand, HtmlPanel, HtmlPanelOptions, help_file_path};
use crate::infomsg_ui::{ProgressKind, ProgressOptions, ProgressOverlay};
use crate::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages, wide,
};
use crate::resources::Resources;

/// Inventory id of the splitter dialog (`CREATESPLITASSETSGUI`).
pub const SPLIT_FORM_ID: &str = "F50";
/// `$GUIW = 420` (68572).
pub const SPLIT_WINDOW_WIDTH: i32 = 420;
/// `$GUIH = 440` (68573).
pub const SPLIT_WINDOW_HEIGHT: i32 = 440;
/// `$G_GUI_W` / `$G_GUI_H` fallback editor shell (55252-55253).
pub const DEFAULT_EDITOR_RECT: (i32, i32, i32, i32) = (0, 0, 1600, 692);
/// Output subfolder created by `SPLITASSETS` (`$TARGETDIR & "\Assets"`, 68694).
pub const ASSETS_SUBDIR: &str = "Assets";
/// Output subfolder created by `EXPORTTEMPLATES` (`$TARGETDIR & "\Templates"`, 68550).
pub const TEMPLATES_SUBDIR: &str = "Templates";
/// Help anchor opened by `$BTHELPSPLIT` (`INFOBOX("#splitter")`, 68663).
pub const HELP_ANCHOR: &str = "#splitter";
/// Milestone percentages painted by `SPLITASSETS` for its three phases
/// (`_PROGRESSSET(100 * $Z / $N, ...)`, 68739). AutoIt read `$Z`/`$N` from
/// the external `AssetSplit.exe` handshake `bin/fixer.txt` (68714-68725); the
/// in-process Rust split has no such side channel, so the phases map to these
/// fixed milestones: extracting 0%, formatting 50%, completing 100%.
pub const SPLIT_PROGRESS_PERCENTS: [i32; 3] = [0, 50, 100];
/// Phase index of `"Extracting XML data..."` (68695).
pub const SPLIT_PHASE_EXTRACT: usize = 0;
/// Phase index of `"Formatting XML data..."` (68696).
pub const SPLIT_PHASE_FORMAT: usize = 1;
/// Phase index of `"Completing inheritances..."` (68697).
pub const SPLIT_PHASE_COMPLETE: usize = 2;

/// Kind of `SHOWINFOMSG` notice (`$COL_GREEN` success/info, `$COL_RED` error).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Success,
    Error,
}

/// One `SHOWINFOMSG` message shown by the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitNotice {
    pub kind: NoticeKind,
    pub text: String,
}

/// One recorded progress phase (`_PROGRESSON` / `_PROGRESSSET`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitProgress {
    pub title: String,
    pub detail: String,
}

/// Folder chooser used by `$BTTARGETDIR` (`FileSelectFolder`, 68658).
pub trait FolderPicker {
    /// Returns the selected folder or `None` when cancelled.
    fn choose(&self, owner: HWND, title: &str, initial: &Path) -> Option<PathBuf>;
}

// `SHBrowseForFolderW` / `BROWSEINFOW` live behind the
// `Win32_UI_Shell_Common` feature which this crate does not enable; declare the
// stable shell32 ABI directly (pure Rust FFI, same approach as settings_ui).
#[repr(C)]
struct BrowseInfoW {
    hwnd_owner: HWND,
    pidl_root: *mut c_void,
    display_name: *mut u16,
    title: *const u16,
    flags: u32,
    callback: *const c_void,
    lparam: isize,
    image: i32,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHBrowseForFolderW(info: *const BrowseInfoW) -> *mut c_void;
    fn SHGetPathFromIDListW(pidl: *const c_void, path: *mut u16) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    // Unique Rust name so the declaration never clashes with other modules'
    // `CoTaskMemFree` bindings.
    #[link_name = "CoTaskMemFree"]
    fn free_split_pidl(pointer: *const c_void);
}

unsafe extern "system" fn browse_initial_folder(
    hwnd: HWND,
    msg: u32,
    _lparam: isize,
    data: isize,
) -> i32 {
    const BFFM_INITIALIZED: u32 = 1;
    const BFFM_SETSELECTIONW: u32 = 0x0400 + 0x67;
    if msg == BFFM_INITIALIZED && data != 0 {
        unsafe {
            SendMessageW(hwnd, BFFM_SETSELECTIONW, 1, data);
        }
    }
    0
}

/// Default [`FolderPicker`] using `SHBrowseForFolderW` with the source title
/// (`GUI_TRANSLATE("Select output folder")`).
pub struct NativeFolderPicker;

impl FolderPicker for NativeFolderPicker {
    fn choose(&self, owner: HWND, title: &str, initial: &Path) -> Option<PathBuf> {
        const BIF_RETURNONLYFSDIRS: u32 = 0x0001;
        const BIF_EDITBOX: u32 = 0x0010;
        let title_wide = wide(title);
        let initial_wide = wide(&initial.to_string_lossy());
        let mut display = [0u16; 260];
        let info = BrowseInfoW {
            hwnd_owner: owner,
            pidl_root: std::ptr::null_mut(),
            display_name: display.as_mut_ptr(),
            title: title_wide.as_ptr(),
            flags: BIF_RETURNONLYFSDIRS | BIF_EDITBOX,
            callback: browse_initial_folder as *const c_void,
            lparam: initial_wide.as_ptr() as isize,
            image: 0,
        };
        let pidl = unsafe { SHBrowseForFolderW(&info) };
        if pidl.is_null() {
            return None;
        }
        let mut path = [0u16; 1024];
        let ok = unsafe { SHGetPathFromIDListW(pidl, path.as_mut_ptr()) };
        unsafe {
            free_split_pidl(pidl);
        }
        if ok == 0 {
            return None;
        }
        let len = path
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(path.len());
        let text = String::from_utf16_lossy(&path[..len]);
        if text.is_empty() {
            None
        } else {
            Some(PathBuf::from(text))
        }
    }
}

/// `YESNO("", GUI_TRANSLATE("Show target folder?"))` (68671/68680): returns
/// `true` for Yes.
pub type SplitConfirmFn = Box<dyn Fn(&Path) -> bool>;
/// `ShellExecute(path)` seam.
pub type SplitShellOpenFn = Box<dyn Fn(&Path)>;
/// `SHOWINFOMSG` sink.
pub type SplitNotifyFn = Box<dyn Fn(&SplitNotice)>;

/// Lifecycle stage of the F38 progress overlay passed to a
/// [`SplitProgressHook`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SplitProgressStage {
    /// `_PROGRESSON` (63160-63186): the overlay window was created and shown
    /// (the splitter dialog is disabled while the overlay is open).
    Opened,
    /// `_PROGRESSSET` (63217-63236): percentage and/or phase texts updated.
    Updated,
    /// `_PROGRESSOFF` (63237-63245): the overlay was hidden and the splitter
    /// dialog re-enabled (`ProgressOverlay::is_closed()` is `true`).
    Closed,
}

/// Observer of the real F38 [`ProgressOverlay`] (tests/embedding): called
/// synchronously at every [`SplitProgressStage`] while the overlay is alive.
/// Inspect the overlay fields (`form.text("$PROGMAINTEXT")`, `percent`,
/// `progress_rect`, `hwnd()`, `is_topmost()`, `is_closed()`, …) in the hook;
/// after the command returns the window has been destroyed.
pub type SplitProgressHook = Box<dyn FnMut(&ProgressOverlay, SplitProgressStage)>;

/// Test/embedding hook run by [`open_split_assets`] after opening the dialog
/// and disabling the parent.
pub type SplitOpenedHook = Box<dyn FnMut(&mut SplitAssetsDialog)>;

/// Opening options for [`SplitAssetsDialog::open`] / [`open_split_assets`].
pub struct SplitOptions {
    /// `@ScriptDir` (`bin/assetsplit.txt`, `source_xml/`). Default: the
    /// resources ModTool directory.
    pub app_dir: Option<PathBuf>,
    /// Initial `$ITARGETDIR` text; `None` = user's Desktop (`@DesktopDir`).
    pub target_dir: Option<PathBuf>,
    /// Explicit splitter inputs (`SOURCE_XML` files). `None` derives them from
    /// `<app_dir>/source_xml`.
    pub source: Option<LocalSource>,
    /// `$GGTEMPLATES` input for `EXPORTTEMPLATES`; `None` = `source.templates`.
    pub templates_xml: Option<PathBuf>,
    /// `$ODICTIONARY` used for `EXPORTTEMPLATES` comments; `None` loads the
    /// texts file of the resolved source (comments only when it loads).
    pub dictionary: Option<GameTextDictionary>,
    /// Override the `<language>` token of `texts_<language>.xml` in
    /// `source_xml` (default from the UI language).
    pub texts_language: Option<String>,
    /// Editor rectangle `(x, y, w, h)` for centring (source
    /// `$G_GUI_X + ($G_GUI_W - $GUIW) / 2`, `$G_GUI_Y + ($G_GUI_H - $GUIH) / 2`).
    pub editor_rect: Option<(i32, i32, i32, i32)>,
    /// `FileSelectFolder` seam; `None` = [`NativeFolderPicker`].
    pub folder_picker: Option<Box<dyn FolderPicker>>,
    /// "Show target folder?" confirmation seam; `None` = `message_box` YESNO.
    pub confirm_show_target: Option<SplitConfirmFn>,
    /// `ShellExecute` seam; `None` = `ShellExecuteW("open", …)`.
    pub shell_open: Option<SplitShellOpenFn>,
    /// `SHOWINFOMSG` sink; `None` = `message_box`.
    pub notify: Option<SplitNotifyFn>,
    /// Hook used by [`open_split_assets`] (tests/embedding).
    pub on_opened: Option<SplitOpenedHook>,
    /// Create the real F38 [`ProgressOverlay`] while `EXPORTTEMPLATES` /
    /// `SPLITASSETS` run (default `true`). Set to `false` for headless runs
    /// that only need the [`SplitAssetsDialog::progress_log`] record.
    pub progress_overlay: bool,
    /// Observer of the real F38 progress overlay (`Opened` / `Updated` /
    /// `Closed`); tests and embedders can inspect the native overlay while the
    /// synchronous backend call runs.
    pub progress_hook: Option<SplitProgressHook>,
}

impl Default for SplitOptions {
    fn default() -> Self {
        Self {
            app_dir: None,
            target_dir: None,
            source: None,
            templates_xml: None,
            dictionary: None,
            texts_language: None,
            editor_rect: None,
            folder_picker: None,
            confirm_show_target: None,
            shell_open: None,
            notify: None,
            on_opened: None,
            progress_overlay: true,
            progress_hook: None,
        }
    }
}

impl SplitOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_app_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.app_dir = Some(dir.into());
        self
    }

    pub fn with_target_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.target_dir = Some(dir.into());
        self
    }

    pub fn with_source(mut self, source: LocalSource) -> Self {
        self.source = Some(source);
        self
    }

    pub fn with_templates_xml(mut self, path: impl Into<PathBuf>) -> Self {
        self.templates_xml = Some(path.into());
        self
    }

    pub fn with_dictionary(mut self, dictionary: GameTextDictionary) -> Self {
        self.dictionary = Some(dictionary);
        self
    }

    pub fn with_texts_language(mut self, language: impl Into<String>) -> Self {
        self.texts_language = Some(language.into());
        self
    }

    pub fn with_editor_rect(mut self, x: i32, y: i32, width: i32, height: i32) -> Self {
        self.editor_rect = Some((x, y, width, height));
        self
    }

    pub fn with_folder_picker(mut self, picker: Box<dyn FolderPicker>) -> Self {
        self.folder_picker = Some(picker);
        self
    }

    pub fn with_confirm_show_target(mut self, confirm: impl Fn(&Path) -> bool + 'static) -> Self {
        self.confirm_show_target = Some(Box::new(confirm));
        self
    }

    pub fn with_shell_open(mut self, open: impl Fn(&Path) + 'static) -> Self {
        self.shell_open = Some(Box::new(open));
        self
    }

    pub fn with_notify(mut self, notify: impl Fn(&SplitNotice) + 'static) -> Self {
        self.notify = Some(Box::new(notify));
        self
    }

    pub fn with_on_opened(mut self, hook: impl FnMut(&mut SplitAssetsDialog) + 'static) -> Self {
        self.on_opened = Some(Box::new(hook));
        self
    }

    /// Enable/disable the real F38 progress overlay window (default enabled).
    pub fn with_progress_overlay(mut self, enabled: bool) -> Self {
        self.progress_overlay = enabled;
        self
    }

    /// Observe the real F38 progress overlay lifecycle (`Opened` / `Updated` /
    /// `Closed`) with access to the live [`ProgressOverlay`].
    pub fn with_progress_hook(
        mut self,
        hook: impl FnMut(&ProgressOverlay, SplitProgressStage) + 'static,
    ) -> Self {
        self.progress_hook = Some(Box::new(hook));
        self
    }
}

/// Final state returned by [`open_split_assets`].
#[derive(Debug, Clone)]
pub struct SplitResult {
    /// Final `$ITARGETDIR` text.
    pub target_dir: String,
    /// Last successful `EXPORTTEMPLATES` run.
    pub templates: Option<ExportTemplatesReport>,
    /// Last successful `SPLITASSETS` run.
    pub split: Option<SplitAssetsReport>,
    /// Every `SHOWINFOMSG` notice shown during the session.
    pub notices: Vec<SplitNotice>,
    /// Last backend error (templates export or asset split).
    pub last_error: Option<String>,
}

fn form_spec() -> &'static ExtraFormSpec {
    form_data_extra::form(SPLIT_FORM_ID).expect("F50 CREATESPLITASSETSGUI is in form_data_extra")
}

fn split_controls() -> &'static [crate::form::ControlSpec] {
    form_spec().controls
}

/// `@ScriptDir & "\Workspace\"`-style default: the resources ModTool directory.
fn default_app_dir(resources: &Resources) -> PathBuf {
    if let Some(dir) = &resources.modtool_dir {
        return dir.clone();
    }
    if let Some(root) = &resources.workspace_root {
        return root.clone();
    }
    PathBuf::from(".")
}

/// `@DesktopDir` (`GUICtrlCreateInput(@DesktopDir, …)`, 68596).
fn desktop_dir() -> PathBuf {
    let mut buffer = [0u16; 260];
    let hr = unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            CSIDL_DESKTOPDIRECTORY as i32,
            std::ptr::null_mut(),
            0,
            buffer.as_mut_ptr(),
        )
    };
    if hr >= 0 {
        let len = buffer
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(buffer.len());
        if len > 0 {
            return PathBuf::from(String::from_utf16_lossy(&buffer[..len]));
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let desktop = PathBuf::from(profile).join("Desktop");
        if desktop.is_dir() {
            return desktop;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn game_language_name(lang: Lang) -> &'static str {
    match lang {
        Lang::English => "english",
        Lang::German => "german",
    }
}

/// `SOURCE_XML` inputs (`assets.xml`, `templates.xml`, `properties.xml`,
/// `texts_<lang>.xml`) below `app_dir`, with the legacy `texts_german.xml`
/// fallback (55204) and `Language::None` when no texts file exists.
fn derive_split_source(app_dir: &Path, lang: Lang, language_override: Option<&str>) -> LocalSource {
    let root = app_dir.join("source_xml");
    let name = language_override
        .map(str::to_owned)
        .unwrap_or_else(|| game_language_name(lang).to_owned());
    let mut texts = root.join(format!("texts_{name}.xml"));
    if !texts.is_file() {
        let german = root.join("texts_german.xml");
        if german.is_file() {
            texts = german;
        } else {
            return LocalSource {
                assets: root.join("assets.xml"),
                templates: root.join("templates.xml"),
                properties: root.join("properties.xml"),
                texts: None,
            };
        }
    }
    LocalSource {
        assets: root.join("assets.xml"),
        templates: root.join("templates.xml"),
        properties: root.join("properties.xml"),
        texts: Some(texts),
    }
}

/// `(position, owner_offset)` for `NativeForm::create`: either an absolute
/// screen position or an offset relative to the owner window.
type Placement = (Option<(i32, i32)>, Option<(i32, i32)>);

/// Position / owner-offset for the dialog: source formulas centre it over the
/// editor (`$GUIX = $G_GUI_X + ($G_GUI_W - $GUIW) / 2`,
/// `$GUIY = $G_GUI_Y + ($G_GUI_H - $GUIH) / 2`). With an owner and no explicit
/// editor rect the canonical 1600x692 offset is passed as `owner_offset`
/// (like `QUICKLOAD`).
fn placement(
    owner: Option<HWND>,
    editor_rect: Option<(i32, i32, i32, i32)>,
    width: i32,
    height: i32,
) -> Placement {
    if let Some((x, y, editor_w, editor_h)) = editor_rect {
        return (
            Some((x + (editor_w - width) / 2, y + (editor_h - height) / 2)),
            None,
        );
    }
    let offset = ((1600 - width) / 2, (692 - height) / 2);
    if owner.is_some() {
        (None, Some(offset))
    } else {
        (Some(offset), None)
    }
}

/// Native Asset Splitter dialog state + real Win32 form.
pub struct SplitAssetsDialog {
    pub form: NativeForm,
    pub lang: Lang,
    /// Set when `$BTEXIT` / Esc / `WM_CLOSE` closed the dialog.
    done: bool,
    app_dir: PathBuf,
    source: LocalSource,
    templates_xml: PathBuf,
    dictionary: Option<GameTextDictionary>,
    resources: Resources,
    owner: Option<HWND>,
    editor_rect: Option<(i32, i32, i32, i32)>,
    window: crate::form::WindowSpec,
    folder_picker: Option<Box<dyn FolderPicker>>,
    confirm_show_target: Option<SplitConfirmFn>,
    shell_open: Option<SplitShellOpenFn>,
    notify: Option<SplitNotifyFn>,
    show_progress: bool,
    progress_hook: Option<SplitProgressHook>,
    progress_overlay_error: Option<String>,
    last_templates: Option<ExportTemplatesReport>,
    last_split: Option<SplitAssetsReport>,
    last_error: Option<String>,
    last_notice: Option<SplitNotice>,
    notices: Vec<SplitNotice>,
    last_progress: Option<SplitProgress>,
    progress: Vec<SplitProgress>,
    busy: bool,
    help_panel: Option<HtmlPanel>,
    last_help_command: Option<HtmlCommand>,
    /// `DESATURATEGUI_ON/OFF` guard (68581/68685), created only by the
    /// blocking [`open_split_assets`] helper.
    desaturation: Option<ModalDesaturation>,
}

impl SplitAssetsDialog {
    /// Create the dialog (`CREATESPLITASSETSGUI` 68571-68644) hidden, fill the
    /// `$ITARGETDIR` input (`@DesktopDir`), then show it.
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: SplitOptions,
    ) -> Result<Self, String> {
        let table = form_spec();
        let app_dir = options
            .app_dir
            .unwrap_or_else(|| default_app_dir(resources));
        let source = options.source.unwrap_or_else(|| {
            derive_split_source(&app_dir, lang, options.texts_language.as_deref())
        });
        let templates_xml = options
            .templates_xml
            .unwrap_or_else(|| source.templates.clone());
        let dictionary = options.dictionary.or_else(|| {
            source
                .texts
                .as_ref()
                .and_then(|path| GameTextDictionary::from_game_texts_xml(path).ok())
        });
        let target = options.target_dir.unwrap_or_else(desktop_dir);
        let owner = if parent.is_null() { None } else { Some(parent) };
        let (position, owner_offset) = placement(
            owner,
            options.editor_rect,
            SPLIT_WINDOW_WIDTH,
            SPLIT_WINDOW_HEIGHT,
        );
        let window = table.window;
        let form = NativeForm::create(
            &window,
            split_controls(),
            &[],
            resources,
            lang,
            CreateOptions {
                position,
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset,
            },
        )?;
        form.set_text("$ITARGETDIR", &target.to_string_lossy());
        form.show();
        Ok(Self {
            form,
            lang,
            done: false,
            app_dir,
            source,
            templates_xml,
            dictionary,
            resources: resources.clone(),
            owner,
            editor_rect: options.editor_rect,
            window,
            folder_picker: options.folder_picker,
            confirm_show_target: options.confirm_show_target,
            shell_open: options.shell_open,
            notify: options.notify,
            show_progress: options.progress_overlay,
            progress_hook: options.progress_hook,
            progress_overlay_error: None,
            last_templates: None,
            last_split: None,
            last_error: None,
            last_notice: None,
            notices: Vec::new(),
            last_progress: None,
            progress: Vec::new(),
            busy: false,
            help_panel: None,
            last_help_command: None,
            desaturation: None,
        })
    }

    fn is_dialog_window(&self, window: isize) -> bool {
        if window == 0 {
            return false;
        }
        if window == self.form.hwnd as isize {
            return true;
        }
        let hwnd = window as HWND;
        unsafe { IsWindow(hwnd) != 0 && IsChild(self.form.hwnd, hwnd) != 0 }
    }

    /// Route events for the in-process help panel (`$BTHELPSPLIT` →
    /// `INFOBOX("#splitter")` → F49 [`HtmlPanel`]), mirroring `CHECKHTML($NMSG)`
    /// in the source loop (68647): panel button clicks/close go through
    /// `HtmlPanel::handle_event`; `Website` opens the URL like `SHOWVIDEO`;
    /// panel Close / `WM_CLOSE` destroy the panel; `Esc` while the panel is
    /// visible closes the panel and is consumed. Returns `true` when the event
    /// was consumed by the panel (the dialog stays open).
    fn dispatch_help(&mut self, event: UiEvent) -> bool {
        let Some(panel) = self.help_panel.as_mut() else {
            return false;
        };
        let panel_hwnd = panel.hwnd() as isize;
        let belongs = matches!(
            event,
            UiEvent::Command { window, .. }
                | UiEvent::Close { window }
                | UiEvent::Destroyed { window }
                if window == panel_hwnd
        );
        if belongs {
            let command = panel.handle_event(event);
            let website = matches!(command, Some(HtmlCommand::Website));
            let hide = matches!(command, Some(HtmlCommand::Hide))
                || matches!(event, UiEvent::Destroyed { .. });
            if website {
                let _ = panel.open_website();
            }
            if let Some(command) = command {
                self.last_help_command = Some(command);
            }
            if hide && let Some(panel) = self.help_panel.take() {
                panel.close();
            }
            return true;
        }
        if panel.is_visible() && matches!(event, UiEvent::Key { vk, .. } if vk == 0x1B) {
            if let Some(panel) = self.help_panel.take() {
                panel.close();
            }
            self.last_help_command = Some(HtmlCommand::Hide);
            return true;
        }
        false
    }

    fn close_help_panel(&mut self) {
        if let Some(panel) = self.help_panel.take() {
            panel.close();
        }
    }

    /// Process one UI event directed at the dialog or its help panel. Returns
    /// `true` when the dialog finished (`$BTEXIT`, Esc, `WM_CLOSE`, destroyed).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.dispatch_help(event) {
            return false;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.finish();
                true
            }
            UiEvent::Destroyed { window } if window == hwnd => {
                self.close_help_panel();
                self.done = true;
                true
            }
            UiEvent::Key { vk, window, .. }
                if self.form.is_visible() && self.is_dialog_window(window) =>
            {
                match vk {
                    // Esc = $BTEXIT (68684-68687).
                    0x1B => {
                        self.finish();
                        true
                    }
                    // Enter activates the focused child button (if any).
                    0x0D => {
                        let focused = unsafe { GetFocus() };
                        if focused.is_null() {
                            return false;
                        }
                        let Some(var) = self.form.var_by_hwnd(focused) else {
                            return false;
                        };
                        if var.is_empty() {
                            return false;
                        }
                        let Some(id) = self.form.control_id_for_var(var) else {
                            return false;
                        };
                        if self.form.kind_by_control_id(id) != Some(Kind::Button) {
                            return false;
                        }
                        self.run_command(var)
                    }
                    _ => false,
                }
            }
            UiEvent::Command { window, id, .. } if window == hwnd && self.form.is_visible() => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                self.run_command(var)
            }
            _ => false,
        }
    }

    fn run_command(&mut self, var: &str) -> bool {
        match var {
            "$BTSTANDARD" => {
                self.click_standard();
                false
            }
            "$BTLISTTEMPLATES" => {
                self.click_list_templates();
                false
            }
            "$BTTARGETDIR" => {
                self.click_target_dir();
                false
            }
            "$BTHELPSPLIT" => {
                self.click_help();
                false
            }
            "$BTEXTRACTTEMPLATES" => {
                self.click_extract_templates();
                false
            }
            "$BTCREATESPLITS" => {
                self.click_extract_assets();
                false
            }
            "$BTEXIT" => {
                self.finish();
                true
            }
            _ => false,
        }
    }

    fn finish(&mut self) {
        self.done = true;
        self.close_help_panel();
        if self.form.is_alive() {
            self.form.hide();
        }
    }

    fn current_target(&self) -> PathBuf {
        PathBuf::from(self.form.text("$ITARGETDIR").trim())
    }

    fn push_progress(&mut self, title: String, detail: String) {
        let entry = SplitProgress { title, detail };
        self.last_progress = Some(entry.clone());
        self.progress.push(entry);
    }

    fn notify_progress(&mut self, overlay: &ProgressOverlay, stage: SplitProgressStage) {
        if let Some(hook) = self.progress_hook.as_mut() {
            hook(overlay, stage);
        }
    }

    /// Create and show the F38 `ProgressOverlay` (`_PROGRESSON`, 63160-63186)
    /// with the splitter dialog as owner/parent. `center_on_dialog` mirrors
    /// `SPLITASSETS`' `WinGetPos($PARENT)` centring (68708); otherwise the
    /// source's `-1, -1` default (editor origin, shifted up by 46 px, used by
    /// `$BTEXTRACTTEMPLATES`, 68667) applies. Overlay creation failure is
    /// recorded and never aborts the operation.
    fn open_progress_overlay(
        &mut self,
        main_text: &str,
        sub_text: &str,
        center_on_dialog: bool,
    ) -> Option<ProgressOverlay> {
        if !self.show_progress {
            return None;
        }
        let (overlay_w, overlay_h) = ProgressKind::Main.size();
        let mut options = ProgressOptions::main(main_text, sub_text);
        options.parent = Some(self.form.hwnd);
        if center_on_dialog {
            let mut rect: windows_sys::Win32::Foundation::RECT = unsafe { std::mem::zeroed() };
            unsafe {
                GetWindowRect(self.form.hwnd, &mut rect);
            }
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            options.position = Some((
                rect.left + (width - overlay_w) / 2,
                rect.top + (height - overlay_h) / 2,
            ));
        } else {
            options.editor_origin = self.editor_rect.map(|(x, y, _, _)| (x, y));
        }
        match ProgressOverlay::open(&options, &self.resources) {
            Ok(overlay) => {
                self.notify_progress(&overlay, SplitProgressStage::Opened);
                Some(overlay)
            }
            Err(error) => {
                self.progress_overlay_error = Some(error);
                None
            }
        }
    }

    /// `_PROGRESSSET($PERCENT, $MAINTEXT, $SUBTEXT)` (63217-63236) on the live
    /// overlay, followed by the [`SplitProgressStage::Updated`] hook.
    fn update_progress_overlay(
        &mut self,
        overlay: &mut Option<ProgressOverlay>,
        percent: i32,
        main_text: &str,
        sub_text: &str,
    ) {
        if let Some(overlay) = overlay.as_mut() {
            overlay.set_progress(percent, main_text, sub_text);
            self.notify_progress(overlay, SplitProgressStage::Updated);
        }
    }

    /// `_PROGRESSOFF($PARENT)` (63237-63245): hide the overlay and re-enable
    /// the splitter dialog, then notify [`SplitProgressStage::Closed`] and
    /// destroy the window. Called on success and failure paths.
    fn close_progress_overlay(&mut self, overlay: Option<ProgressOverlay>) {
        let Some(mut overlay) = overlay else {
            return;
        };
        overlay.close();
        self.notify_progress(&overlay, SplitProgressStage::Closed);
        drop(overlay);
    }

    fn show_notice(&mut self, kind: NoticeKind, text: impl Into<String>) {
        let notice = SplitNotice {
            kind,
            text: text.into(),
        };
        self.last_notice = Some(notice.clone());
        self.notices.push(notice.clone());
        match &self.notify {
            Some(notify) => notify(&notice),
            None => {
                let flags = match kind {
                    NoticeKind::Error => 0x10,                      // MB_ICONERROR
                    NoticeKind::Info | NoticeKind::Success => 0x40, // MB_ICONINFORMATION
                };
                message_box(self.form.hwnd, &notice.text, APP_TITLE, flags);
            }
        }
    }

    fn open_path(&self, path: &Path) {
        match &self.shell_open {
            Some(open) => open(path),
            None => {
                let verb = wide("open");
                let target = wide(&path.to_string_lossy());
                unsafe {
                    ShellExecuteW(
                        self.form.hwnd,
                        verb.as_ptr(),
                        target.as_ptr(),
                        std::ptr::null(),
                        std::ptr::null(),
                        1,
                    );
                }
            }
        }
    }

    fn click_standard(&mut self) {
        match restore_standard_template_filter(&self.app_dir) {
            Ok(_) => self.show_notice(NoticeKind::Success, translate(self.lang, "Success.")),
            Err(_) => self.show_notice(
                NoticeKind::Error,
                translate(self.lang, "Error restoring backup."),
            ),
        }
    }

    fn click_list_templates(&mut self) {
        let path = split_template_filter_path(&self.app_dir);
        if !path.is_file() {
            self.show_notice(
                NoticeKind::Error,
                format!("Template filter file not found: {}", path.display()),
            );
            return;
        }
        self.open_path(&path);
    }

    fn click_target_dir(&mut self) {
        let title = translate(self.lang, "Select output folder");
        let initial = self.current_target();
        let chosen = match &self.folder_picker {
            Some(picker) => picker.choose(self.form.hwnd, &title, &initial),
            None => NativeFolderPicker.choose(self.form.hwnd, &title, &initial),
        };
        if let Some(folder) = chosen
            && folder.is_dir()
        {
            // If FileExists($SFOLDER) Then GUICtrlSetData($ITARGETDIR, $SFOLDER) (68659-68660).
            self.form.set_text("$ITARGETDIR", &folder.to_string_lossy());
        }
    }

    fn click_help(&mut self) {
        // $BTHELPSPLIT → INFOBOX("#splitter") (68662-68663, 68268-68274):
        // in-process F49 HtmlPanel instead of handing the help URL to the
        // default browser. A missing help file (both language and `ger`
        // fallback) is reported honestly and no panel is opened.
        if help_file_path(&self.resources, self.lang).is_none() {
            self.last_help_command = None;
            self.show_notice(
                NoticeKind::Error,
                "Help page not found (html/<lang>/modtool.htm).".to_owned(),
            );
            return;
        }
        if self.help_panel.is_none() {
            let options = HtmlPanelOptions {
                lang: self.lang,
                editor_origin: self.editor_rect.map(|(x, y, _, _)| (x, y)),
                ..HtmlPanelOptions::default()
            };
            match HtmlPanel::open(options, &self.resources) {
                Ok(panel) => self.help_panel = Some(panel),
                Err(error) => {
                    self.last_help_command = None;
                    self.show_notice(
                        NoticeKind::Error,
                        format!("Could not open the help viewer (INFOBOX): {error}"),
                    );
                    return;
                }
            }
        }
        if let Some(panel) = self.help_panel.as_mut() {
            let command = panel.info_box(HELP_ANCHOR);
            self.last_help_command = Some(command);
        }
    }

    fn maybe_show_target_folder(&mut self, folder: &Path) {
        let confirmed = match &self.confirm_show_target {
            Some(confirm) => confirm(folder),
            None => {
                let text = translate(self.lang, "Show target folder?");
                message_box(self.form.hwnd, &text, APP_TITLE, 0x24) == 6
            }
        };
        if confirmed {
            self.open_path(folder);
        }
    }

    /// `$BTEXTRACTTEMPLATES` (68664-68674): `_PROGRESSON("Extracting...",
    /// "Reading templates.xml...")` → `EXPORTTEMPLATES($FOLDER)` →
    /// `_PROGRESSOFF` → "Success." → "Show target folder?".
    fn click_extract_templates(&mut self) {
        let folder = self.current_target();
        if !folder.is_dir() {
            self.show_notice(
                NoticeKind::Error,
                translate(self.lang, "Invalid output folder."),
            );
            return;
        }
        let title = translate(self.lang, "Extracting...");
        let detail = translate(self.lang, "Reading templates.xml...");
        self.push_progress(title.clone(), detail.clone());
        // _PROGRESSON("Extracting...", "Reading templates.xml...", -1, -1,
        // $SPLITASSETSGUI) (68667).
        let overlay = self.open_progress_overlay(&title, &detail, false);
        self.busy = true;
        let outcome = {
            let options = ExportTemplatesOptions {
                templates_xml: self.templates_xml.clone(),
                target_dir: folder,
                dictionary: self.dictionary.as_ref(),
            };
            export_templates(&options)
        };
        self.busy = false;
        // _PROGRESSOFF($SPLITASSETSGUI) (68669), also on failure.
        self.close_progress_overlay(overlay);
        match outcome {
            Ok(report) => {
                let templates_dir = report.templates_dir.clone();
                self.last_templates = Some(report);
                self.last_error = None;
                self.show_notice(NoticeKind::Success, translate(self.lang, "Success."));
                self.maybe_show_target_folder(&templates_dir);
            }
            Err(error) => {
                // Fixed defect: the source ignored the EXPORTTEMPLATES result
                // and reported "Success." even when templates.xml was missing.
                let text = format!("{}: {error}", translate(self.lang, "Extracting..."));
                self.last_error = Some(error.to_string());
                self.show_notice(NoticeKind::Error, text);
            }
        }
    }

    /// `$BTCREATESPLITS` (68675-68683): `SPLITASSETS($FOLDER,
    /// _ISCHECKED($CSUBFOLDERS), _ISCHECKED($CFIXBASE),
    /// _ISCHECKED($CTRANSLATE))` → "Success." → "Show target folder?".
    fn click_extract_assets(&mut self) {
        let folder = self.current_target();
        if !folder.is_dir() {
            self.show_notice(
                NoticeKind::Error,
                translate(self.lang, "Invalid output folder."),
            );
            return;
        }
        if !self.source.assets.is_file() {
            // The source called RDAEXTRACTFILE() on open (68577-68579); the
            // port never runs external RDA tools and reports the missing input.
            let text = format!(
                "Source file missing: {} (RDA extraction RDAEXTRACTFILE is not ported; prepare source_xml/assets.xml, templates.xml, properties.xml and texts_<language>.xml with the CLI extract-latest first)",
                self.source.assets.display()
            );
            self.last_error = Some(text.clone());
            self.show_notice(NoticeKind::Error, text);
            return;
        }
        let mut options =
            SplitAssetsOptions::new(self.app_dir.clone(), folder, self.source.clone());
        options.subfolders = self.form.is_checked("$CSUBFOLDERS");
        options.fixes = self.form.is_checked("$CFIXBASE");
        options.comments = self.form.is_checked("$CTRANSLATE");
        options.replace_output = true;
        // SPLITASSETS progress phases (68695-68742):
        // $TEXT1/$S_TEXT1 = Extracting XML data... / Reading assets.xml...
        // $TEXT2/$S_TEXT2 = Formatting XML data... / " "
        // $TEXT3/$S_TEXT3 = Completing inheritances... / " "
        let phases: [(i32, String, String); 3] = [
            (
                SPLIT_PROGRESS_PERCENTS[SPLIT_PHASE_EXTRACT],
                translate(self.lang, "Extracting XML data..."),
                translate(self.lang, "Reading assets.xml..."),
            ),
            (
                SPLIT_PROGRESS_PERCENTS[SPLIT_PHASE_FORMAT],
                translate(self.lang, "Formatting XML data..."),
                String::new(),
            ),
            (
                SPLIT_PROGRESS_PERCENTS[SPLIT_PHASE_COMPLETE],
                translate(self.lang, "Completing inheritances..."),
                String::new(),
            ),
        ];
        // _PROGRESSON($TEXT1, $S_TEXT1, $POS[0]+($POS[2]-460)/2,
        // $POS[1]+($POS[3]-87)/2, $PARENT) (68708): centred on the splitter
        // dialog (`GETPARENTGUI()` is the active splitter window).
        let mut overlay = self.open_progress_overlay(&phases[0].1, &phases[0].2, true);
        for (percent, title, detail) in phases {
            self.push_progress(title.clone(), detail.clone());
            // AutoIt's $S_TEXT2/$S_TEXT3 are a single space (68700-68701);
            // the log keeps the empty detail while the overlay clears the
            // previous subtext.
            let overlay_sub = if detail.is_empty() {
                " "
            } else {
                detail.as_str()
            };
            // _PROGRESSSET(100 * $Z / $N, $TEXT, $S_TEXT) (68739).
            self.update_progress_overlay(&mut overlay, percent, &title, overlay_sub);
        }
        self.busy = true;
        let outcome = split_assets(&options);
        self.busy = false;
        // _PROGRESSOFF($PARENT) (68742), also on failure.
        self.close_progress_overlay(overlay);
        match outcome {
            Ok(report) => {
                let assets_dir = report.assets_dir.clone();
                self.last_split = Some(report);
                self.last_error = None;
                self.show_notice(NoticeKind::Success, translate(self.lang, "Success."));
                // Fixed defect: the source opened `$FOLDER/Templates` here.
                self.maybe_show_target_folder(&assets_dir);
            }
            Err(error) => {
                let text = format!(
                    "{}: {error}",
                    translate(self.lang, "Extracting XML data...")
                );
                self.last_error = Some(error.to_string());
                self.show_notice(NoticeKind::Error, text);
            }
        }
    }

    /// Rebuild the native form in `lang` (`GUISWITCHLANG`/`RELOADAPP`), keeping
    /// the target folder text and checkbox states.
    pub fn set_language(&mut self, lang: Lang) -> Result<(), String> {
        if lang == self.lang {
            return Ok(());
        }
        // SETLANG destroys $HTMLGUI (52970-52972); the next help click opens a
        // fresh panel in the new language.
        self.close_help_panel();
        self.last_help_command = None;
        let target = self.form.text("$ITARGETDIR");
        let subfolders = self.form.is_checked("$CSUBFOLDERS");
        let translate_comments = self.form.is_checked("$CTRANSLATE");
        let fixbase = self.form.is_checked("$CFIXBASE");
        let visible = self.form.is_visible();
        let (position, owner_offset) = placement(
            self.owner,
            self.editor_rect,
            SPLIT_WINDOW_WIDTH,
            SPLIT_WINDOW_HEIGHT,
        );
        let form = NativeForm::create(
            &self.window,
            split_controls(),
            &[],
            &self.resources,
            lang,
            CreateOptions {
                position,
                owner: self.owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset,
            },
        )?;
        let old_form = std::mem::replace(&mut self.form, form);
        drop(old_form);
        self.lang = lang;
        self.form.set_text("$ITARGETDIR", &target);
        self.form.set_checked("$CSUBFOLDERS", subfolders);
        self.form.set_checked("$CTRANSLATE", translate_comments);
        self.form.set_checked("$CFIXBASE", fixbase);
        if visible {
            self.form.show();
        }
        Ok(())
    }

    /// Toggle between [`Lang::English`] and [`Lang::German`].
    pub fn toggle_language(&mut self) -> Result<(), String> {
        let next = match self.lang {
            Lang::English => Lang::German,
            Lang::German => Lang::English,
        };
        self.set_language(next)
    }

    // ---- getters -------------------------------------------------------

    /// `true` once `$BTEXIT` / Esc / close finished the dialog.
    pub fn is_finished(&self) -> bool {
        self.done
    }

    /// Current `$ITARGETDIR` text (`GUICtrlRead($ITARGETDIR)`).
    pub fn target_dir(&self) -> String {
        self.form.text("$ITARGETDIR")
    }

    /// Update the `$ITARGETDIR` text programmatically.
    pub fn set_target_dir(&mut self, dir: &Path) {
        self.form.set_text("$ITARGETDIR", &dir.to_string_lossy());
    }

    pub fn app_dir(&self) -> &Path {
        &self.app_dir
    }

    pub fn source(&self) -> &LocalSource {
        &self.source
    }

    pub fn templates_xml(&self) -> &Path {
        &self.templates_xml
    }

    /// Window spec used for creation (420x440 F50 table window).
    pub fn window(&self) -> &crate::form::WindowSpec {
        &self.window
    }

    /// Current screen position of the dialog window.
    pub fn window_position(&self) -> (i32, i32) {
        let mut rect: windows_sys::Win32::Foundation::RECT = unsafe { std::mem::zeroed() };
        unsafe {
            GetWindowRect(self.form.hwnd, &mut rect);
        }
        (rect.left, rect.top)
    }

    pub fn templates_report(&self) -> Option<&ExportTemplatesReport> {
        self.last_templates.as_ref()
    }

    pub fn split_report(&self) -> Option<&SplitAssetsReport> {
        self.last_split.as_ref()
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn last_notice(&self) -> Option<&SplitNotice> {
        self.last_notice.as_ref()
    }

    pub fn notices(&self) -> &[SplitNotice] {
        &self.notices
    }

    pub fn progress_log(&self) -> &[SplitProgress] {
        &self.progress
    }

    pub fn last_progress(&self) -> Option<&SplitProgress> {
        self.last_progress.as_ref()
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }

    /// Error from the last attempt to create the F38 progress overlay (`None`
    /// when creation succeeded or the overlay is disabled).
    pub fn progress_overlay_error(&self) -> Option<&str> {
        self.progress_overlay_error.as_deref()
    }

    /// Live in-process F49 help panel created by `$BTHELPSPLIT`
    /// (`INFOBOX("#splitter")`); `None` before the first help click or after
    /// the panel was hidden/closed or the dialog finished.
    pub fn help_panel(&self) -> Option<&HtmlPanel> {
        self.help_panel.as_ref()
    }

    /// Window handle of the in-process help panel, while it exists.
    pub fn help_panel_hwnd(&self) -> Option<HWND> {
        self.help_panel.as_ref().map(HtmlPanel::hwnd)
    }

    /// Whether the help panel currently exists and is visible (`$G_HELP_ON`).
    pub fn is_help_visible(&self) -> bool {
        self.help_panel.as_ref().is_some_and(HtmlPanel::is_visible)
    }

    /// Last [`HtmlCommand`] produced by `INFOBOX("#splitter")`
    /// (`Navigate { tag: "#splitter", .. }`) or forwarded `CHECKHTML` panel
    /// events (`Navigate`, `Back`, `Forward`, `Website`, `Hide`, …).
    pub fn last_help_command(&self) -> Option<&HtmlCommand> {
        self.last_help_command.as_ref()
    }

    /// Active `DESATURATEGUI_ON` guard while the blocking helper runs; `None`
    /// in the non-blocking core.
    pub fn desaturation(&self) -> Option<&ModalDesaturation> {
        self.desaturation.as_ref()
    }

    /// Whether the modal desaturation guard currently holds the parent
    /// disabled/desaturated.
    pub fn desaturation_active(&self) -> bool {
        self.desaturation
            .as_ref()
            .is_some_and(ModalDesaturation::active)
    }

    /// Snapshot of the dialog outcome for [`open_split_assets`].
    pub fn result(&self) -> SplitResult {
        SplitResult {
            target_dir: self.form.text("$ITARGETDIR"),
            templates: self.last_templates.clone(),
            split: self.last_split.clone(),
            notices: self.notices.clone(),
            last_error: self.last_error.clone(),
        }
    }
}

/// Blocking modal Asset Splitter (`CREATESPLITASSETSGUI` 68571-68690).
///
/// Creates the dialog hidden with `owner: Some(parent)` and the source's
/// centred `owner_offset` (or explicit [`SplitOptions::editor_rect`]), disables
/// the parent, pumps messages until the dialog is closed (`$BTEXIT`, Esc,
/// `WM_CLOSE`; a `WM_CLOSE` on the parent cancels and is re-posted), drops the
/// dialog, re-enables and foregrounds the parent and returns the final state.
/// Returns `None` only when the window could not be created.
pub fn open_split_assets(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    mut options: SplitOptions,
) -> Option<SplitResult> {
    let mut hook = options.on_opened.take();
    let mut dialog = match SplitAssetsDialog::open(parent, lang, resources, options) {
        Ok(dialog) => dialog,
        Err(error) => {
            message_box(
                parent,
                &format!("Could not open the Asset Splitter: {error}"),
                APP_TITLE,
                0x30,
            );
            return None;
        }
    };
    let has_parent = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
    if has_parent {
        // DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE) (68581), gated by the
        // INI desaturate_value setting (0 = no-op like 74560).
        dialog.desaturation = Some(ModalDesaturation::on(parent, resources));
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    if let Some(hook) = hook.as_mut() {
        hook(&mut dialog);
    }
    let mut parent_close = false;
    while !dialog.is_finished() {
        if !pump_messages(15) {
            // WM_QUIT was consumed by pump_messages; forward it to the caller.
            unsafe {
                PostQuitMessage(0);
            }
            break;
        }
        for event in drain_events() {
            if has_parent && matches!(event, UiEvent::Close { window } if window == parent as isize)
            {
                parent_close = true;
                dialog.handle_event(UiEvent::Close {
                    window: dialog.form.hwnd as isize,
                });
                break;
            }
            if dialog.handle_event(event) {
                break;
            }
        }
        if !dialog.is_finished() && !dialog.form.is_alive() {
            break;
        }
    }
    let result = dialog.result();
    // DESATURATEGUI_OFF($ISDESAT) (68685) on every exit, then explicit
    // re-enable fallback when the guard is inactive.
    if let Some(desaturation) = dialog.desaturation.take() {
        desaturation.off();
    }
    drop(dialog);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
            if parent_close {
                PostMessageW(parent, WM_CLOSE, 0, 0);
            }
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_follows_source_centring_formulas() {
        // No owner / editor rect: centred over the canonical 1600x692 shell.
        assert_eq!(placement(None, None, 420, 440), (Some((590, 126)), None));
        // Explicit editor rect (100, 50, 1600, 692): $GUIX/$GUIY formulas.
        assert_eq!(
            placement(None, Some((100, 50, 1600, 692)), 420, 440),
            (Some((690, 176)), None)
        );
        // With an owner and no editor rect: canonical owner_offset like QUICKLOAD.
        let owner = 0x1234 as HWND;
        assert_eq!(
            placement(Some(owner), None, 420, 440),
            (None, Some((590, 126)))
        );
    }

    #[test]
    fn source_derivation_prefers_language_then_german_then_none() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path();
        let source = derive_split_source(app, Lang::English, None);
        assert_eq!(source.assets, app.join("source_xml/assets.xml"));
        assert_eq!(source.templates, app.join("source_xml/templates.xml"));
        assert_eq!(source.properties, app.join("source_xml/properties.xml"));
        assert_eq!(source.texts, None);

        let root = app.join("source_xml");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("texts_german.xml"), "<TextExport/>").unwrap();
        let source = derive_split_source(app, Lang::English, None);
        assert_eq!(source.texts, Some(root.join("texts_german.xml")));

        std::fs::write(root.join("texts_english.xml"), "<TextExport/>").unwrap();
        let source = derive_split_source(app, Lang::English, None);
        assert_eq!(source.texts, Some(root.join("texts_english.xml")));
        assert_eq!(
            derive_split_source(app, Lang::German, None).texts,
            Some(root.join("texts_german.xml"))
        );
    }

    #[test]
    fn f50_table_is_the_source_shape() {
        let spec = form_spec();
        assert_eq!(spec.id, "F50");
        assert_eq!(spec.function, "CREATESPLITASSETSGUI");
        assert_eq!(spec.inventory_total, 23);
        assert_eq!(spec.controls.len(), 23);
        assert!(spec.skipped.is_empty());
        assert_eq!(spec.window.width, SPLIT_WINDOW_WIDTH);
        assert_eq!(spec.window.height, SPLIT_WINDOW_HEIGHT);
        assert_eq!(spec.window.source_line, 68583);
    }
}
