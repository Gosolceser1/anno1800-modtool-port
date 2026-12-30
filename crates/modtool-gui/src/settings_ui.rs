//! Native Win32 configuration / start-options / first-run dialogs.
//!
//! Direct port of the AutoIt settings forms of ModTool 5.5
//! (`_research/autoit/AssetEditor.decoded.au3`):
//!
//! | Form | AutoIt function | Lines | Rust |
//! |---|---|---|---|
//! | F44 | `CREATEABOUTGUI` | 65472–65743 | [`AboutDialog`], [`open_about`], [`AboutOptions`], [`AboutOutcome`] |
//! | F43 | `CREATEGLOBALGUI` | 65044–65471 | [`GlobalSettingsDialog`], [`open_global_settings`], [`GlobalDialogParams`], [`GlobalOutcome`] |
//! | F16 | `INILOAD` first-run dialog | 55108–55397 (dialog 55258–55388) | [`IniLoadDialog`], [`open_ini_load`], [`IniLoadOptions`], [`IniLoadOutcome`] |
//! | — | `INILOAD` prologue | 55109–55257 | [`startup_config`] |
//! | — | `INISAVE` | 55055–55107 | [`ini_save`] |
//! | — | `SHOWFIRSTRUN` | 54998–55007 | [`welcome_if_due`] |
//! | — | `LANGVALID` | 55008–55054 | [`IniLoadDialog::validate_first_run`] (backend `lang_valid_first_run` / `validate_base_guid_input`) |
//! | — | `SELECTANNOPATH` | 64903–64914 | [`IniLoadDialog::apply_anno_path_choice`] + native folder picker |
//! | F43 helpers | `UPDATEGLOBALLV` 64923–64935, `RESETGLOBAL` 64936–64956, `UPDATEGLOBAL` 64957–65027, `UPDATEMAINTENANCE` 65028–65043 | | backend `modtool_features::settings` (`GlobalSwitchState`, `load_global_start`, `update_global_lv`, `update_maintenance`) |
//! | F44 helpers | `RELOADAPP` 65744–65749 | | `execute_maintenance` + `restart_requested` outcome + [`take_restart_request`] (the caller re-execs the engine) |
//! | F44 `UNDERSCOREMODS` | 47997–48002 / 65669–65675 | | [`AboutDialog::execute_underscore_mods`] → backend [`execute_underscore_mods`] |
//! | F44 `RELEASEUNUSEDGUIDS` | 47921–47996 / 65643–65644 | | [`AboutDialog::release_unused_guids`] → backend [`execute_release_unused_guids`] |
//! | `CREATETEMPMENU` / `UPDATEBUILDMENUS` / `UPDATEMENUPREVIEW` | 67457–67471 / 74393–74476 / 67215–67414 | | [`create_temp_menu`] (re-exported backend; closes the `_STARTUP` 43079 action) |
//! | chrome | `CREATEFRAME` / `CREATEWINDOW` | 67713–67720 | generated form tables (`form_data_extra::form("F44"|"F43"|"F16")`) |
//!
//! Every control is a real Win32 window created by [`crate::native::NativeForm`]
//! from the generated inventory tables; nothing is custom drawn. The three
//! dialogs keep the AutoIt window geometry (F44 720×750, F43 640×460,
//! F16 940×348), `$WS_POPUP` + `$WS_EX_LAYERED` (F43 additionally keeps the
//! legacy `$WS_TABSTOP` ex-style bit 0x0001_0000 = `WS_EX_CONTROLPARENT`), the
//! magenta colour key and `$COL_BACKCOLOR` background.
//!
//! # Public API
//!
//! * Blocking modal helpers (disable the owner, pump messages, re-enable the
//!   owner, return the outcome): [`open_about`], [`open_global_settings`],
//!   [`open_ini_load`]. Each takes an options struct with a `new(..)`
//!   constructor and optional hooks; `auto_close_ms` is a test/evidence helper
//!   modelled after `LaunchOptions::auto_close_ms`.
//! * Non-blocking cores for tests/embedding and for wiring external pickers:
//!   [`AboutDialog`], [`GlobalSettingsDialog`], [`IniLoadDialog`] with
//!   `open(..)`, `handle_event(UiEvent)` and request queues
//!   ([`AboutRequest`], [`GlobalRequest`], [`IniLoadRequest`]).
//! * `app_dir` is the writable `@ScriptDir` equivalent (`AssetEditor.ini`,
//!   `Temp`, `EditorFiles`, `modgraphics`, `source_xml`). Never pass the
//!   read-only `ModTool_5.5/ModTool` distribution tree; use
//!   [`settings_app_root`] for a safe default. Help pages resolve against
//!   `app_dir\html` first and fall back to `resources.modtool_dir\html`.
//! * All configuration persistence goes through `modtool_features::settings`
//!   (`Settings::load`, `Settings::save`, `execute_maintenance`,
//!   `GlobalSwitchState::write_mod`, `FirstRunSetup::apply`, ...).
//!
//! # Deviations / fixed legacy defects
//!
//! 1. **F16 generation gaps patched at creation** ([`ini_load_specs`]): the
//!    generated F16 table dropped the creation-time properties that sit inside
//!    the `If $FILE = -1 Or ISPRESSED(11)` block. The port restores the
//!    AutoIt creation state: `$LBTOP` (yellow, transparent, 20 pt Bookman
//!    bold), Bookman fonts for the 12 pt default block (`GUISetFont(12,
//!    $FW_NORMAL, 0, $G_LVFONT)`, 55273), `$LBMODELTITLE1` 20/800,
//!    `$LBMODELTITLE2` 12/200, `$RB0..$RB5` 10/200, the green `$BTSTART_LANG`
//!    background (`GUICtrlSetBkColor(..., $COL_GREEN)` 55283) and the initial
//!    flag bitmaps `bt_ger_big_sel.jpg` / `bt_eng_big.jpg` (55311–55312).
//! 2. **F16 `$LBTOP` variable**: the source label at 55266 has no assignment
//!    even though `GUICtrlSetData($LBTOP, ...)` updates it in `$BTGER`/
//!    `$BTENG` (55355/55372). The patched spec names it `$LBTOP`.
//! 3. **F16 creation language**: the original always opens with hard-coded
//!    German captions/flags; the port initialises captions and flags from the
//!    loaded UI language (German stays identical to the source; English or any
//!    other configured language starts with the English captions until the
//!    language buttons are used). The configured language itself is not
//!    changed until `$BTGER`/`$BTENG` is clicked.
//! 4. **F16 `$BTSTART_LANG` enable state**: the original enabled Start
//!    unconditionally after a successful folder pick (55326) and never
//!    re-checked the base GUID; the port recomputes both fields
//!    (`LANGVALID`, 55008–55036) so Start reflects the actual validity.
//!    `LANGVALID` is triggered by every `EN_CHANGE` in the dialog
//!    (`LANGWATCHDOG`, 45364–45368), like the source.
//! 5. **F16 invalid folder selection**: `SELECTANNOPATH` returns 0 and the
//!    original clears the edit field (55328–55331) while `$GGANNOPATH` keeps
//!    the old value; the port mirrors the field/colour change through the
//!    shared validation (the effective path becomes empty until a valid folder
//!    is chosen, which is what the original's next `LANGVALID` would read).
//! 6. **F16 `$BTEXIT`**: the original calls `Exit` (terminates the process,
//!    55321). The port closes the dialog and returns
//!    [`IniLoadOutcome::Exit`]; the caller decides whether to exit.
//! 7. **F16 Start save failure**: `INISAVE` ignored `FileOpen` errors; the
//!    port reports the error as an honest notice and keeps the dialog open.
//! 8. **F44 combo height**: AutoIt's `GUICtrlCreateCombo(..., 200, 24)`
//!    automatically reserves dropdown space; the native combo is enlarged by
//!    the user-list height so the dropdown is usable.
//! 9. **F44 initial state**: checkbox states, combo contents, base GUID
//!    validation colour/Close-enabled state and the editor-name label are
//!    bound from the loaded [`Settings`] at creation (source 65497–65611,
//!    65514–65522, 65541–65543). The dynamic editor label/tooltip slot is
//!    patched as `$LBEDITOR` so `$BTCHOOSEEDITOR` updates both.
//! 10. **F44 GUID spinner**: uses `Settings::adjust_base_guid`, clamping to
//!     `1400000000..=2100000000` (the backend fixes the legacy cap at
//!     `HIGHEST - 1000` that could move down, 65655) and re-runs validation.
//! 11. **F44 `$IUSER`**: selecting a user calls `Settings::select_user`
//!     (known user → stored GUID, unknown user → mapped to current GUID);
//!     the base GUID input and validation follow immediately. Closing commits
//!     with `Settings::update_current_user` (reconciles stale mappings).
//! 12. **F44 intro toggle**: `set_intro` only persists `intro` when the copy /
//!     removal succeeded; on error the checkbox is reverted and an honest
//!     notice is recorded (the original set `$G_INTRO` first and called
//!     `INSTALLINTRO`/`UNINSTALLINTRO` silently, 65677–65684).
//! 13. **F44 `$CMODTOOLFIRST`**: the flag is persisted and the folder
//!     renaming (`UNDERSCOREMODS`, 65669–65675) runs synchronously like the
//!     source through [`AboutDialog::execute_underscore_mods`] →
//!     [`execute_underscore_mods`] (`modmanager::underscore_mods` over
//!     `<game>\mods` and `<app>\new_mods`). The report is recorded in
//!     [`AboutDialog::underscore`] / [`AboutOutcome::underscore`]; failures
//!     are shown as honest notices. The source is silent on success.
//! 14. **F44 `$BTRELEASEGUIDS`**: `RELEASEUNUSEDGUIDS(2)` (65643–65644) runs
//!     through [`AboutDialog::release_unused_guids`] →
//!     [`execute_release_unused_guids`] (GUID-manager rescan + atomic rewrite
//!     of `<app>\Temp\guids.cache`) and shows the source notice
//!     `"<n> GUIDs released."` (translated by `GUID_RELEASED_SUFFIX` unless
//!     the optional `release_guids` override hook replaces the backend). The
//!     result is recorded in [`AboutDialog::released_guids`] /
//!     [`AboutOutcome::released_guids`].
//! 15. **F44 maintenance/restart**: `$BTPURGECACHE`, `$BTPURGECACHE2` and
//!     `$BTREEXTRACT` ask for YES/NO confirmation, run
//!     `execute_maintenance(app_dir, ..)` and end the dialog with
//!     `restart_requested = true` (`RELOADAPP` writes INISAVE, deletes
//!     `Temp\app_running` and restarts the exe; [`take_restart_request`]
//!     performs the backend `prepare_restart` so the caller only re-execs the
//!     Rust engine, never the legacy exe). The transient
//!     `SHOWINFOMSG("Cleaning up...")` / `STATUS` overlays are not ported (no
//!     overlay form yet).
//! 16. **F44 persistence**: the original keeps changes in AutoIt globals and
//!     writes `AssetEditor.ini` on `EXITAPP`/`RELOADAPP`; [`open_about`] saves
//!     the returned configuration on close (`save_on_close`, default true).
//!     The parent editor's `$MAINFACTORYCHECK` enable state (65685–65692) is
//!     applied by the caller from `outcome.main_factory_check_enabled()`.
//! 17. **F44 `$BTWEBSITE` / `$BTHELPABOUT`**: the website stays the documented
//!     external `ShellExecuteW` URL call; the help button (`INFOBOX("#settings")`,
//!     65661–65662) opens the in-process native F49 `HtmlPanel`
//!     (`html_ui::show_info_box`) owned by the dialog, with honest notices
//!     when the HTML file is missing (no browser fallback). `open_help_target`
//!     remains a legacy external-browser helper for non-dialog callers
//!     (`menu_ui`), keeping `HelpTarget`/`help_target` pure APIs intact.
//!     `DESATURATEGUI_ON/OFF` dimming of the parent is a separate overlay and
//!     is not applied.
//! 18. **F43 initial load**: `RESETGLOBAL` + `UPDATEGLOBAL` are performed by
//!     `load_global_start(game_dir, modtool_first)` (also reads `0Global`'s
//!     `MaxGoodTransferAmount`); the default ship rows are populated with
//!     `TEXTFORID` names from the supplied [`GameTexts`].
//! 19. **F43 cargo editor**: single click on a fleet row (`NM_CLICK` →
//!     `$IDDBLCLK = 2`, 65249–65282) clears and disables the eight cargo
//!     slots, enables `ItemContainer\SlotCount` slots (clamped to 8) and loads
//!     the row's cargo pairs. `$BTRESET` now clears the cargo slots and
//!     disables them (the backend-fixed stale-slot defect, deviation 17 in
//!     `settings.rs`), and an empty fleet list clears/disables the slots.
//! 20. **F43 pickers**: `$BTADDSHIP` (`QUICKLOAD #_sShips`), `$CARGOSLOTS`
//!     (`QUICKLOAD` product/item lists) and `$CARGOAMOUNTS` (`GETUSERVALUE`)
//!     emit [`GlobalRequest`]s; the non-blocking core exposes
//!     [`GlobalSettingsDialog::add_ship`],
//!     [`GlobalSettingsDialog::apply_cargo_pick`] and
//!     [`GlobalSettingsDialog::set_cargo_amount`] for the caller's picker
//!     wiring. The standalone blocking wrapper shows honest notices
//!     ([`global_request_notice`]). There is no icon cache in the port, so
//!     cargo buttons keep `bt_empty_default.bmp`.
//! 21. **F43 item vs. product**: the original used
//!     `EDITORFROMTEMPLATE(MODGETTEMPLATE($ID)) = $APPMODE_ITEM`; the port
//!     classifies an asset as item when its `EditorFiles\_tAll` XML contains
//!     `Values/Item/MaxStackSize` (the same lookup as
//!     `TAllAssets::item_max_stack_size`), otherwise as product (`MAXSLOT`).
//!     Cargo amounts are sanitised (non-numeric/negative rejected, positive
//!     values clamped to the item stack size or `MAXSLOT`); `0` clears the
//!     amount like the original's `Int($AMOUNT) <> 0` check in
//!     `UPDATEGLOBALLV`.
//! 22. **F43 `$BTPATH` equivalent**: right-click on a cargo slot clears it
//!     (`ContextMenu` event with the slot as target); standard Win32 buttons
//!     do not always forward `WM_CONTEXTMENU` to the owner, so the core method
//!     [`GlobalSettingsDialog::clear_cargo_slot`] stays available to callers.
//! 23. **F43 save**: `$BTSAVE` validates the three fund fields (invalid →
//!     0 with a notice), rebuilds a typed [`GlobalSwitchState`] from the live
//!     controls (ListView rows are the source of truth for fleets, like
//!     65426–65462) and writes the mod with `write_mod` (atomic, beautified
//!     `<ModOps>` XML, duplicate cargo merged, clear fleets persisted). The
//!     `"Saving..."` / `"Success."` status strings are recorded in
//!     `last_status`; the transient `SHOWINFOMSG` overlay is not ported.
//! 24. **F43 `$BTHELPGLOBAL`**: created at 65059 but never handled in the
//!     source; the port opens the local help at `#startoptions`
//!     (`GLOBAL_HELP_ANCHOR`) in the in-process native F49 `HtmlPanel`
//!     (`html_ui::show_info_box`), with an honest notice when missing.
//! 25. **F43 reset confirmation**: `$BTRESET` emits
//!     [`GlobalRequest::ConfirmReset`]; the blocking wrapper asks YES/NO
//!     (`Are you sure?`) and calls
//!     [`GlobalSettingsDialog::confirm_reset`].
//! 26. **Esc closes** all three dialogs (standard Win32 convenience; the
//!     frameless AutoIt popups ignored it). Enter activates the F16 `Start`
//!     default button (`$BS_DEFPUSHBUTTON`) when enabled.
//! 27. **Missing resource**: `bt_clone_d.bmp` (disabled clone icon) is not in
//!     the shipped `res/` folder; the enabled clone bitmap stays visible when
//!     the button is disabled (the button is still disabled).
//! 28. **`$BTGER`/`$BTENG` image reload**: flag bitmaps are loaded through
//!     `NativeForm::set_image` from `res/`, no GDI+ PNG/BMP conversion.
//! 29. **Registry**: `Win32Registry` reads the exact key/value
//!     `HKLM\Software\WOW6432Node\Ubisoft\Anno 1800\InstallDir`
//!     (`ANNO_REGISTRY_KEY`/`ANNO_REGISTRY_VALUE`, 55274) via `advapi32`
//!     (`RegOpenKeyExW`/`RegQueryValueExW`; the crate does not enable the
//!     windows-sys registry feature). `MODTOOL_GAME_PATH` still wins.
//!
//! # Host outcome API / `RELOADAPP` hook (`app::run`, editors)
//!
//! [`open_about`] returns [`AboutOutcome`] with every F44 effect surfaced
//! instead of swallowed:
//!
//! * `restart_requested` / [`AboutOutcome::needs_restart`],
//!   `maintenance: Option<MaintenanceOutcome>` (action, removed paths/cache
//!   files, `models` flag, `needs_restart`) and `close_reason:
//!   AboutClose::Restart` when `$BTPURGECACHE`, `$BTPURGECACHE2` or
//!   `$BTREEXTRACT` ran;
//! * `underscore: Option<UnderscoreModsOutcome>` plus
//!   `settings.modtool_first` for `$CMODTOOLFIRST` → `UNDERSCOREMODS`;
//! * `released_guids: Option<ReleaseUnusedGuidsOutcome>` for
//!   `$BTRELEASEGUIDS` → `RELEASEUNUSEDGUIDS(2)`;
//! * `settings` (final configuration), `saved: Option<SaveOutcome>` (result
//!   of `INISAVE` on close; `None` when `save_on_close` is false),
//!   `notices` (every notice shown), `handled_requests` (every
//!   [`AboutRequest`] processed by the modal loop, in order) and `requests`
//!   (unconsumed requests for custom modal loops; empty for [`open_about`]).
//!
//! `$CMODTOOLFIRST` is a plain toggle + `UNDERSCOREMODS`; `$CINSTALLINTRO`
//! runs `set_intro` (`install_intro`/`uninstall_intro`) and persists
//! `settings.intro`. The startup-tail hook `apply_intro_setting`
//! (`_STARTUP` 43048–43052) remains owned by the startup orchestrator.
//!
//! **How `app::run` / editors should honor `restart_requested` in-process:**
//!
//! 1. Call [`take_restart_request`] (or
//!    [`AboutOutcome::take_restart_request`]) with the writable `app_dir`.
//!    It runs `modtool_features::settings::prepare_restart` (`INISAVE`,
//!    `FileDelete(Temp\app_running)`, `use_cache` decision) and returns
//!    `Some(AboutRestartRequest { plan, settings })` only when a restart was
//!    requested; `None` means the dialog closed normally. Errors are
//!    reported as an honest notice and the app stays open.
//! 2. If `plan.write_caches` is set, perform the cache write in-process
//!    before leaving the current loop (the original `RELOADAPP` skipped it;
//!    the backend keeps `use_cache` semantics consistent).
//! 3. Tear down the current editor windows / timers and re-enter the editor
//!    loop in the same process with the saved `settings`, re-running the
//!    needed refresh steps (`startup`/cache/caches intact path,
//!    [`create_temp_menu_for_settings`] when the build-menu database must be
//!    refreshed). No `std::process::Command` is used; if a fresh OS process
//!    is ever required, use Win32 `CreateProcessW` on the Rust engine, never
//!    the legacy `AssetEditor.exe`.
//!
//! # F44 audit (AutoIt `CREATEABOUTGUI` 65472–65743)
//!
//! Every button/toggle of F44 has a real handler: `$BTHELPABOUT` (65661–65662,
//! in-process F49 `HtmlPanel`), `$BTCHOOSEEDITOR` (65619–65623), `$BTWEBSITE`
//! (65732–65733), `$BTSETTINGSCLOSE` (65734–65740), `$BTREEXTRACT`
//! (65624–65642), `$BTRELEASEGUIDS` (65643–65644), `$CMODTOOLFIRST`
//! (65669–65675), `$CINSTALLINTRO` (65677–65684), `$BTPURGECACHE`
//! (65717–65723), `$BTPURGECACHE2` (65724–65731) and the remaining toggles
//! (65663–65716). F44 has **no** buttons for `FIXMODTAGS` (43360, zero call
//! sites), `FIXBUILDMENUS` (54502, zero call sites), `RESTOREGLOBALMENUS`
//! (absent from the source) or `CLEANUP` (43318, called from `_STARTUP` 42994
//! and ported in `quicksave::cleanup_editor_files`). `CREATETEMPMENU`
//! (67457–67471) is not a button either: `_STARTUP` calls it at 43079; the
//! backend orchestration is re-exported here as [`create_temp_menu`].
//!
//! # Remaining gaps
//!
//! * `QREFRESHLIST`/`QUICKLOAD` pickers, `GETUSERVALUE` prompt, `YESNO` form,
//!   `SHOWINFOMSG`/`STATUS` overlays, `DESATURATEGUI` are not wired in this
//!   module (requests/hooks/honest notices instead).
//! * **Restart hook adoption**: [`open_about`] returns `restart_requested`
//!   and [`take_restart_request`] provides the `RELOADAPP` backend plan, but
//!   the production editors' `open_about_dialog` / `$BTDONATE` call sites
//!   (`app.rs`, `building_app.rs`, `item_app.rs`, `public_app.rs`,
//!   `research_app.rs`, `vehicle_app.rs`, `worldmap_app.rs`, `menu_ui.rs`)
//!   currently discard the outcome; they must call
//!   [`take_restart_request`] and re-exec the Rust engine when it returns
//!   `Some`.
//! * `CREATETEMPMENU`'s GUI preview painting and its startup call
//!   (`_STARTUP` 43079) remain with the startup/editor owners; the backend
//!   helper [`create_temp_menu`] is ready for them (`startup.rs` currently
//!   lists 43076–43079 as not repeated there).
//! * RDA extraction after first-run Start (`RDAEXTRACTFILE`) and the title
//!   splashes remain in the startup orchestrator; [`IniLoadOutcome::Started`]
//!   carries `texture_quality` and `needs_extraction`.
//! * Item icons in F43 cargo buttons need the icon library (`_ODICTICONS`).

use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

pub use modtool_features::buildmenu::IconTable;
use modtool_features::settings::{
    ABOUT_HELP_ANCHOR, APP_ROOT_ENV, APP_VERSION, AboutToggle, AnnoPathSelection, AppPaths,
    BaseGuidValidation, CargoEntry, FirstRunOutcome, FirstRunSetup, FirstRunValidation, FleetKind,
    FleetList, FleetRow, GLOBAL_CARGO_SLOTS, GLOBAL_HELP_ANCHOR, GLOBAL_REGION_TOGGLES,
    GLOBAL_RESET_CONFIRM, GLOBAL_SAVING_STATUS, GLOBAL_SUCCESS_STATUS, GlobalRegionToggle,
    GlobalSaveOutcome, GlobalSwitchState, HelpAnchor, HelpTarget, MaintenanceAction,
    MaintenanceOutcome, RegistryLookup, RestartPlan, SaveOutcome, Settings, SettingsError,
    SettingsLoad, TAllAssets, TextureQuality, WEBSITE_URL, execute_maintenance, first_run_due,
    help_target, load_global_start, prepare_restart, reset_global, set_intro, should_show_setup,
    show_first_run, update_global_lv, update_maintenance, validate_base_guid_input,
};
pub use modtool_features::settings::{
    GUID_RELEASED_SUFFIX, ReleaseUnusedGuidsOutcome, TempMenuOutcome, UnderscoreModsOutcome,
    create_temp_menu, execute_release_unused_guids, execute_underscore_mods,
    path_in_shipped_distribution,
};
use modtool_features::translation::Language;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::Shell::ShellExecuteW;

use crate::form::{ControlSpec, FontSpec, Kind, Lang, translate};
use crate::form_data_extra;
use crate::messages::Messages;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::resources::Resources;
use crate::texts::GameTexts;

// ---------------------------------------------------------------------------
// Shared constants / small Win32 helpers
// ---------------------------------------------------------------------------

/// `$COL_GREEN` 0xA0F0A0 (valid fields / Start button).
const COL_GREEN: u32 = 10_547_360;
/// `$COL_RED` 0xF0A0A0 (invalid fields).
const COL_RED: u32 = 15_769_760;
/// `$COL_YELLOW` 0xF1BF0C (dialog headings).
const COL_YELLOW: i32 = 15_843_084;
/// `$G_LVFONT` default / Bookman Old Style face name.
const BOOKMAN: &str = "Bookman Old Style";
/// Native message box caption (original used `SHOWINFOMSG` overlays).
const MESSAGE_TITLE: &str = "ModTool";
/// ModTool main window dimensions used for AutoIt's centring formula
/// (`$G_GUI_X + ($G_GUI_W - $GUIW) / 2`, `$G_GUI_W = 1600`, `$G_GUI_H = 692`).
const MAIN_WIDTH: i32 = 1600;
const MAIN_HEIGHT: i32 = 692;

const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const EN_CHANGE: u16 = 0x0300;
const BN_CLICKED: u16 = 0;
const CBN_SELCHANGE: u16 = 1;
const NM_CLICK: i32 = -2;
const LVN_ITEMCHANGING: i32 = -100;
const LVN_ITEMCHANGED: i32 = -101;

fn leak_str(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Top-left position relative to the owner window: the AutoIt formula
/// `$G_GUI_X + ($G_GUI_W - $GUIW) / 2` for a 1600×692 main window.
fn modal_position(width: i32, height: i32) -> (i32, i32) {
    ((MAIN_WIDTH - width) / 2, (MAIN_HEIGHT - height) / 2)
}

/// `GUI_TRANSLATE` / `GT` language conversion for the backend `Language`.
pub fn ui_language(lang: Lang) -> Language {
    lang
}

fn is_item_click(code: u16) -> bool {
    code == BN_CLICKED
}

// ---------------------------------------------------------------------------
// Native helpers: external opener, confirm box, file/folder pickers, registry
// ---------------------------------------------------------------------------

/// `ShellExecuteW("open", target)` (documented external call for the website
/// and the local help page).
fn open_external(target: &str) {
    let operation = wide_utf16("open");
    let file = wide_utf16(target);
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        );
    }
}

fn wide_utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `YESNO("", text)` confirmed through a native `MessageBoxW`.
fn confirm_yes_no(owner: HWND, prompt: &str) -> bool {
    message_box(
        owner,
        prompt,
        MESSAGE_TITLE,
        0x0000_0004 /* MB_YESNO */ | 0x20, /* ICONQUESTION */
    ) == 6 /* IDYES */
}

/// Open a resolved local help target in the system browser (legacy external
/// helper retained for callers outside the F43/F44 dialogs, e.g. `menu_ui`;
/// the settings dialogs use the in-process F49 [`open_help_target_panel`] /
/// [`show_help_target_panel`]). Returns the honest notice when the HTML file
/// is missing.
pub fn open_help_target(target: &HelpTarget) -> Result<(), String> {
    if !target.file.is_file() {
        return Err(format!(
            "Help viewer (INFOBOX): the help file {} is missing; expected html/<lang>/modtool.htm.",
            target.file.display()
        ));
    }
    open_external(&target.uri);
    Ok(())
}

/// Resources with `modtool_dir` pointing at the distribution root of `target`
/// (`<root>/html/<lang>/modtool.htm`), so `html_ui::help_file_path` resolves
/// the same page the `HelpTarget` names.
fn help_resources_for_target(target: &HelpTarget, resources: &Resources) -> Resources {
    let mut help_resources = resources.clone();
    if let Some(root) = target
        .file
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
    {
        help_resources.modtool_dir = Some(root.to_path_buf());
    }
    help_resources
}

fn help_tag_for_target(target: &HelpTarget) -> String {
    if target.tag.is_empty() {
        String::new()
    } else {
        format!("#{}", target.tag)
    }
}

fn show_help_target_panel(
    slot: &mut Option<crate::html_ui::HtmlPanel>,
    target: &HelpTarget,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> Result<(), String> {
    if !target.file.is_file() {
        return Err(format!(
            "Help viewer (INFOBOX): the help file {} is missing; expected html/<lang>/modtool.htm.",
            target.file.display()
        ));
    }
    let help_resources = help_resources_for_target(target, resources);
    let tag = help_tag_for_target(target);
    crate::html_ui::show_info_box(slot, &help_resources, lang, &tag, parent)
}

/// Open a resolved `INFOBOX` help target (`#settings`, `#startoptions`, …) in
/// a new in-process native F49 `HtmlPanel` (F49 `html_ui`). The returned
/// panel is already visible/topmost; the caller owns it and routes `UiEvent`s
/// through `html_ui::dispatch_info_box` (or `HtmlPanel::handle_event`).
pub fn open_help_target_panel(
    target: &HelpTarget,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> Result<crate::html_ui::HtmlPanel, String> {
    if !target.file.is_file() {
        return Err(format!(
            "Help viewer (INFOBOX): the help file {} is missing; expected html/<lang>/modtool.htm.",
            target.file.display()
        ));
    }
    let help_resources = help_resources_for_target(target, resources);
    let tag = help_tag_for_target(target);
    crate::html_ui::open_info_box(&help_resources, lang, &tag, parent)
}

/// Resolve `INFOBOX` help for a dialog: `app_dir\html` if present, otherwise
/// the original distribution under `resources.modtool_dir\html`.
pub fn dialog_help_target(
    app_dir: &Path,
    resources: &Resources,
    lang: Lang,
    anchor: HelpAnchor,
) -> HelpTarget {
    help_target(
        &dialog_help_root(app_dir, resources),
        ui_language(lang),
        anchor,
    )
}

fn dialog_help_root(app_dir: &Path, resources: &Resources) -> PathBuf {
    if app_dir.join("html").is_dir() {
        return app_dir.to_path_buf();
    }
    if let Some(modtool) = &resources.modtool_dir
        && modtool.join("html").is_dir()
    {
        return modtool.clone();
    }
    app_dir.to_path_buf()
}

/// `FileOpenDialog(GUI_TRANSLATE("Choose your text editor"), "", "Executable
/// (*.exe)|(*.cmd)|(*.bat)", 0, $G_EDITOR, ...)` (52396, 65620).
fn pick_editor_file(owner: HWND, lang: Lang, current: &str) -> Option<PathBuf> {
    open_file_dialog(
        owner,
        &translate(lang, "Choose your text editor"),
        "Executables (*.exe)\0*.exe\0(*.cmd)\0*.cmd\0(*.bat)\0*.bat\0\0",
        current,
    )
}

/// Right-click on `$BTFINDER` (52395-52400): choose the program that opens the
/// XML of the current object.
pub(crate) fn choose_text_editor(owner: HWND, lang: Lang, resources: &Resources) {
    let root = settings_app_root(resources);
    let mut settings = match Settings::load(&root) {
        Ok(load) => load.settings,
        Err(error) => return eprintln!("warning: {error}"),
    };
    if let Some(path) = pick_editor_file(owner, lang, &settings.editor)
        && settings.set_editor_if_exists(&path)
        && let Err(error) = settings.save(&root)
    {
        eprintln!("warning: {error}");
    }
}

fn open_file_dialog(owner: HWND, title: &str, filter: &str, initial: &str) -> Option<PathBuf> {
    let mut file = [0u16; 1024];
    for (slot, unit) in file.iter_mut().zip(initial.encode_utf16()) {
        *slot = unit;
    }
    let filter_wide = wide_utf16(filter);
    let title_wide = wide_utf16(title);
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter_wide.as_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrTitle = title_wide.as_ptr();
    ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = file
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(file.len());
    Some(PathBuf::from(String::from_utf16_lossy(&file[..len])))
}

// `SHBrowseForFolderW` / `BROWSEINFOW` need the windows-sys
// `Win32_UI_Shell_Common` feature, which this crate does not enable; declare
// the stable shell32 ABI directly (pure Rust FFI, no helper process).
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
    fn free_shell_pidl(pointer: *const c_void);
}

/// `SELECTANNOPATH` (64903–64914): native folder picker
/// (`FileSelectFolder(GUI_TRANSLATE("Point to your Anno 1800 gamefolder"),
/// "", 0, "", $PARENT)`). Returns `None` when cancelled.
fn open_folder_dialog(owner: HWND, title: &str) -> Option<PathBuf> {
    const BIF_RETURNONLYFSDIRS: u32 = 0x0001;
    const BIF_EDITBOX: u32 = 0x0010;
    let title_wide = wide_utf16(title);
    let mut display = [0u16; 260];
    let info = BrowseInfoW {
        hwnd_owner: owner,
        pidl_root: std::ptr::null_mut(),
        display_name: display.as_mut_ptr(),
        title: title_wide.as_ptr(),
        flags: BIF_RETURNONLYFSDIRS | BIF_EDITBOX,
        callback: std::ptr::null(),
        lparam: 0,
        image: 0,
    };
    let pidl = unsafe { SHBrowseForFolderW(&info) };
    if pidl.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    let ok = unsafe { SHGetPathFromIDListW(pidl, path.as_mut_ptr()) };
    unsafe {
        free_shell_pidl(pidl);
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

// Registry reader (`RegRead("HKEY_LOCAL_MACHINE\Software\WOW6432Node\Ubisoft\
// Anno 1800", "InstallDir")`, 55274). `modtool-features` has no windows-sys
// dependency; the GUI supplies the `RegistryLookup` implementation.
#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(
        key: isize,
        sub_key: *const u16,
        options: u32,
        sam: u32,
        result: *mut isize,
    ) -> i32;
    fn RegQueryValueExW(
        key: isize,
        value_name: *const u16,
        reserved: *mut u32,
        value_type: *mut u32,
        data: *mut u8,
        data_len: *mut u32,
    ) -> i32;
    fn RegCloseKey(key: isize) -> i32;
}

/// Win32 implementation of [`RegistryLookup`] for
/// `HKLM\Software\WOW6432Node\Ubisoft\Anno 1800\InstallDir`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Win32Registry;

const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
const KEY_READ: u32 = 0x0002_0019;

impl RegistryLookup for Win32Registry {
    fn read_string(&self, key: &str, value_name: &str) -> Option<String> {
        let sub_key = key
            .strip_prefix("HKEY_LOCAL_MACHINE\\")
            .or_else(|| key.strip_prefix("HKLM\\"))?;
        let sub_key_wide = wide_utf16(sub_key);
        let mut opened: isize = 0;
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                sub_key_wide.as_ptr(),
                0,
                KEY_READ,
                &mut opened,
            )
        };
        if status != 0 {
            return None;
        }
        let value_wide = wide_utf16(value_name);
        let mut value_type: u32 = 0;
        let mut size: u32 = 0;
        let status = unsafe {
            RegQueryValueExW(
                opened,
                value_wide.as_ptr(),
                std::ptr::null_mut(),
                &mut value_type,
                std::ptr::null_mut(),
                &mut size,
            )
        };
        if status != 0
            || size == 0
            || (value_type != 1 /* REG_SZ */ && value_type != 2/* REG_EXPAND_SZ */)
        {
            unsafe {
                RegCloseKey(opened);
            }
            return None;
        }
        let mut buffer = vec![0u8; size as usize + 2];
        let mut read_size = size;
        let status = unsafe {
            RegQueryValueExW(
                opened,
                value_wide.as_ptr(),
                std::ptr::null_mut(),
                &mut value_type,
                buffer.as_mut_ptr(),
                &mut read_size,
            )
        };
        unsafe {
            RegCloseKey(opened);
        }
        if status != 0 {
            return None;
        }
        let units: Vec<u16> = buffer
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .take_while(|unit| *unit != 0)
            .collect();
        let text = String::from_utf16_lossy(&units);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    }
}

/// `CHECKKEYBOARD` (52123-52125): F1-F10, Ctrl+O and Ctrl+S only work when
/// `use_f_keys=1` is set in the INI (default 0). Other keys always pass.
pub fn shortcut_allowed(resources: &Resources, vk: u32, ctrl: bool) -> bool {
    // Tests drive the shortcuts directly; the gate has its own test.
    crate::paths::is_test_run() || shortcut_allowed_in(&settings_app_root(resources), vk, ctrl)
}

fn shortcut_allowed_in(app_dir: &Path, vk: u32, ctrl: bool) -> bool {
    let shortcut = (0x70..=0x79).contains(&vk) || (ctrl && matches!(vk, 0x4F | 0x53));
    !shortcut
        || modtool_features::settings::Settings::load(app_dir)
            .is_ok_and(|load| load.settings.use_f_keys)
}

#[cfg(test)]
mod shortcut_tests {
    use super::shortcut_allowed_in;

    #[test]
    fn function_keys_need_the_ini_setting() {
        let dir = std::env::temp_dir().join(format!("modtool-fkeys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ini = dir.join("AssetEditor.ini");
        for (value, expected) in [("0", false), ("1", true)] {
            std::fs::write(&ini, format!("[ModTool]\r\nuse_f_keys={value}\r\n")).unwrap();
            assert_eq!(shortcut_allowed_in(&dir, 0x70, false), expected);
            assert_eq!(shortcut_allowed_in(&dir, 0x53, true), expected);
            assert!(
                shortcut_allowed_in(&dir, 0x53, false),
                "plain S is no shortcut"
            );
            assert!(shortcut_allowed_in(&dir, 0x0D, false), "Enter always works");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// Writable application root for the settings dialogs (`@ScriptDir`
/// equivalent): `MODTOOL_APP_ROOT`, else `%LOCALAPPDATA%\\ModTool 5.5`.
///
/// Tests use `<workspace>/target/tmp/settings-app` (or `%TEMP%`). A normal run
/// must not: `cargo clean` or a temp cleanup would delete the user's settings
/// and mods. Settings already saved in the old workspace folder stay in use.
/// The bundled read-only `ModTool_5.5/ModTool` tree is never returned.
pub fn settings_app_root(resources: &Resources) -> PathBuf {
    if let Ok(root) = std::env::var(APP_ROOT_ENV) {
        let trimmed = root.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let workspace = resources
        .workspace_root
        .as_ref()
        .map(|root| root.join("target").join("tmp").join("settings-app"));
    if !crate::paths::is_test_run() {
        if let Some(old) = workspace
            .as_ref()
            .filter(|dir| dir.join("AssetEditor.ini").is_file())
        {
            return old.clone();
        }
        if let Some(dir) = crate::paths::user_data_dir() {
            return dir;
        }
    }
    workspace.unwrap_or_else(|| std::env::temp_dir().join("modtool-settings-app"))
}

/// `INILOAD` prologue result (55109–55257) without the first-run dialog.
#[derive(Debug, Clone)]
pub struct StartupConfig {
    /// Loaded configuration (defaults when `AssetEditor.ini` is missing).
    pub settings: Settings,
    /// Load metadata (existed, encoding, warnings, ...).
    pub load_report: modtool_features::settings::SettingsLoadReport,
    /// Main-window origin from `screenX`/`screenY` (55252–55257).
    pub window_origin: (i32, i32),
    /// `$FILE = -1 Or ISPRESSED(11)` (55258): the first-run dialog is due.
    pub needs_setup: bool,
    /// Application path layout rooted at `app_dir`.
    pub paths: AppPaths,
}

/// `INILOAD` prologue (55109–55257): create `new_mods` and
/// `new_mods_packages` (`AppPaths::ensure_working_dirs`, 55115/55117), load
/// `AssetEditor.ini` and compute the main-window origin and first-run flag.
pub fn startup_config(
    app_dir: &Path,
    ctrl_held: bool,
    desktop_size: (i32, i32),
) -> Result<StartupConfig, SettingsError> {
    let paths = AppPaths::new(app_dir);
    paths.ensure_working_dirs()?;
    let load: SettingsLoad = Settings::load(app_dir)?;
    let window_origin = load.settings.window_origin(desktop_size.0, desktop_size.1);
    let needs_setup = load.report.needs_setup(ctrl_held);
    Ok(StartupConfig {
        settings: load.settings,
        load_report: load.report,
        window_origin,
        needs_setup,
        paths,
    })
}

/// `INISAVE` (55055–55107): rewrite `<app_dir>\AssetEditor.ini` through
/// `Settings::save` (atomic, fixed key order, encoding preserved).
pub fn ini_save(settings: &mut Settings, app_dir: &Path) -> Result<SaveOutcome, SettingsError> {
    settings.save(app_dir)
}

/// `SHOWFIRSTRUN` (54998–55007) behind the `_STARTUP` `$G_FIRST_RUN` check
/// (43059–43064): when `no_welcome` is missing or from another version, write
/// the marker (`APP_VERSION`, German + English hint lines) and return the
/// `#welcome` help target to display; otherwise `None`.
pub fn welcome_if_due(
    app_dir: &Path,
    language: Language,
) -> Result<Option<FirstRunOutcome>, SettingsError> {
    if first_run_due(app_dir) {
        Ok(Some(show_first_run(app_dir, language)?))
    } else {
        Ok(None)
    }
}

// ---------------------------------------------------------------------------
// Modal driver (blocking wrappers)
// ---------------------------------------------------------------------------

trait ModalDialog {
    type Request;
    fn form(&self) -> &NativeForm;
    fn is_done(&self) -> bool;
    fn handle_event(&mut self, event: UiEvent) -> bool;
    fn take_request(&mut self) -> Option<Self::Request>;
    fn take_notices(&mut self) -> Vec<String>;
}

/// Pump messages until `dialog.is_done()`, disable/re-enable the owner window,
/// dispatch requests to `handle` and present honest notices through
/// `show_notice` (a native message box by default; tests/embedding can pass
/// [`AboutOptions::on_notice`]). `help_panel` holds an optional native F49
/// `INFOBOX` panel whose events are routed through
/// `html_ui::dispatch_info_box`. Returns all shown notices.
fn run_modal<D: ModalDialog>(
    dialog: &mut D,
    parent: HWND,
    auto_close_ms: Option<u64>,
    help_panel: &mut Option<crate::html_ui::HtmlPanel>,
    show_notice: &mut dyn FnMut(&str),
    mut handle: impl FnMut(&mut D, D::Request, &mut Option<crate::html_ui::HtmlPanel>) -> Option<String>,
) -> Vec<String> {
    let mut notices: Vec<String> = Vec::new();
    let has_parent = !parent.is_null();
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    let started = Instant::now();
    while !dialog.is_done() {
        if !pump_messages(10) {
            break;
        }
        for event in drain_events() {
            if crate::html_ui::dispatch_info_box(help_panel, event) {
                continue;
            }
            dialog.handle_event(event);
        }
        while let Some(request) = dialog.take_request() {
            if let Some(notice) = handle(dialog, request, help_panel) {
                show_notice(&notice);
                notices.push(notice);
            }
        }
        for notice in dialog.take_notices() {
            show_notice(&notice);
            notices.push(notice);
        }
        if let Some(limit) = auto_close_ms
            && started.elapsed().as_millis() as u64 >= limit
            && !dialog.is_done()
        {
            let hwnd = dialog.form().hwnd as isize;
            dialog.handle_event(UiEvent::Close { window: hwnd });
        }
        if !dialog.form().is_alive() {
            break;
        }
    }
    crate::html_ui::close_info_box(help_panel);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
        }
    }
    notices
}

// ===========================================================================
// F44 `CREATEABOUTGUI` — Configuration / About dialog (65472–65743)
// ===========================================================================

/// What closed the F44 dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AboutClose {
    /// `$BTSETTINGSCLOSE` (65734–65740): user name and base GUID committed.
    CloseButton,
    /// `WM_CLOSE` / Esc / destroyed without pressing Close (no pending user
    /// edit commit; toggles and validated base GUID are already live).
    WindowClosed,
    /// A maintenance action ran and requires the application to restart
    /// (`RELOADAPP`, 65744–65749).
    Restart,
}

/// Actions of F44 that need the caller (or the blocking wrapper):
/// browser/help, file dialog, GUID release, mod-manager rename, maintenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AboutRequest {
    /// `$BTWEBSITE` (65732–65733): `SHOWVIDEO($WEBURL)`.
    OpenUrl(String),
    /// `$BTHELPABOUT` (65661–65662): `INFOBOX("#settings", $GUIX + $GUIW,
    /// $GUIY - 80)`.
    ShowHelp(HelpTarget),
    /// `$BTCHOOSEEDITOR` (65619–65623): `FileOpenDialog`.
    ChooseEditor,
    /// `$BTRELEASEGUIDS` (65643–65644): `RELEASEUNUSEDGUIDS(2)`; the wrapper
    /// runs [`AboutDialog::release_unused_guids`] (or the optional
    /// [`AboutOptions::release_guids`] override hook).
    ReleaseUnusedGuids,
    /// `$CMODTOOLFIRST` (65669–65675): `UNDERSCOREMODS($G_MODTOOL_FIRST)`; the
    /// wrapper runs [`AboutDialog::execute_underscore_mods`].
    UnderscoreMods(bool),
    /// `$BTPURGECACHE` / `$BTPURGECACHE2` / `$BTREEXTRACT`
    /// (65624–65731): ask YES/NO, then run the maintenance operation.
    Maintenance(MaintenanceAction),
}

/// Fallback honest notice for an F44 request. Every F44 request is now
/// implemented by [`open_about`]: browser/help/editor picker/help panel,
/// maintenance (`execute_maintenance`), GUID release
/// (`execute_release_unused_guids`) and mod-folder renaming
/// (`execute_underscore_mods`). Kept for API compatibility with callers that
/// paired requests with [`about_request_notice`]; it always returns `None`.
pub fn about_request_notice(_request: &AboutRequest) -> Option<String> {
    None
}

/// `$VAR` of an F44 checkbox.
fn about_toggle_var(toggle: AboutToggle) -> &'static str {
    match toggle {
        AboutToggle::AutoHandleMainFactory => "$CHANDLEMAINFACTORY",
        AboutToggle::InstallIntro => "$CINSTALLINTRO",
        AboutToggle::ModToolFirst => "$CMODTOOLFIRST",
        AboutToggle::BackupMods => "$CBACKUPMODS",
        AboutToggle::AutoInstall => "$CAUTOINSTALL",
        AboutToggle::ManualGuid => "$CMANUALGUID",
        AboutToggle::AutoInstallModels => "$CAUTOINSTALLMODELS",
        AboutToggle::UseFKeys => "$CUSE_F_KEYS",
    }
}

fn about_toggle_for_var(var: &str) -> Option<AboutToggle> {
    AboutToggle::ALL
        .into_iter()
        .find(|toggle| about_toggle_var(*toggle) == var)
}

/// F44 control table: the generated table with the dynamic editor-name label
/// (`_GUICTRLCREATELABELTIP(GUI_TRANSLATE($PSFILE & $PSEXT), ...)`,
/// 65541–65543) filled in and named `$LBEDITOR`, and the version label set to
/// [`APP_VERSION`] (65570).
fn about_specs(editor_display: &str) -> &'static [ControlSpec] {
    let base = form_data_extra::form("F44").expect("generated F44 form spec");
    let display: &'static str = leak_str(editor_display.to_owned());
    let mut controls: Vec<ControlSpec> = base.controls.to_vec();
    for control in &mut controls {
        match control.instance {
            "F44-I0013" => {
                // $IUSER combo: AutoIt's GUICtrlCreateCombo(..., 200, 24)
                // reserves the dropdown height internally; the raw Win32
                // combo needs it in the window height (room for 8 users).
                control.rect.h = 24 + 18 * 8;
            }
            "F44-I0029" => {
                control.var = "$LBEDITOR";
                control.text_en = display;
                control.text_de = display;
                control.tooltip_en = display;
                control.tooltip_de = display;
            }
            "F44-I0042" => {
                control.text_en = APP_VERSION;
                control.text_de = APP_VERSION;
            }
            _ => {}
        }
    }
    Box::leak(controls.into_boxed_slice())
}

/// Non-blocking core of `CREATEABOUTGUI` (F44, 65472–65743).
pub struct AboutDialog {
    pub form: NativeForm,
    /// Live configuration (toggles and validated base GUID change
    /// immediately; user name / editor / mappings on selection/Close).
    pub settings: Settings,
    /// Writable `@ScriptDir` (`AssetEditor.ini`, `Temp`, `res\ModToolLogo`).
    pub app_dir: PathBuf,
    lang: Lang,
    help_root: PathBuf,
    user_names: Vec<String>,
    base_guid_valid: bool,
    pub done: bool,
    pub close_reason: AboutClose,
    pub maintenance: Option<MaintenanceOutcome>,
    /// Result of the last `$CMODTOOLFIRST` → `UNDERSCOREMODS` run
    /// (`execute_underscore_mods`).
    pub underscore: Option<UnderscoreModsOutcome>,
    /// Result of the last `$BTRELEASEGUIDS` → `RELEASEUNUSEDGUIDS(2)` run
    /// (`release_unused_guids`).
    pub released_guids: Option<ReleaseUnusedGuidsOutcome>,
    pub restart_requested: bool,
    requests: VecDeque<AboutRequest>,
    notices: Vec<String>,
}

impl AboutDialog {
    /// Build the F44 window from the generated spec and bind the current
    /// [`Settings`] (65482–65614).
    pub fn open(
        resources: &Resources,
        lang: Lang,
        parent: HWND,
        app_dir: &Path,
        settings: Settings,
    ) -> Result<Self, String> {
        let base = form_data_extra::form("F44")
            .ok_or_else(|| "generated F44 (CREATEABOUTGUI) form spec is missing".to_owned())?;
        let controls = about_specs(&settings.editor_display_name());
        let form = NativeForm::create(
            &base.window,
            controls,
            base.menus,
            resources,
            lang,
            CreateOptions {
                position: None,
                owner: Some(parent),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(modal_position(base.window.width, base.window.height)),
            },
        )?;
        let mut dialog = Self {
            form,
            settings,
            app_dir: app_dir.to_path_buf(),
            lang,
            help_root: dialog_help_root(app_dir, resources),
            user_names: Vec::new(),
            base_guid_valid: false,
            done: false,
            close_reason: AboutClose::WindowClosed,
            maintenance: None,
            underscore: None,
            released_guids: None,
            restart_requested: false,
            requests: VecDeque::new(),
            notices: Vec::new(),
        };
        // $IUSER combo (65514–65522): every `$ODICTUSERS` key, current user
        // selected.
        let users = dialog.settings.effective_users();
        let names: Vec<String> = users.iter().map(|user| user.name.clone()).collect();
        let selected = users
            .iter()
            .position(|user| user.name.eq_ignore_ascii_case(&dialog.settings.user_name));
        dialog.form.combo_set_items("$IUSER", &names, selected);
        if selected.is_none() {
            dialog.form.set_text("$IUSER", &dialog.settings.user_name);
        }
        dialog.user_names = names;
        // $BTNEWBASEGUID (65501, 65506).
        dialog
            .form
            .set_text("$BTNEWBASEGUID", &dialog.settings.base_guid_text());
        // Checkboxes (65572–65611).
        for toggle in AboutToggle::ALL {
            dialog
                .form
                .set_checked(about_toggle_var(toggle), toggle.get(&dialog.settings));
        }
        dialog.validate_base_guid();
        dialog.form.show();
        Ok(dialog)
    }

    /// `$BTSETTINGSCLOSE` enabled state / last base GUID validation result.
    pub fn base_guid_valid(&self) -> bool {
        self.base_guid_valid
    }

    /// `$MAINFACTORYCHECK` enable state the calling editor should apply after
    /// the dialog closes (65685–65692): disabled while `auto_isMainFactory` is
    /// on.
    pub fn main_factory_check_enabled(&self) -> bool {
        !self.settings.auto_handle_main_factory
    }

    /// Editor-name label text (`$LBEDITOR`, 65543).
    pub fn editor_label(&self) -> String {
        self.form.text("$LBEDITOR")
    }

    /// User names shown in `$IUSER` in `<users>` order.
    pub fn user_names(&self) -> &[String] {
        &self.user_names
    }

    /// Drain queued requests (for custom modal loops / tests).
    pub fn take_requests(&mut self) -> Vec<AboutRequest> {
        self.requests.drain(..).collect()
    }

    /// Drain honest notices (errors from intro install, ...).
    pub fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }

    /// `LANGVALID($BTNEWBASEGUID)` (55037–55053 / 45369–45373): validate the
    /// base GUID field, truncate inputs longer than 10 characters, colour the
    /// field and enable/disable `$BTSETTINGSCLOSE`.
    pub fn validate_base_guid(&mut self) -> BaseGuidValidation {
        let input = self.form.text("$BTNEWBASEGUID");
        let validation = self.settings.try_set_base_guid_input(&input);
        if validation.truncated {
            self.form.set_text("$BTNEWBASEGUID", &validation.normalized);
        }
        self.base_guid_valid = validation.valid;
        self.form.set_bk_color_var(
            "$BTNEWBASEGUID",
            Some(if validation.valid { COL_GREEN } else { COL_RED }),
        );
        self.form
            .set_enabled_var("$BTSETTINGSCLOSE", validation.valid);
        validation
    }

    /// `$BTBASEGUIDINC` / `$BTBASEGUIDDEC` (65653–65660): move by thousand-GUID
    /// steps (clamped by `Settings::adjust_base_guid`), update the field and
    /// revalidate.
    pub fn apply_base_guid_steps(&mut self, steps: i32) -> u32 {
        let input = self.form.text("$BTNEWBASEGUID");
        let _ = self.settings.try_set_base_guid_input(&input);
        let value = self.settings.adjust_base_guid(steps);
        self.form.set_text("$BTNEWBASEGUID", &value.to_string());
        self.validate_base_guid();
        value
    }

    /// `Case $IUSER` (65645–65652): select/add a user mapping; the base GUID
    /// field follows the stored mapping.
    pub fn select_user(&mut self, name: &str) -> bool {
        let selection = self.settings.select_user(name);
        if !selection.selected {
            return false;
        }
        self.form.set_text("$IUSER", &selection.user_name);
        if !self
            .user_names
            .iter()
            .any(|user| user.eq_ignore_ascii_case(&selection.user_name))
        {
            self.user_names.push(selection.user_name.clone());
        }
        self.form
            .set_text("$BTNEWBASEGUID", &selection.base_guid.to_string());
        self.validate_base_guid();
        true
    }

    /// `$BTCHOOSEEDITOR` result (65620–65623): accept the chosen editor only
    /// when the file exists and refresh the `$LBEDITOR` label/tooltip.
    pub fn set_editor_path(&mut self, path: &Path) -> bool {
        if !self.settings.set_editor_if_exists(path) {
            return false;
        }
        let display = self.settings.editor_display_name();
        self.form.set_text("$LBEDITOR", &display);
        self.form.update_tip("$LBEDITOR", &display);
        true
    }

    /// `$BTPURGECACHE` / `$BTPURGECACHE2` / `$BTREEXTRACT` (65624–65731)
    /// after the user confirmed: run `execute_maintenance(app_dir, action)`
    /// and mark the restart (`RELOADAPP`, 65744–65749).
    pub fn execute_maintenance(
        &mut self,
        action: MaintenanceAction,
    ) -> Result<MaintenanceOutcome, SettingsError> {
        match execute_maintenance(&self.app_dir, action) {
            Ok(outcome) => {
                self.maintenance = Some(outcome.clone());
                self.restart_requested = true;
                self.close_reason = AboutClose::Restart;
                self.done = true;
                Ok(outcome)
            }
            Err(error) => {
                self.notices.push(format!("Cleaning up failed: {error}"));
                Err(error)
            }
        }
    }

    /// `$CMODTOOLFIRST` / `UNDERSCOREMODS($G_MODTOOL_FIRST)` (65669–65675,
    /// 47997–48002): rename the mod folders of `<game>\mods` and
    /// `<app>\new_mods` through `execute_underscore_mods`. The report is
    /// stored in [`Self::underscore`]; errors are returned so the caller can
    /// show an honest notice.
    pub fn execute_underscore_mods(
        &mut self,
        enabled: bool,
    ) -> Result<UnderscoreModsOutcome, SettingsError> {
        let game_dir = self.settings.game_path.clone();
        let outcome = execute_underscore_mods(&self.app_dir, &game_dir, enabled)?;
        self.underscore = Some(outcome.clone());
        Ok(outcome)
    }

    /// `$BTRELEASEGUIDS` / `RELEASEUNUSEDGUIDS(2)` (65643–65644,
    /// 47948–47996): rescan the mod XML files, rebuild the used-GUID registry
    /// and rewrite `<app>\Temp\guids.cache` through
    /// `execute_release_unused_guids`. The report is stored in
    /// [`Self::released_guids`]; errors are returned so the caller can show
    /// an honest notice.
    pub fn release_unused_guids(&mut self) -> Result<ReleaseUnusedGuidsOutcome, SettingsError> {
        let game_dir = self.settings.game_path.clone();
        let game_language = self.settings.effective_game_language(&self.app_dir);
        let outcome = execute_release_unused_guids(
            &self.app_dir,
            &game_dir,
            self.settings.modtool_first,
            &game_language,
        )?;
        self.released_guids = Some(outcome.clone());
        Ok(outcome)
    }

    fn apply_toggle(&mut self, toggle: AboutToggle, var: &str) {
        let checked = self.form.is_checked(var);
        let old = toggle.get(&self.settings);
        if toggle == AboutToggle::InstallIntro {
            // INSTALLINTRO / UNINSTALLINTRO (65677–65684). The backend only
            // persists `intro` when the file operation succeeds.
            let game_dir = self.settings.game_path.clone();
            if let Err(error) = set_intro(&mut self.settings, &self.app_dir, &game_dir, checked) {
                self.form.set_checked(var, old);
                self.notices
                    .push(format!("Show ModTool intro could not be applied: {error}"));
            }
            return;
        }
        toggle.set(&mut self.settings, checked);
        if toggle == AboutToggle::ModToolFirst {
            self.requests
                .push_back(AboutRequest::UnderscoreMods(checked));
        }
    }

    fn close_button(&mut self) {
        // $BTSETTINGSCLOSE (65734–65740): commit user name + base GUID.
        let input = self.form.text("$BTNEWBASEGUID");
        let validation = validate_base_guid_input(&input);
        if validation.truncated {
            self.form.set_text("$BTNEWBASEGUID", &validation.normalized);
        }
        if let Some(guid) = validation.value {
            let user = self.form.text("$IUSER");
            if let Err(error) = self.settings.update_current_user(&user, guid) {
                self.notices
                    .push(format!("Could not apply user/base GUID: {error}"));
            }
            self.base_guid_valid = true;
        }
        self.close_reason = AboutClose::CloseButton;
        self.done = true;
    }

    fn close_window(&mut self) {
        self.close_reason = AboutClose::WindowClosed;
        self.done = true;
    }

    fn handle_click(&mut self, var: &'static str) {
        match var {
            "$BTBASEGUIDDEC" => {
                self.apply_base_guid_steps(-1);
            }
            "$BTBASEGUIDINC" => {
                self.apply_base_guid_steps(1);
            }
            "$BTCHOOSEEDITOR" => self.requests.push_back(AboutRequest::ChooseEditor),
            "$BTRELEASEGUIDS" => self.requests.push_back(AboutRequest::ReleaseUnusedGuids),
            "$BTPURGECACHE" => self
                .requests
                .push_back(AboutRequest::Maintenance(MaintenanceAction::ClearCache)),
            "$BTPURGECACHE2" => self.requests.push_back(AboutRequest::Maintenance(
                MaintenanceAction::ClearCacheAndModels,
            )),
            "$BTREEXTRACT" => self
                .requests
                .push_back(AboutRequest::Maintenance(MaintenanceAction::ReextractData)),
            "$BTWEBSITE" => self
                .requests
                .push_back(AboutRequest::OpenUrl(WEBSITE_URL.to_owned())),
            "$BTHELPABOUT" => {
                let target =
                    help_target(&self.help_root, ui_language(self.lang), ABOUT_HELP_ANCHOR);
                self.requests.push_back(AboutRequest::ShowHelp(target));
            }
            "$BTSETTINGSCLOSE" => {
                // Disabled while the base GUID input is invalid.
                if self.form.is_enabled_var("$BTSETTINGSCLOSE") {
                    self.close_button();
                }
            }
            other => {
                if let Some(toggle) = about_toggle_for_var(other) {
                    self.apply_toggle(toggle, other);
                }
            }
        }
    }

    /// Feed one UI event. Returns `true` when the dialog finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.close_window();
                true
            }
            UiEvent::Destroyed { window } if window == hwnd => {
                if !self.done {
                    self.close_window();
                }
                true
            }
            UiEvent::Key { vk, .. } if vk == VK_ESCAPE => {
                self.close_window();
                true
            }
            UiEvent::Command { window, id, code } if window == hwnd => {
                // WM_COMMAND / EN_CHANGE: LANGVALID($BTNEWBASEGUID)
                // (45369–45373).
                if code == EN_CHANGE {
                    self.validate_base_guid();
                    return false;
                }
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                if var == "$IUSER" && code == CBN_SELCHANGE {
                    let mut name = self.form.text("$IUSER");
                    if name.trim().is_empty()
                        && let Some(index) = self.form.combo_selected("$IUSER")
                        && let Some(item) = self.user_names.get(index)
                    {
                        name = item.clone();
                    }
                    self.select_user(&name);
                    return false;
                }
                if is_item_click(code) {
                    self.handle_click(var);
                }
                self.done
            }
            _ => false,
        }
    }
}

impl ModalDialog for AboutDialog {
    type Request = AboutRequest;

    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn is_done(&self) -> bool {
        self.done
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        Self::handle_event(self, event)
    }

    fn take_request(&mut self) -> Option<Self::Request> {
        self.requests.pop_front()
    }

    fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }
}

/// Options of the blocking F44 helper [`open_about`].
pub struct AboutOptions<'a> {
    /// Owner window (dialog is positioned relative to it like 65478–65479;
    /// disabled while the dialog is modal when non-null).
    pub parent: HWND,
    /// UI language (inventory/tooltip language of the form).
    pub lang: Lang,
    /// Resource discovery (res/ bitmaps, font, fallback help tree).
    pub resources: &'a Resources,
    /// Writable `@ScriptDir` equivalent (`AssetEditor.ini`, `Temp`,
    /// `EditorFiles`, `modgraphics`, `source_xml`, `res\ModToolLogo`).
    pub app_dir: PathBuf,
    /// Configuration to edit; `None` loads `<app_dir>\AssetEditor.ini`
    /// (defaults when missing).
    pub settings: Option<Settings>,
    /// Save the resulting configuration to `<app_dir>\AssetEditor.ini` when
    /// the dialog closes (default `true`).
    pub save_on_close: bool,
    /// Optional GUID-manager callback override for `$BTRELEASEGUIDS`;
    /// receives no arguments and returns a message (or an error). `None` runs
    /// the real backend [`execute_release_unused_guids`] through
    /// [`AboutDialog::release_unused_guids`].
    pub release_guids: Option<&'a dyn Fn() -> Result<String, String>>,
    /// Optional URL/help opener override (tests/evidence). `None` →
    /// `ShellExecuteW("open", ...)`.
    pub open_target: Option<&'a dyn Fn(&str)>,
    /// Optional confirmation hook for maintenance prompts (default: native
    /// `MessageBoxW` YES/NO).
    pub confirm: Option<&'a dyn Fn(&str) -> bool>,
    /// Optional notice presenter for embedding/tests: receives every notice
    /// the dialog would otherwise show in a native `MessageBoxW`. `None` →
    /// native message box.
    pub on_notice: Option<&'a dyn Fn(&str)>,
    /// Test/evidence helper: close the dialog after this many milliseconds.
    pub auto_close_ms: Option<u64>,
}

impl<'a> AboutOptions<'a> {
    /// Default options: load settings from `app_dir`, save on close.
    pub fn new(
        parent: HWND,
        lang: Lang,
        resources: &'a Resources,
        app_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            parent,
            lang,
            resources,
            app_dir: app_dir.into(),
            settings: None,
            save_on_close: true,
            release_guids: None,
            open_target: None,
            confirm: None,
            on_notice: None,
            auto_close_ms: None,
        }
    }
}

/// Result of the modal F44 dialog.
pub struct AboutOutcome {
    /// Final configuration (saved when `save_on_close` was set).
    pub settings: Settings,
    /// How the dialog ended.
    pub close_reason: AboutClose,
    /// Requests not consumed by the modal loop (none in normal use).
    pub requests: Vec<AboutRequest>,
    /// Every request the modal loop processed, in order (`OpenUrl`,
    /// `ShowHelp`, `ChooseEditor`, `Maintenance`, `ReleaseUnusedGuids`,
    /// `UnderscoreMods`), including actions handled internally by
    /// [`open_about`].
    pub handled_requests: Vec<AboutRequest>,
    /// Honest notices shown (and recorded) during the dialog.
    pub notices: Vec<String>,
    /// Maintenance operation executed, if any.
    pub maintenance: Option<MaintenanceOutcome>,
    /// Result of `$CMODTOOLFIRST` → `UNDERSCOREMODS` if it ran.
    pub underscore: Option<UnderscoreModsOutcome>,
    /// Result of `$BTRELEASEGUIDS` → `RELEASEUNUSEDGUIDS(2)` if the built-in
    /// backend ran (not set when the `release_guids` override hook was used).
    pub released_guids: Option<ReleaseUnusedGuidsOutcome>,
    /// `RELOADAPP` requested: save + restart required. Pass the outcome to
    /// [`take_restart_request`] to obtain the backend [`RestartPlan`].
    pub restart_requested: bool,
    /// Result of writing `AssetEditor.ini` on close.
    pub saved: Option<SaveOutcome>,
}

impl AboutOutcome {
    /// `$MAINFACTORYCHECK` enable state for the calling editor
    /// (65685–65692).
    pub fn main_factory_check_enabled(&self) -> bool {
        !self.settings.auto_handle_main_factory
    }

    /// True when a maintenance button (`$BTPURGECACHE`, `$BTPURGECACHE2`,
    /// `$BTREEXTRACT`) ran and the host must perform the `RELOADAPP` restart
    /// (see [`AboutOutcome::take_restart_request`]).
    pub fn needs_restart(&self) -> bool {
        self.restart_requested
    }

    /// Maintenance action executed by this dialog, if any.
    pub fn maintenance_action(&self) -> Option<MaintenanceAction> {
        self.maintenance.as_ref().map(|outcome| outcome.action)
    }

    /// `RELOADAPP` hook on the outcome: see [`take_restart_request`].
    pub fn take_restart_request(
        &self,
        app_dir: &Path,
    ) -> Result<Option<AboutRestartRequest>, SettingsError> {
        take_restart_request(self, app_dir)
    }
}

/// Convenience wrapper around [`create_temp_menu`] using the persisted
/// [`Settings`] (`game_path`, `modtool_first`, `use_global_menu`), suitable
/// for `_STARTUP` 43079 and for hosts that run the `CREATETEMPMENU` refresh
/// after a restart. `menu_id`/`icons` compose the preview when supplied.
pub fn create_temp_menu_for_settings(
    app_dir: &Path,
    settings: &Settings,
    menu_id: Option<&str>,
    icons: &IconTable,
) -> Result<TempMenuOutcome, SettingsError> {
    create_temp_menu(
        app_dir,
        &settings.game_path,
        settings.modtool_first,
        settings.use_global_menu,
        menu_id,
        icons,
    )
}

/// Result of honoring a requested restart (`RELOADAPP`, 65744–65749).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutRestartRequest {
    /// `prepare_restart` plan: `AssetEditor.ini` saved, `Temp\app_running`
    /// removed and whether caches should be written before the restart.
    pub plan: RestartPlan,
    /// Final settings written by the restart save.
    pub settings: Settings,
}

/// `RELOADAPP` hook for `app::run`: when [`open_about`] returned
/// `restart_requested` (`$BTPURGECACHE`, `$BTPURGECACHE2` or `$BTREEXTRACT`
/// ran), perform the backend [`prepare_restart`] (INISAVE, remove
/// `Temp\app_running`, honour `use_cache`) and return the plan. The caller
/// must re-exec the Rust engine and exit; `None` means the dialog closed
/// without requesting a restart.
pub fn take_restart_request(
    outcome: &AboutOutcome,
    app_dir: &Path,
) -> Result<Option<AboutRestartRequest>, SettingsError> {
    if !outcome.restart_requested {
        return Ok(None);
    }
    let mut settings = outcome.settings.clone();
    let plan = prepare_restart(&mut settings, app_dir)?;
    Ok(Some(AboutRestartRequest { plan, settings }))
}

/// Blocking modal `CREATEABOUTGUI` (F44, 65472–65743).
///
/// Loads the configuration when `options.settings` is `None`, runs the native
/// dialog with the owner disabled, handles browser/help/editor picker/cleanup
/// requests (with YES/NO confirmations, GUID release and mod-folder renaming
/// through the real backends), saves the configuration on close and returns
/// the outcome.
pub fn open_about(options: AboutOptions<'_>) -> Result<AboutOutcome, String> {
    let AboutOptions {
        parent,
        lang,
        resources,
        app_dir,
        settings,
        save_on_close,
        release_guids,
        open_target,
        confirm,
        on_notice,
        auto_close_ms,
    } = options;
    let settings = match settings {
        Some(settings) => settings,
        None => {
            Settings::load(&app_dir)
                .map_err(|error| format!("INILOAD failed: {error}"))?
                .settings
        }
    };
    let mut dialog = AboutDialog::open(resources, lang, parent, &app_dir, settings)?;
    let mut help_panel: Option<crate::html_ui::HtmlPanel> = None;
    let dialog_hwnd = dialog.form.hwnd;
    let mut show_notice = |notice: &str| match on_notice {
        Some(hook) => hook(notice),
        None => {
            message_box(dialog_hwnd, notice, MESSAGE_TITLE, 0x40);
        }
    };
    let mut handled_requests: Vec<AboutRequest> = Vec::new();
    let notices = run_modal(
        &mut dialog,
        parent,
        auto_close_ms,
        &mut help_panel,
        &mut show_notice,
        |dialog, request, help_panel| {
            handled_requests.push(request.clone());
            match request {
                AboutRequest::OpenUrl(url) => {
                    match open_target {
                        Some(open) => open(&url),
                        None => open_external(&url),
                    }
                    None
                }
                AboutRequest::ShowHelp(target) => {
                    if let Some(open) = open_target {
                        open(&target.uri);
                        None
                    } else {
                        show_help_target_panel(
                            help_panel,
                            &target,
                            dialog.form.hwnd,
                            lang,
                            resources,
                        )
                        .err()
                    }
                }
                AboutRequest::ChooseEditor => {
                    if let Some(path) =
                        pick_editor_file(dialog.form.hwnd, lang, &dialog.settings.editor)
                    {
                        dialog.set_editor_path(&path);
                    }
                    None
                }
                AboutRequest::Maintenance(action) => {
                    let prompt = translate(lang, action.confirmation());
                    let confirmed = match confirm {
                        Some(confirm) => confirm(&prompt),
                        None => confirm_yes_no(dialog.form.hwnd, &prompt),
                    };
                    if confirmed {
                        // Errors are recorded as notices by execute_maintenance.
                        let _ = dialog.execute_maintenance(action);
                    }
                    None
                }
                AboutRequest::ReleaseUnusedGuids => match release_guids {
                    Some(callback) => match callback() {
                        Ok(message) if message.trim().is_empty() => None,
                        Ok(message) => Some(message),
                        Err(error) => Some(format!("Release unused GUIDs failed: {error}")),
                    },
                    None => match dialog.release_unused_guids() {
                        Ok(outcome) => {
                            crate::guids::start_session(
                                &outcome.registry,
                                dialog.settings.base_guid,
                            );
                            let text = format!(
                                "{}{}",
                                outcome.released_count(),
                                translate(lang, GUID_RELEASED_SUFFIX)
                            );
                            if on_notice.is_some() {
                                Some(text)
                            } else {
                                // Green, with an OK button (47994).
                                Messages::new(resources, lang, false).info(
                                    dialog.form.hwnd,
                                    &text,
                                    0,
                                    COL_GREEN,
                                );
                                None
                            }
                        }
                        Err(error) => Some(format!("Release unused GUIDs failed: {error}")),
                    },
                },
                AboutRequest::UnderscoreMods(enabled) => {
                    match dialog.execute_underscore_mods(enabled) {
                        Ok(_) => None,
                        Err(error) => Some(format!(
                            "Renaming mod folders (UNDERSCOREMODS) failed: {error}"
                        )),
                    }
                }
            }
        },
    );
    let mut all_notices = notices;
    let mut saved = None;
    if save_on_close {
        match dialog.settings.save(&app_dir) {
            Ok(outcome) => saved = Some(outcome),
            Err(error) => {
                let notice = format!("Could not save AssetEditor.ini: {error}");
                show_notice(&notice);
                all_notices.push(notice);
            }
        }
    }
    let requests = dialog.take_requests();
    let mut remaining = requests;
    remaining.extend(dialog.take_requests());
    Ok(AboutOutcome {
        settings: dialog.settings.clone(),
        close_reason: dialog.close_reason,
        requests: remaining,
        handled_requests,
        notices: all_notices,
        maintenance: dialog.maintenance.clone(),
        underscore: dialog.underscore.clone(),
        released_guids: dialog.released_guids.clone(),
        restart_requested: dialog.restart_requested,
        saved,
    })
}

// ===========================================================================
// F43 `CREATEGLOBALGUI` — Start options (65044–65471)
// ===========================================================================

/// Closing reason of the F43 dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalClose {
    /// `$BTCLOSE` (65466–65468).
    CloseButton,
    /// `WM_CLOSE` / Esc / destroyed.
    WindowClosed,
}

/// Actions of F43 that need the caller's picker/prompt/help wiring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlobalRequest {
    /// `$BTRESET` (65319–65323): `YESNO("", GT("Are you sure?"))`; call
    /// [`GlobalSettingsDialog::confirm_reset`] with the answer.
    ConfirmReset,
    /// `$BTADDSHIP` (65330–65335): `QUICKLOAD("", "#_sShips", -2, 0,
    /// $GLOBALGUI)`; call [`GlobalSettingsDialog::add_ship`].
    PickShip,
    /// `$CARGOSLOTS[n]` (65200–65225): `QUICKLOAD` product/item lists; call
    /// [`GlobalSettingsDialog::apply_cargo_pick`].
    PickCargo {
        /// Zero-based cargo slot (0..7).
        slot: usize,
    },
    /// `$CARGOAMOUNTS[n]` (65226–65246): `GETUSERVALUE("Enter value:", ...)`;
    /// call [`GlobalSettingsDialog::set_cargo_amount`].
    EditCargoAmount {
        /// Zero-based cargo slot (0..7).
        slot: usize,
    },
    /// `$BTHELPGLOBAL` (created at 65059, not handled in the source): help at
    /// [`GLOBAL_HELP_ANCHOR`] (`#startoptions`).
    ShowHelp(HelpTarget),
}

/// Honest notice for the `QUICKLOAD #_sShips` ship picker (`$BTADDSHIP`).
pub const PICK_SHIP_NOTICE: &str =
    "Ship picker (QUICKLOAD #_sShips) is not wired to this standalone dialog yet.";
/// Honest notice for the `QUICKLOAD` product/item picker (`$CARGOSLOTS`).
pub const PICK_CARGO_NOTICE: &str =
    "Cargo item picker (QUICKLOAD product/item lists) is not wired to this standalone dialog yet.";
/// Honest notice for the `GETUSERVALUE` prompt (`$CARGOAMOUNTS`).
pub const EDIT_CARGO_AMOUNT_NOTICE: &str =
    "Value prompt (GETUSERVALUE) is not wired to this standalone dialog yet.";

/// Honest notice for an F43 request the standalone wrapper cannot execute;
/// `None` for requests the wrapper handles (reset confirmation, help).
pub fn global_request_notice(request: &GlobalRequest) -> Option<String> {
    match request {
        GlobalRequest::PickShip => Some(PICK_SHIP_NOTICE.to_owned()),
        GlobalRequest::PickCargo { .. } => Some(PICK_CARGO_NOTICE.to_owned()),
        GlobalRequest::EditCargoAmount { .. } => Some(EDIT_CARGO_AMOUNT_NOTICE.to_owned()),
        _ => None,
    }
}

/// Fleet lists in UI order with their `$LIST` variables (65167–65168).
const FLEET_LISTS: [(FleetKind, &str); 3] = [
    (FleetKind::TradeFleet, "$LTRADINGFLEET"),
    (FleetKind::WarFleet, "$LWARFLEET"),
    (FleetKind::OneShip, "$LONESHIP"),
];

fn cargo_slot_var(slot: usize) -> String {
    format!("$CARGOSLOTS[{slot}]")
}

fn cargo_amount_var(slot: usize) -> String {
    format!("$CARGOAMOUNTS[{slot}]")
}

fn cargo_slot_index(var: &str) -> Option<usize> {
    let rest = var.strip_prefix("$CARGOSLOTS[")?.strip_suffix(']')?;
    let index: usize = rest.parse().ok()?;
    (index < GLOBAL_CARGO_SLOTS).then_some(index)
}

fn cargo_amount_index(var: &str) -> Option<usize> {
    let rest = var.strip_prefix("$CARGOAMOUNTS[")?.strip_suffix(']')?;
    let index: usize = rest.parse().ok()?;
    (index < GLOBAL_CARGO_SLOTS).then_some(index)
}

fn global_toggle_var(toggle: GlobalRegionToggle) -> &'static str {
    match toggle {
        GlobalRegionToggle::RemoveNorthern => "$REMOVE_NORTHERN",
        GlobalRegionToggle::RemoveSouthern => "$REMOVE_SOUTHERN",
        GlobalRegionToggle::EnableNewWorld => "$ENABLENEWWORLD",
        GlobalRegionToggle::EnableTrelawney => "$ENABLETRELAWNEY",
        GlobalRegionToggle::EnableArctic => "$ENABLEARCTIC",
        GlobalRegionToggle::EnableAfrica => "$ENABLEAFRICA",
    }
}

/// Parameters of [`GlobalSettingsDialog::open`].
pub struct GlobalDialogParams<'a> {
    /// Owner window.
    pub parent: HWND,
    /// UI language (inventory texts, translated fleet labels).
    pub lang: Lang,
    /// Resource discovery (`res/` bitmaps).
    pub resources: &'a Resources,
    /// Writable app root for `EditorFiles\_tAll` lookups (slot counts, stack
    /// sizes, fleet maintenance).
    pub app_dir: PathBuf,
    /// Anno 1800 folder (`$GGANNOPATH`): `mods\<sorter>0GlobalStart` /
    /// `mods\<sorter>0Global` are read from here and saved here.
    pub game_dir: PathBuf,
    /// `$G_MODTOOL_FIRST` (`SORTER()` = `"_"` when true).
    pub modtool_first: bool,
    /// `TEXTFORID` dictionary for ship names in the fleet lists.
    pub texts: &'a GameTexts,
}

/// Non-blocking core of `CREATEGLOBALGUI` (F43, 65044–65471).
pub struct GlobalSettingsDialog {
    pub form: NativeForm,
    pub lang: Lang,
    resources: Resources,
    assets: TAllAssets,
    help_root: PathBuf,
    /// Game folder the start-options mod is read from / written to.
    pub game_dir: PathBuf,
    /// `$G_MODTOOL_FIRST` sort prefix for the saved mod folder.
    pub modtool_first: bool,
    /// `MAXSLOT` from `0Global\...\MaxGoodTransferAmount` (65053–65056).
    pub max_slot: u32,
    /// Whether the saved `0GlobalStart` mod was read and parsed.
    pub loaded: bool,
    /// Non-fatal load warnings from `load_global_start`.
    pub load_warnings: Vec<String>,
    /// 0 = trade fleet, 1 = war fleet, 2 = flagship (`$FLEETMODE`).
    pub fleet_mode: usize,
    /// Selected row of the current fleet list.
    pub selected_row: Option<usize>,
    pub done: bool,
    pub close_reason: GlobalClose,
    /// Last `STATUS(...)` string (`Saving...` / `Success.`).
    pub last_status: Option<String>,
    /// Result of the last successful `$BTSAVE`.
    pub save_outcome: Option<GlobalSaveOutcome>,
    /// Generated `<ModOps>` XML of the last successful `$BTSAVE`.
    pub saved_xml: Option<String>,
    requests: VecDeque<GlobalRequest>,
    notices: Vec<String>,
}

impl GlobalSettingsDialog {
    /// Build the F43 window, load `0GlobalStart`/`0Global` and bind the
    /// control state (`RESETGLOBAL` 65173 + `UPDATEGLOBAL` 65174 +
    /// `UPDATEMAINTENANCE` 65175 + the initial row click 65180).
    pub fn open(params: GlobalDialogParams<'_>) -> Result<Self, String> {
        let spec = form_data_extra::form("F43")
            .ok_or_else(|| "generated F43 (CREATEGLOBALGUI) form spec is missing".to_owned())?;
        let form = NativeForm::create(
            &spec.window,
            spec.controls,
            spec.menus,
            params.resources,
            params.lang,
            CreateOptions {
                position: None,
                owner: Some(params.parent),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(modal_position(spec.window.width, spec.window.height)),
            },
        )?;
        // Column widths 180/120/0 (65135–65149).
        for (_, list_var) in FLEET_LISTS {
            form.listview_set_column_width(list_var, 0, 180);
            form.listview_set_column_width(list_var, 1, 120);
            form.listview_set_column_width(list_var, 2, 0);
        }
        for slot in 0..GLOBAL_CARGO_SLOTS {
            form.set_image(
                &cargo_slot_var(slot),
                params.resources,
                "bt_empty_default.bmp",
            );
        }
        let load = load_global_start(&params.game_dir, params.modtool_first);
        let mut dialog = Self {
            form,
            lang: params.lang,
            resources: params.resources.clone(),
            assets: TAllAssets::new(&params.app_dir),
            help_root: dialog_help_root(&params.app_dir, params.resources),
            game_dir: params.game_dir,
            modtool_first: params.modtool_first,
            max_slot: load.max_slot,
            loaded: load.loaded,
            load_warnings: load.warnings,
            fleet_mode: 0,
            selected_row: None,
            done: false,
            close_reason: GlobalClose::WindowClosed,
            last_status: None,
            save_outcome: None,
            saved_xml: None,
            requests: VecDeque::new(),
            notices: Vec::new(),
        };
        dialog.apply_state(&load.state, params.texts);
        dialog.form.show();
        Ok(dialog)
    }

    /// `TAllAssets` lookup used for ship slot counts, item stack sizes and
    /// fleet maintenance.
    pub fn assets(&self) -> &TAllAssets {
        &self.assets
    }

    /// Current fleet kind (`$FLEETS[$FLEETMODE]`).
    pub fn current_kind(&self) -> FleetKind {
        FleetKind::ALL[self.fleet_mode % FleetKind::ALL.len()]
    }

    /// Current fleet list variable (`$LISTS[$FLEETMODE]`).
    pub fn current_list_var(&self) -> &'static str {
        FLEET_LISTS[self.fleet_mode % FLEET_LISTS.len()].1
    }

    /// Drain queued requests (for custom modal loops / tests).
    pub fn take_requests(&mut self) -> Vec<GlobalRequest> {
        self.requests.drain(..).collect()
    }

    /// Drain honest notices.
    pub fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }

    /// Remaining queued requests without draining (used by the wrapper after
    /// the modal loop).
    fn remaining_requests(&mut self) -> Vec<GlobalRequest> {
        self.requests.drain(..).collect()
    }

    fn fill_row(&self, list_var: &str, ship_guid: &str, cargo_string: &str, texts: &GameTexts) {
        let name = texts.text_for_id(ship_guid);
        self.form.listview_add_row(
            list_var,
            &[name, ship_guid.to_owned(), cargo_string.to_owned()],
        );
    }

    fn apply_state(&mut self, state: &GlobalSwitchState, texts: &GameTexts) {
        self.form
            .set_text("$FUNDS_EASY", &state.funds.easy.to_string());
        self.form
            .set_text("$FUNDS_MEDIUM", &state.funds.medium.to_string());
        self.form
            .set_text("$FUNDS_HARD", &state.funds.hard.to_string());
        for toggle in GLOBAL_REGION_TOGGLES {
            self.form
                .set_checked(global_toggle_var(toggle), toggle.get(state));
        }
        for (kind, list_var) in FLEET_LISTS {
            self.form.listview_clear(list_var);
            for row in &state.fleet(kind).rows {
                self.fill_row(list_var, &row.ship_guid, &row.cargo_string(), texts);
            }
        }
        self.fleet_mode = 0;
        self.update_fleet_visibility();
        self.clear_cargo_controls();
        self.selected_row = None;
        if self.form.listview_count("$LTRADINGFLEET") > 0 {
            // _GUICtrlListView_ClickItem($LTRADINGFLEET, 0) (65180): selects
            // row 0 and triggers the cargo-slot load.
            self.form.listview_select("$LTRADINGFLEET", 0);
            self.load_cargo_from_selected();
        }
        self.refresh_selection_state();
        self.update_maintenance();
    }

    fn clear_cargo_controls(&mut self) {
        for slot in 0..GLOBAL_CARGO_SLOTS {
            self.form.set_text(&cargo_slot_var(slot), "");
            self.form.set_text(&cargo_amount_var(slot), "");
            self.form.set_image(
                &cargo_slot_var(slot),
                &self.resources,
                "bt_empty_default.bmp",
            );
            self.form.set_enabled_var(&cargo_slot_var(slot), false);
            self.form.set_enabled_var(&cargo_amount_var(slot), false);
        }
    }

    fn update_fleet_visibility(&mut self) {
        let current = self.current_list_var();
        for (_, list_var) in FLEET_LISTS {
            self.form.set_visible_var(list_var, list_var == current);
        }
        let label = translate(self.lang, self.current_kind().label());
        self.form.set_text("$LLABEL", &label);
    }

    fn refresh_selection_state(&mut self) {
        let selected = self
            .form
            .listview_selected(self.current_list_var())
            .is_some();
        self.form.set_enabled_var("$BTDELSHIP", selected);
        self.form.set_enabled_var("$BTCLONESHIP", selected);
        let delete_image = if selected {
            "bt_delete.bmp"
        } else {
            "bt_delete_d.bmp"
        };
        // `bt_clone_d.bmp` is not shipped in res/; set_image keeps the previous
        // bitmap when the file is missing (the button is still disabled).
        let clone_image = if selected {
            "bt_clone.bmp"
        } else {
            "bt_clone_d.bmp"
        };
        self.form
            .set_image("$BTDELSHIP", &self.resources, delete_image);
        self.form
            .set_image("$BTCLONESHIP", &self.resources, clone_image);
    }

    /// `UPDATEMAINTENANCE` (65028–65043): sum `<ShipMaintenance><Maintenance>`
    /// for every ship in the current list and write `$GLOBALSHIPMAINTENANCE`.
    pub fn update_maintenance(&mut self) -> u32 {
        let list_var = self.current_list_var();
        let mut rows = Vec::new();
        for row in 0..self.form.listview_count(list_var) {
            rows.push(FleetRow::new(self.form.listview_cell(list_var, row, 1)));
        }
        let fleet = FleetList {
            kind: self.current_kind(),
            rows,
        };
        let total = update_maintenance(&fleet, |guid| self.assets.ship_maintenance(guid));
        self.form
            .set_text("$GLOBALSHIPMAINTENANCE", &total.to_string());
        total
    }

    /// Single click on a fleet row: clear/disable the eight cargo slots,
    /// enable `ItemContainer\SlotCount` slots and load the row's cargo pairs
    /// (65249–65282).
    fn load_cargo_from_selected(&mut self) {
        let list_var = self.current_list_var();
        let Some(row) = self.form.listview_selected(list_var) else {
            self.selected_row = None;
            self.clear_cargo_controls();
            return;
        };
        self.selected_row = Some(row);
        self.clear_cargo_controls();
        let ship_guid = self.form.listview_cell(list_var, row, 1);
        if let Some(slots) = self.assets.ship_slot_count(ship_guid.trim()) {
            let count = (slots as usize).min(GLOBAL_CARGO_SLOTS);
            for slot in 0..count {
                self.form.set_enabled_var(&cargo_slot_var(slot), true);
                self.form.set_enabled_var(&cargo_amount_var(slot), true);
            }
        }
        let cargo = self.form.listview_cell(list_var, row, 2);
        let parts: Vec<&str> = cargo.split(';').collect();
        let mut slot = 0usize;
        let mut index = 0usize;
        while index + 1 < parts.len() && slot < GLOBAL_CARGO_SLOTS {
            let product = parts[index].trim();
            let amount = parts[index + 1].trim();
            index += 2;
            if product.is_empty() {
                continue;
            }
            self.form.set_text(&cargo_slot_var(slot), product);
            self.form.set_text(&cargo_amount_var(slot), amount);
            slot += 1;
        }
    }

    /// Read the eight cargo slots/amount controls into a [`CargoEditor`]
    /// (`UPDATEGLOBALLV` input, 64923–64935).
    ///
    /// [`CargoEditor`]: modtool_features::settings::CargoEditor
    pub fn read_cargo_editor(&self) -> modtool_features::settings::CargoEditor {
        let mut editor = modtool_features::settings::CargoEditor::empty();
        for slot in 0..GLOBAL_CARGO_SLOTS {
            let product = self.form.text(&cargo_slot_var(slot));
            let amount_text = self.form.text(&cargo_amount_var(slot));
            if let Ok(amount) = amount_text.trim().parse::<u32>() {
                editor.set_slot(slot, Some(CargoEntry::new(product.trim(), amount)));
            }
        }
        editor
    }

    /// `UPDATEGLOBALLV` (64923–64935): recompute the selected row's cargo
    /// column from the eight slot/amount controls.
    pub fn update_selected_row_cargo(&mut self) -> String {
        let cargo = update_global_lv(&self.read_cargo_editor());
        let list_var = self.current_list_var();
        if let Some(row) = self.form.listview_selected(list_var) {
            self.form.listview_set_cell(list_var, row, 2, &cargo);
            self.selected_row = Some(row);
        }
        cargo
    }

    /// Clear one cargo slot (right-click in the source, 65186–65193).
    pub fn clear_cargo_slot(&mut self, slot: usize) -> bool {
        if slot >= GLOBAL_CARGO_SLOTS {
            return false;
        }
        self.form.set_text(&cargo_slot_var(slot), "");
        self.form.set_text(&cargo_amount_var(slot), "");
        self.form.set_image(
            &cargo_slot_var(slot),
            &self.resources,
            "bt_empty_default.bmp",
        );
        self.update_selected_row_cargo();
        true
    }

    fn is_item_guid(&self, guid: &str) -> bool {
        let Some(document) = self.assets.load_asset(guid) else {
            return false;
        };
        for values in document.descendants_named(document.root(), "Values") {
            for item in document.children_named(values, "Item") {
                if document.child(item, "MaxStackSize").is_some() {
                    return true;
                }
            }
        }
        false
    }

    /// Result of the `$CARGOSLOTS[n]` picker (`QUICKLOAD`, 65200–65225):
    /// store the chosen product GUID, set the default amount (item
    /// `MaxStackSize` or `MAXSLOT`), and refresh the selected row. With
    /// `fill_remaining` (Shift held, 65216–65222) the same product/amount is
    /// copied into slots `slot..8`.
    pub fn apply_cargo_pick(
        &mut self,
        slot: usize,
        product_guid: &str,
        fill_remaining: bool,
    ) -> bool {
        if slot >= GLOBAL_CARGO_SLOTS {
            return false;
        }
        let guid = product_guid.trim();
        if guid.is_empty() || !guid.bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
        let amount = if self.is_item_guid(guid) {
            self.assets.item_max_stack_size(guid)
        } else {
            self.max_slot
        };
        let amount_text = amount.to_string();
        let last = if fill_remaining {
            GLOBAL_CARGO_SLOTS - 1
        } else {
            slot
        };
        for target in slot..=last {
            self.form.set_text(&cargo_slot_var(target), guid);
            self.form.set_text(&cargo_amount_var(target), &amount_text);
            self.form.set_image(
                &cargo_slot_var(target),
                &self.resources,
                "bt_empty_default.bmp",
            );
        }
        self.update_selected_row_cargo();
        true
    }

    /// Result of the `$CARGOAMOUNTS[n]` prompt (`GETUSERVALUE`, 65226–65246):
    /// sanitise the entered amount (reject non-numeric/negative), clamp to the
    /// item stack size or `MAXSLOT`, write the amount button and refresh the
    /// selected row. `0` keeps the slot but drops its cargo pair from the row
    /// (`UPDATEGLOBALLV`'s `Int($AMOUNT) <> 0`).
    pub fn set_cargo_amount(&mut self, slot: usize, input: &str) -> bool {
        if slot >= GLOBAL_CARGO_SLOTS {
            return false;
        }
        let product = self.form.text(&cargo_slot_var(slot));
        let product = product.trim().to_owned();
        if product.is_empty() {
            return false;
        }
        let text = input.trim();
        let Ok(value) = text.parse::<i64>() else {
            return false;
        };
        if value < 0 {
            return false;
        }
        let max = if self.is_item_guid(&product) {
            self.assets.item_max_stack_size(&product)
        } else {
            self.max_slot
        };
        let clamped = value.min(i64::from(max)) as u32;
        self.form
            .set_text(&cargo_amount_var(slot), &clamped.to_string());
        self.update_selected_row_cargo();
        true
    }

    fn switch_fleet(&mut self) {
        // $BTSWITCHFLEET (65297–65318).
        self.fleet_mode = (self.fleet_mode + 1) % FleetKind::ALL.len();
        self.update_fleet_visibility();
        let list_var = self.current_list_var();
        self.selected_row = None;
        if self.form.listview_count(list_var) > 0 {
            self.form.listview_select(list_var, 0);
            // _GUICtrlListView_ClickItem($LISTS[$FLEETMODE], 0) (65317) loads
            // the cargo slots of the new selection.
            self.load_cargo_from_selected();
        } else {
            self.clear_cargo_controls();
        }
        self.refresh_selection_state();
        self.update_maintenance();
    }

    /// `RESETGLOBAL` (64936–64956) with the stale-cargo-slot fix: default
    /// funds, unchecked regions, default fleet rows, cleared/disabled cargo
    /// slots and no selection.
    pub fn reset_defaults(&mut self, texts: &GameTexts) {
        let defaults = reset_global();
        self.form
            .set_text("$FUNDS_EASY", &defaults.funds.easy.to_string());
        self.form
            .set_text("$FUNDS_MEDIUM", &defaults.funds.medium.to_string());
        self.form
            .set_text("$FUNDS_HARD", &defaults.funds.hard.to_string());
        for toggle in GLOBAL_REGION_TOGGLES {
            self.form
                .set_checked(global_toggle_var(toggle), toggle.get(&defaults));
        }
        for (kind, list_var) in FLEET_LISTS {
            self.form.listview_clear(list_var);
            for row in &defaults.fleet(kind).rows {
                self.fill_row(list_var, &row.ship_guid, &row.cargo_string(), texts);
            }
        }
        self.clear_cargo_controls();
        self.selected_row = None;
        self.refresh_selection_state();
        self.update_maintenance();
    }

    /// Answer to [`GlobalRequest::ConfirmReset`] (65320–65323).
    pub fn confirm_reset(&mut self, confirmed: bool, texts: &GameTexts) {
        if confirmed {
            self.reset_defaults(texts);
        }
    }

    /// Result of the `$BTADDSHIP` picker (`QUICKLOAD #_sShips`, 65330–65335):
    /// append `TEXTFORID(guid)|guid|` to the current fleet list.
    pub fn add_ship(&mut self, guid: &str, texts: &GameTexts) -> bool {
        let guid = guid.trim();
        if guid.is_empty() {
            return false;
        }
        let list_var = self.current_list_var();
        self.fill_row(list_var, guid, "", texts);
        self.update_maintenance();
        true
    }

    /// `$BTCLONESHIP` (65324–65329): duplicate the selected row.
    pub fn clone_selected(&mut self) -> bool {
        let list_var = self.current_list_var();
        let Some(row) = self.form.listview_selected(list_var) else {
            return false;
        };
        let cells = self.form.listview_cells(list_var, row, 3);
        if !cells.iter().any(|cell| !cell.is_empty()) {
            return false;
        }
        self.form.listview_add_row(list_var, &cells);
        self.update_maintenance();
        true
    }

    /// `$BTDELSHIP` (65336–65345): delete selected rows, select the neighbour
    /// row and refresh cargo editor/maintenance.
    pub fn delete_selected(&mut self) -> bool {
        let list_var = self.current_list_var();
        let sel = self.form.listview_selected(list_var).unwrap_or(0);
        self.form.listview_delete_selected(list_var);
        let count = self.form.listview_count(list_var);
        if count > 0 {
            let next = if sel < count { sel } else { count - 1 };
            self.form.listview_select(list_var, next);
            self.load_cargo_from_selected();
        } else {
            self.selected_row = None;
            self.clear_cargo_controls();
        }
        self.refresh_selection_state();
        self.update_maintenance();
        true
    }

    /// Rebuild the typed [`GlobalSwitchState`] from the live controls: funds
    /// and region checkboxes from their controls, fleet rows from the three
    /// ListViews (65426–65462).
    pub fn current_state(&self) -> GlobalSwitchState {
        let mut state = reset_global();
        state.funds.easy = parse_u32_text(&self.form.text("$FUNDS_EASY"));
        state.funds.medium = parse_u32_text(&self.form.text("$FUNDS_MEDIUM"));
        state.funds.hard = parse_u32_text(&self.form.text("$FUNDS_HARD"));
        for toggle in GLOBAL_REGION_TOGGLES {
            toggle.set(&mut state, self.form.is_checked(global_toggle_var(toggle)));
        }
        for (kind, list_var) in FLEET_LISTS {
            let mut rows = Vec::new();
            for row in 0..self.form.listview_count(list_var) {
                let guid = self.form.listview_cell(list_var, row, 1).trim().to_owned();
                if guid.is_empty() {
                    continue;
                }
                let cargo = modtool_features::settings::parse_cargo_string(
                    &self.form.listview_cell(list_var, row, 2),
                );
                rows.push(FleetRow::with_cargo(guid, cargo));
            }
            state.fleet_mut(kind).rows = rows;
        }
        state
    }

    /// `$BTSAVE` (65346–65465): validate the funds fields, rebuild the state
    /// and write `mods\<sorter>0GlobalStart\modtool.tag` + `assets.xml`
    /// (`write_mod`).
    pub fn save(&mut self) -> Result<GlobalSaveOutcome, SettingsError> {
        let saving = translate(self.lang, GLOBAL_SAVING_STATUS);
        crate::native::status(&saving, 0);
        self.last_status = Some(saving);
        for (var, label) in [
            ("$FUNDS_EASY", "Easy"),
            ("$FUNDS_MEDIUM", "Medium"),
            ("$FUNDS_HARD", "Hard"),
        ] {
            let text = self.form.text(var);
            if text.trim().parse::<u32>().is_err() {
                self.notices.push(format!(
                    "Invalid starting-funds value {text:?} for {label}; saved as 0."
                ));
            }
        }
        let state = self.current_state();
        let outcome = state.write_mod(&self.game_dir, self.modtool_first)?;
        self.saved_xml = Some(state.to_modops_xml());
        self.save_outcome = Some(outcome.clone());
        let success = translate(self.lang, GLOBAL_SUCCESS_STATUS);
        crate::native::status(&success, 2000);
        self.last_status = Some(success);
        Ok(outcome)
    }

    fn handle_click(&mut self, var: &'static str) {
        match var {
            "$BTSWITCHFLEET" => self.switch_fleet(),
            "$BTRESET" => self.requests.push_back(GlobalRequest::ConfirmReset),
            "$BTCLONESHIP" => {
                self.clone_selected();
            }
            "$BTADDSHIP" => self.requests.push_back(GlobalRequest::PickShip),
            "$BTDELSHIP" => {
                self.delete_selected();
            }
            "$BTSAVE" => {
                if let Err(error) = self.save() {
                    self.last_status = None;
                    self.notices
                        .push(format!("Saving the start options mod failed: {error}"));
                }
            }
            "$BTCLOSE" => {
                self.close_reason = GlobalClose::CloseButton;
                self.done = true;
            }
            "$BTHELPGLOBAL" => {
                let target =
                    help_target(&self.help_root, ui_language(self.lang), GLOBAL_HELP_ANCHOR);
                self.requests.push_back(GlobalRequest::ShowHelp(target));
            }
            other => {
                if let Some(slot) = cargo_slot_index(other) {
                    if self.form.is_enabled_var(other) {
                        self.requests.push_back(GlobalRequest::PickCargo { slot });
                    }
                } else if let Some(slot) = cargo_amount_index(other) {
                    if self.form.is_enabled_var(other) {
                        self.requests
                            .push_back(GlobalRequest::EditCargoAmount { slot });
                    }
                }
            }
        }
    }

    /// Feed one UI event. Returns `true` when the dialog finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.close_reason = GlobalClose::WindowClosed;
                self.done = true;
                true
            }
            UiEvent::Destroyed { window } if window == hwnd => {
                self.done = true;
                true
            }
            UiEvent::Key { vk, .. } if vk == VK_ESCAPE => {
                self.close_reason = GlobalClose::WindowClosed;
                self.done = true;
                true
            }
            UiEvent::ContextMenu { window, target } if window == hwnd => {
                // Right-click on a cargo slot clears it (65184–65196).
                if let Some(var) = self.form.var_by_hwnd(target as HWND)
                    && let Some(slot) = cargo_slot_index(var)
                {
                    self.clear_cargo_slot(slot);
                }
                false
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                if self.form.kind_by_control_id(id) == Some(Kind::ListView)
                    && let Some(var) = self.form.var_by_control_id(id)
                    && var == self.current_list_var()
                {
                    match code as i32 {
                        LVN_ITEMCHANGING | LVN_ITEMCHANGED => self.refresh_selection_state(),
                        NM_CLICK => {
                            // $IDDBLCLK = 2 (45101) → load the cargo slots.
                            self.load_cargo_from_selected();
                            self.refresh_selection_state();
                        }
                        _ => {}
                    }
                }
                false
            }
            UiEvent::Command { window, id, code } if window == hwnd => {
                if code == EN_CHANGE {
                    // Funds inputs are read on save; the source has no
                    // EN_CHANGE case for F43.
                    return false;
                }
                if !is_item_click(code) {
                    return false;
                }
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                self.handle_click(var);
                self.done
            }
            _ => false,
        }
    }
}

impl ModalDialog for GlobalSettingsDialog {
    type Request = GlobalRequest;

    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn is_done(&self) -> bool {
        self.done
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        Self::handle_event(self, event)
    }

    fn take_request(&mut self) -> Option<Self::Request> {
        self.requests.pop_front()
    }

    fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }
}

fn parse_u32_text(text: &str) -> u32 {
    text.trim().parse::<u32>().unwrap_or(0)
}

/// Options of the blocking F43 helper [`open_global_settings`].
pub struct GlobalSettingsOptions<'a> {
    /// Owner window.
    pub parent: HWND,
    /// UI language.
    pub lang: Lang,
    /// Resource discovery.
    pub resources: &'a Resources,
    /// Writable app root (`EditorFiles\_tAll`).
    pub app_dir: PathBuf,
    /// Anno 1800 game folder (`$GGANNOPATH`).
    pub game_dir: PathBuf,
    /// `$G_MODTOOL_FIRST` (`SORTer()` prefix `"_"`).
    pub modtool_first: bool,
    /// `TEXTFORID` dictionary; `None` loads from `resources` for `lang`
    /// (empty dictionary when no game texts are found).
    pub texts: Option<&'a GameTexts>,
    /// Optional confirmation hook for `$BTRESET` (default: native
    /// `MessageBoxW` YES/NO).
    pub confirm: Option<&'a dyn Fn(&str) -> bool>,
    /// Test/evidence helper: close the dialog after this many milliseconds.
    pub auto_close_ms: Option<u64>,
}

impl<'a> GlobalSettingsOptions<'a> {
    /// Default options (`modtool_first = true`, texts loaded from resources).
    pub fn new(
        parent: HWND,
        lang: Lang,
        resources: &'a Resources,
        app_dir: impl Into<PathBuf>,
        game_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            parent,
            lang,
            resources,
            app_dir: app_dir.into(),
            game_dir: game_dir.into(),
            modtool_first: true,
            texts: None,
            confirm: None,
            auto_close_ms: None,
        }
    }
}

/// Result of the modal F43 dialog.
pub struct GlobalOutcome {
    /// Final start-options state rebuilt from the controls.
    pub state: GlobalSwitchState,
    /// Result of `$BTSAVE` when it was pressed.
    pub save: Option<GlobalSaveOutcome>,
    /// How the dialog ended.
    pub close_reason: GlobalClose,
    /// Requests not consumed by the modal loop.
    pub requests: Vec<GlobalRequest>,
    /// Honest notices shown (and recorded) during the dialog.
    pub notices: Vec<String>,
    /// Last status string (`Saving...` / `Success.`).
    pub last_status: Option<String>,
}

/// Blocking modal `CREATEGLOBALGUI` (F43, 65044–65471).
pub fn open_global_settings(options: GlobalSettingsOptions<'_>) -> Result<GlobalOutcome, String> {
    let GlobalSettingsOptions {
        parent,
        lang,
        resources,
        app_dir,
        game_dir,
        modtool_first,
        texts,
        confirm,
        auto_close_ms,
    } = options;
    let loaded_texts: GameTexts;
    let texts: &GameTexts = match texts {
        Some(texts) => texts,
        None => {
            loaded_texts = resources.load_texts(lang).unwrap_or_default();
            &loaded_texts
        }
    };
    let mut dialog = GlobalSettingsDialog::open(GlobalDialogParams {
        parent,
        lang,
        resources,
        app_dir,
        game_dir,
        modtool_first,
        texts,
    })?;
    let mut help_panel: Option<crate::html_ui::HtmlPanel> = None;
    let dialog_hwnd = dialog.form.hwnd;
    let mut show_notice = |notice: &str| {
        message_box(dialog_hwnd, notice, MESSAGE_TITLE, 0x40);
    };
    let notices = run_modal(
        &mut dialog,
        parent,
        auto_close_ms,
        &mut help_panel,
        &mut show_notice,
        |dialog, request, help_panel| match request {
            GlobalRequest::ConfirmReset => {
                let prompt = translate(lang, GLOBAL_RESET_CONFIRM);
                let confirmed = match confirm {
                    Some(confirm) => confirm(&prompt),
                    None => confirm_yes_no(dialog.form.hwnd, &prompt),
                };
                dialog.confirm_reset(confirmed, texts);
                None
            }
            GlobalRequest::ShowHelp(target) => {
                show_help_target_panel(help_panel, &target, dialog.form.hwnd, lang, resources).err()
            }
            other => global_request_notice(&other),
        },
    );
    let state = dialog.current_state();
    Ok(GlobalOutcome {
        state,
        save: dialog.save_outcome.clone(),
        close_reason: dialog.close_reason,
        requests: dialog.remaining_requests(),
        notices,
        last_status: dialog.last_status.clone(),
    })
}

// ===========================================================================
// F16 `INILOAD` — first-run configuration dialog (55108–55397)
// ===========================================================================

/// `$BTGER`/`$BTENG` caption set (55352–55386).
struct IniLoadStrings {
    top: &'static str,
    user: &'static str,
    path: &'static str,
    exit: &'static str,
    models: &'static str,
    quality: &'static str,
    radios: [&'static str; 6],
    ger_image: &'static str,
    eng_image: &'static str,
}

const INI_LOAD_DE: IniLoadStrings = IniLoadStrings {
    top: "Sprache wählen",
    user: "Benutzer",
    path: "Anno 1800 Spiele-Ordner",
    exit: "Ende",
    models: "3D-Modelle",
    quality: "Qualität der Texturen",
    radios: [
        "Am besten, ~20.2 GB, ~5:00 Minuten",
        "Sehr gut, ~7.5 GB, ~4:00 Minuten",
        "Gut, ~4.2 GB, ~3:30 Minuten",
        "Mäßig, ~3.2 GB, ~3:00 Minuten",
        "Schlecht, ~3.0 GB, ~2:45 Minuten",
        "Keine Texturen, ~1.8 GB, ~2:30 Minuten",
    ],
    ger_image: "bt_ger_big_sel.jpg",
    eng_image: "bt_eng_big.jpg",
};

const INI_LOAD_EN: IniLoadStrings = IniLoadStrings {
    top: "Language Selector",
    user: "User name",
    path: "Anno 1800 game folder",
    exit: "Exit",
    models: "3D-Models",
    quality: "Texture quality",
    radios: [
        "Best, ~20.2 GB, ~5:00 minutes",
        "Very good, ~7.5 GB, ~4:00 minutes",
        "Good, ~4.2 GB, ~3:30 minutes",
        "Average, ~3.2 GB, ~3:00 minutes",
        "Bad, ~3.0 GB, ~2:45 minutes",
        "No textures, ~1.8 GB, ~2:30 minutes",
    ],
    ger_image: "bt_ger_big.jpg",
    eng_image: "bt_eng_big_sel.jpg",
};

static INI_LOAD_SPECS: OnceLock<Box<[ControlSpec]>> = OnceLock::new();

/// F16 control table with the creation-time properties restored that the
/// generated table dropped (conditional block `If $FILE = -1 Or
/// ISPRESSED(11)`): `$LBTOP` heading style, Bookman fonts, green Start button
/// and the initial language flag bitmaps. See the module docs deviation 1–2.
fn ini_load_specs() -> &'static [ControlSpec] {
    let specs: &'static [ControlSpec] = INI_LOAD_SPECS.get_or_init(|| {
        let base = form_data_extra::form("F16").expect("generated F16 form spec");
        let mut controls: Vec<ControlSpec> = base.controls.to_vec();
        let bookman = |pt: f32, weight: u16| FontSpec::new(pt, weight, BOOKMAN);
        for control in &mut controls {
            match control.instance {
                // $LBTOP: GUICtrlSetColor($COL_YELLOW), GUICtrlSetBkColor(
                // $GUI_BKCOLOR_TRANSPARENT), GUICtrlSetFont(20, 800, 0,
                // $G_LVFONT) (55266–55269).
                "F16-I0010" => {
                    control.var = "$LBTOP";
                    control.fg = COL_YELLOW;
                    control.bg = -2;
                    control.font = bookman(20.0, 800);
                }
                // $BTGER / $BTENG initial bitmaps (55311–55312).
                "F16-I0011" => control.image = "bt_ger_big_sel.jpg",
                "F16-I0012" => control.image = "bt_eng_big.jpg",
                // Controls created after GUISetFont(12, $FW_NORMAL, 0,
                // $G_LVFONT) (55273).
                "F16-I0013" | "F16-I0014" | "F16-I0015" | "F16-I0016" | "F16-I0017"
                | "F16-I0018" | "F16-I0019" | "F16-I0020" | "F16-I0021" => {
                    control.font = bookman(12.0, 400);
                }
                // $LBMODELTITLE1: GUICtrlSetFont(20, 800, 0, $G_LVFONT)
                // (55287).
                "F16-I0022" => control.font = bookman(20.0, 800),
                // $LBMODELTITLE2: GUICtrlSetFont(12, 200, 0, $G_LVFONT)
                // (55290).
                "F16-I0023" => control.font = bookman(12.0, 200),
                // $RB0..$RB5: GUICtrlSetFont(10, 200, 0, $G_LVFONT)
                // (55293–55308).
                "F16-I0024" | "F16-I0025" | "F16-I0026" | "F16-I0027" | "F16-I0028"
                | "F16-I0029" => control.font = bookman(10.0, 200),
                _ => {}
            }
            if control.instance == "F16-I0020" {
                // $BTSTART_LANG: GUICtrlSetBkColor($COL_GREEN) (55283).
                control.bg = COL_GREEN as i32;
            }
        }
        controls.into_boxed_slice()
    });
    specs
}

fn radio_var(index: usize) -> String {
    format!("$RB{index}")
}

/// What an F16 request needs from the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IniLoadRequest {
    /// `$BTPATH` (55322–55332): `SELECTANNOPATH($LANGSELECTORGUI)` folder
    /// picker; call [`IniLoadDialog::apply_anno_path_choice`] with the chosen
    /// folder.
    BrowseAnnoPath,
}

/// Result of the F16 first-run dialog.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum IniLoadOutcome {
    /// Config file existed and Ctrl was not held (`should_show_setup` false):
    /// `INILOAD` continues without the dialog.
    Skipped {
        /// Loaded configuration.
        settings: Settings,
        /// `first_run_due(app_dir)` at return time (`$G_FIRST_RUN`,
        /// `_STARTUP` 43059–43064).
        welcome_due: bool,
    },
    /// `$BTSTART_LANG` (55333–55351): configuration saved to
    /// `AssetEditor.ini`.
    Started {
        /// Configuration written by `INISAVE`.
        settings: Settings,
        /// Result of writing `AssetEditor.ini`.
        save: SaveOutcome,
        /// `$G_TEXTURE_QUALITY` for the following RDA extraction (not
        /// persisted).
        texture_quality: TextureQuality,
        /// `source_xml\assets.xml` is missing: `RDAEXTRACTFILE()` follows
        /// (55390–55392).
        needs_extraction: bool,
        /// `first_run_due(app_dir)` at return time; when true show the
        /// `#welcome` help page (`welcome_if_due`).
        welcome_due: bool,
    },
    /// `$BTEXIT` (55320–55321): the original terminates the process; the
    /// caller decides whether to exit.
    Exit,
    /// `WM_CLOSE` / Esc / destroyed without Start.
    Closed,
}

impl IniLoadOutcome {
    /// Configuration carried by `Skipped`/`Started`.
    pub fn settings(&self) -> Option<&Settings> {
        match self {
            IniLoadOutcome::Skipped { settings, .. } | IniLoadOutcome::Started { settings, .. } => {
                Some(settings)
            }
            _ => None,
        }
    }

    /// `$G_FIRST_RUN` / welcome-page due flag.
    pub fn welcome_due(&self) -> bool {
        match self {
            IniLoadOutcome::Skipped { welcome_due, .. }
            | IniLoadOutcome::Started { welcome_due, .. } => *welcome_due,
            _ => false,
        }
    }
}

/// Result of the blocking F16 helper [`open_ini_load`].
pub struct IniLoadResult {
    /// Dialog outcome.
    pub outcome: IniLoadOutcome,
    /// Honest notices shown (e.g. INISAVE failed).
    pub notices: Vec<String>,
}

/// Non-blocking core of the `INILOAD` first-run dialog (F16, 55258–55388).
pub struct IniLoadDialog {
    pub form: NativeForm,
    /// Dialog state (`FirstRunSetup`): language, game language, path, user,
    /// base GUID input and texture quality.
    pub setup: FirstRunSetup,
    /// Writable app root: `AssetEditor.ini`, `source_xml\assets.xml`.
    pub app_dir: PathBuf,
    base_settings: Settings,
    resources: Resources,
    pub done: bool,
    pub outcome: Option<IniLoadOutcome>,
    requests: VecDeque<IniLoadRequest>,
    notices: Vec<String>,
}

impl IniLoadDialog {
    /// Build the F16 window (55263–55315) and bind `setup`.
    pub fn open(
        resources: &Resources,
        lang: Lang,
        parent: HWND,
        app_dir: &Path,
        base_settings: Settings,
        setup: FirstRunSetup,
    ) -> Result<Self, String> {
        let base = form_data_extra::form("F16")
            .ok_or_else(|| "generated F16 (INILOAD) form spec is missing".to_owned())?;
        let form = NativeForm::create(
            &base.window,
            ini_load_specs(),
            base.menus,
            resources,
            lang,
            CreateOptions {
                position: None,
                owner: Some(parent),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(modal_position(base.window.width, base.window.height)),
            },
        )?;
        let mut dialog = Self {
            form,
            setup,
            app_dir: app_dir.to_path_buf(),
            base_settings,
            resources: resources.clone(),
            done: false,
            outcome: None,
            requests: VecDeque::new(),
            notices: Vec::new(),
        };
        dialog
            .form
            .set_text("$IPATH_LANG", &dialog.setup.game_path.to_string_lossy());
        dialog.form.set_text("$IUSER", &dialog.setup.user_name);
        dialog
            .form
            .set_text("$IBASE_LANG", &dialog.setup.base_guid_input);
        dialog.set_texture_quality_checks();
        dialog.apply_language_texts();
        dialog.validate_first_run();
        dialog.form.show();
        Ok(dialog)
    }

    /// Drain queued requests (for custom modal loops / tests).
    pub fn take_requests(&mut self) -> Vec<IniLoadRequest> {
        self.requests.drain(..).collect()
    }

    /// Drain honest notices.
    pub fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }

    /// Language used for the folder picker title (`GUI_TRANSLATE("Point to
    /// your Anno 1800 gamefolder")`, 64904).
    pub fn picker_title(&self) -> String {
        translate(self.setup.language, "Point to your Anno 1800 gamefolder")
    }

    fn set_texture_quality_checks(&mut self) {
        for (index, quality) in TextureQuality::ALL.into_iter().enumerate() {
            self.form
                .set_checked(&radio_var(index), self.setup.texture_quality == quality);
        }
    }

    fn apply_language_texts(&mut self) {
        let strings = if self.setup.language == Language::German {
            &INI_LOAD_DE
        } else {
            &INI_LOAD_EN
        };
        self.form.set_text("$LBTOP", strings.top);
        self.form.set_text("$LBUSER", strings.user);
        self.form.set_text("$LBPATH", strings.path);
        self.form.set_text("$BTEXIT", strings.exit);
        self.form.set_text("$LBMODELTITLE1", strings.models);
        self.form.set_text("$LBMODELTITLE2", strings.quality);
        for (index, text) in strings.radios.iter().enumerate() {
            self.form.set_text(&radio_var(index), text);
        }
        self.form
            .set_image("$BTGER", &self.resources, strings.ger_image);
        self.form
            .set_image("$BTENG", &self.resources, strings.eng_image);
    }

    /// `LANGVALID()` (55008–55036) without `$CTRL`: read the path, user name
    /// and base GUID input, truncate a too-long GUID, colour both fields and
    /// enable/disable `$BTSTART_LANG`.
    pub fn validate_first_run(&mut self) -> FirstRunValidation {
        self.setup.game_path = PathBuf::from(self.form.text("$IPATH_LANG"));
        self.setup.base_guid_input = self.form.text("$IBASE_LANG");
        self.setup.user_name = self.form.text("$IUSER");
        let mut validation = self.setup.validate();
        if validation.base_guid.truncated {
            self.form
                .set_text("$IBASE_LANG", &validation.base_guid.normalized);
            self.setup.base_guid_input = validation.base_guid.normalized.clone();
            validation = self.setup.validate();
        }
        self.form.set_bk_color_var(
            "$IPATH_LANG",
            Some(if validation.game_folder_ok {
                COL_GREEN
            } else {
                COL_RED
            }),
        );
        self.form.set_bk_color_var(
            "$IBASE_LANG",
            Some(if validation.base_guid.valid {
                COL_GREEN
            } else {
                COL_RED
            }),
        );
        self.form
            .set_enabled_var("$BTSTART_LANG", validation.can_start);
        validation
    }

    /// Texture-quality radio selection (55292–55309, 55336–55348).
    pub fn select_texture_quality(&mut self, quality: TextureQuality) {
        self.setup.texture_quality = quality;
        self.set_texture_quality_checks();
    }

    /// `$BTGER`/`$BTENG` (55352–55386): switch UI + game language and update
    /// all captions and flag bitmaps.
    pub fn switch_language(&mut self, language: Language) {
        self.setup.set_ui_language(language);
        self.apply_language_texts();
    }

    /// `$BTPATH` result (`SELECTANNOPATH`, 64903–64914 / 55322–55332):
    /// accepted → field updated, green, Start state revalidated; invalid →
    /// field cleared, red, Start disabled; cancelled → unchanged.
    pub fn apply_anno_path_choice(&mut self, selected: Option<&Path>) {
        match self.setup.select_anno_path(selected) {
            AnnoPathSelection::Accepted => {
                self.form
                    .set_text("$IPATH_LANG", &self.setup.game_path.to_string_lossy());
                self.validate_first_run();
            }
            AnnoPathSelection::InvalidFolder => {
                self.form.set_text("$IPATH_LANG", "");
                self.validate_first_run();
            }
            AnnoPathSelection::Cancelled => {}
        }
    }

    /// `$BTSTART_LANG` (55333–55351): validate, apply `FirstRunSetup::apply`
    /// and save `AssetEditor.ini` (`INISAVE`).
    pub fn start(&mut self) -> bool {
        let validation = self.validate_first_run();
        if !validation.can_start {
            return false;
        }
        let started = match self.setup.apply(self.base_settings.clone()) {
            Ok(started) => started,
            Err(error) => {
                self.notices.push(format!("Cannot start: {error}"));
                return false;
            }
        };
        let mut settings = started.settings;
        match settings.save(&self.app_dir) {
            Ok(save) => {
                let needs_extraction = !AppPaths::new(&self.app_dir).assets_xml().is_file();
                let welcome_due = first_run_due(&self.app_dir);
                self.outcome = Some(IniLoadOutcome::Started {
                    settings,
                    save,
                    texture_quality: started.texture_quality,
                    needs_extraction,
                    welcome_due,
                });
                self.done = true;
                true
            }
            Err(error) => {
                self.notices.push(format!("INISAVE failed: {error}"));
                false
            }
        }
    }

    fn close(&mut self, outcome: IniLoadOutcome) {
        if !self.done {
            self.outcome = Some(outcome);
            self.done = true;
        }
    }

    /// Feed one UI event. Returns `true` when the dialog finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.close(IniLoadOutcome::Closed);
                true
            }
            UiEvent::Destroyed { window } if window == hwnd => {
                self.close(IniLoadOutcome::Closed);
                true
            }
            UiEvent::Key { vk, .. } if vk == VK_ESCAPE => {
                self.close(IniLoadOutcome::Closed);
                true
            }
            UiEvent::Key { vk, .. } if vk == VK_RETURN => {
                // $BTSTART_LANG has $BS_DEFPUSHBUTTON (55282).
                if !self.done && self.form.is_enabled_var("$BTSTART_LANG") {
                    self.start();
                }
                self.done
            }
            UiEvent::Command { window, id, code } if window == hwnd => {
                // LANGWATCHDOG: EN_CHANGE in $LANGSELECTORGUI → LANGVALID()
                // (45364–45368).
                if code == EN_CHANGE {
                    if !self.done {
                        self.validate_first_run();
                    }
                    return false;
                }
                if !is_item_click(code) {
                    return false;
                }
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match var {
                    "$BTGER" => self.switch_language(Language::German),
                    "$BTENG" => self.switch_language(Language::English),
                    "$BTPATH" => self.requests.push_back(IniLoadRequest::BrowseAnnoPath),
                    "$BTEXIT" => self.close(IniLoadOutcome::Exit),
                    "$BTSTART_LANG" => {
                        if self.form.is_enabled_var("$BTSTART_LANG") {
                            self.start();
                        }
                    }
                    "$RB0" => self.select_texture_quality(TextureQuality::Best),
                    "$RB1" => self.select_texture_quality(TextureQuality::VeryGood),
                    "$RB2" => self.select_texture_quality(TextureQuality::Good),
                    "$RB3" => self.select_texture_quality(TextureQuality::Average),
                    "$RB4" => self.select_texture_quality(TextureQuality::Bad),
                    "$RB5" => self.select_texture_quality(TextureQuality::NoTextures),
                    _ => {}
                }
                self.done
            }
            _ => false,
        }
    }
}

impl ModalDialog for IniLoadDialog {
    type Request = IniLoadRequest;

    fn form(&self) -> &NativeForm {
        &self.form
    }

    fn is_done(&self) -> bool {
        self.done
    }

    fn handle_event(&mut self, event: UiEvent) -> bool {
        Self::handle_event(self, event)
    }

    fn take_request(&mut self) -> Option<Self::Request> {
        self.requests.pop_front()
    }

    fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }
}

/// Options of the blocking F16 helper [`open_ini_load`].
pub struct IniLoadOptions<'a> {
    /// Owner window.
    pub parent: HWND,
    /// Form language (inventory/tooltip language).
    pub lang: Lang,
    /// Resource discovery.
    pub resources: &'a Resources,
    /// Writable app root: `AssetEditor.ini`, `new_mods`,
    /// `new_mods_packages`, `source_xml\assets.xml`.
    pub app_dir: PathBuf,
    /// `ISPRESSED(11)`: force the first-run dialog even when `AssetEditor.ini`
    /// exists (55258).
    pub ctrl_held: bool,
    /// Pre-loaded configuration (`None` loads `<app_dir>\AssetEditor.ini`).
    pub settings: Option<Settings>,
    /// Pre-built setup state (`None` resolves via registry / env / config).
    pub setup: Option<FirstRunSetup>,
    /// Test/evidence helper: close the dialog after this many milliseconds.
    pub auto_close_ms: Option<u64>,
}

impl<'a> IniLoadOptions<'a> {
    /// Default options: load `<app_dir>\AssetEditor.ini`, registry/env game
    /// path detection, no Ctrl override.
    pub fn new(
        parent: HWND,
        lang: Lang,
        resources: &'a Resources,
        app_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            parent,
            lang,
            resources,
            app_dir: app_dir.into(),
            ctrl_held: false,
            settings: None,
            setup: None,
            auto_close_ms: None,
        }
    }
}

/// Blocking modal `INILOAD` first-run dialog (F16, 55108–55397).
///
/// When `AssetEditor.ini` exists and `ctrl_held` is false the dialog is not
/// shown and [`IniLoadOutcome::Skipped`] is returned. On `$BTSTART_LANG` the
/// configuration is saved to `AssetEditor.ini` and the outcome carries the
/// texture quality (`RDAEXTRACTFILE`) and `welcome_due` (`SHOWFIRSTRUN`).
pub fn open_ini_load(options: IniLoadOptions<'_>) -> Result<IniLoadResult, String> {
    let IniLoadOptions {
        parent,
        lang,
        resources,
        app_dir,
        ctrl_held,
        settings,
        setup,
        auto_close_ms,
    } = options;
    let (base_settings, setup, needs_setup) = match settings {
        Some(settings) => {
            let existed = AppPaths::new(&app_dir).config_file().is_file();
            let setup = setup.unwrap_or_else(|| FirstRunSetup::from_settings(&settings));
            (settings, setup, should_show_setup(existed, ctrl_held))
        }
        None => {
            let load =
                Settings::load(&app_dir).map_err(|error| format!("INILOAD failed: {error}"))?;
            let setup = setup.unwrap_or_else(|| {
                FirstRunSetup::from_load(&load, &Win32Registry, &|name| std::env::var(name).ok())
            });
            (load.settings, setup, load.report.needs_setup(ctrl_held))
        }
    };
    if !needs_setup {
        return Ok(IniLoadResult {
            outcome: IniLoadOutcome::Skipped {
                settings: base_settings,
                welcome_due: first_run_due(&app_dir),
            },
            notices: Vec::new(),
        });
    }
    let mut dialog = IniLoadDialog::open(resources, lang, parent, &app_dir, base_settings, setup)?;
    let mut help_panel: Option<crate::html_ui::HtmlPanel> = None;
    let dialog_hwnd = dialog.form.hwnd;
    let mut show_notice = |notice: &str| {
        message_box(dialog_hwnd, notice, MESSAGE_TITLE, 0x40);
    };
    let notices = run_modal(
        &mut dialog,
        parent,
        auto_close_ms,
        &mut help_panel,
        &mut show_notice,
        |dialog, request, _help_panel| match request {
            IniLoadRequest::BrowseAnnoPath => {
                let title = dialog.picker_title();
                let selected = open_folder_dialog(dialog.form.hwnd, &title);
                dialog.apply_anno_path_choice(selected.as_deref());
                None
            }
        },
    );
    let outcome = dialog.outcome.take().unwrap_or(IniLoadOutcome::Closed);
    Ok(IniLoadResult { outcome, notices })
}
