//! Native Win32 port of the `CREATEEFFECTLISTGUI` effect-list dialog (F48).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! unchanged in 5.55). Line ranges below refer to that file.
//!
//! | AutoIt function | Lines | Rust |
//! |---|---|---|
//! | `CREATEEFFECTLISTGUI` | 68123–68267 | [`EffectListDialog`], [`EffectListOptions`], [`effect_list_dialog`] |
//! | `$BTADDTOLIST` | 68170–68185 | [`EffectListDialog::add_objects`] |
//! | `$BTPEEKLIST` | 68186–68188 | [`EffectListDialog::peek`], [`EffectListDialog::peek_guids`] (shared [`peek_guids_choice`]) |
//! | `$BTDELFROMLIST` / `$BTCLEARLIST` | 68189–68192 | ListView delete-selected / clear |
//! | `$BTADDLIST` | 68193–68214 | [`EffectListDialog::add_effect_lists`] |
//! | `$BTLOADLIST` | 68215–68240 | [`EffectListDialog::load_effect_list`] |
//! | `$BTSAVELIST` | 68241–68259 | [`EffectListDialog::save_list`], [`EffectListDialog::create_effect_list`] |
//! | `$BTCLOSELIST` | 68260–68264 | Close / `Esc` / window close → `None` |
//! | `EFFECTLISTTOARRAY` | 68054–68122 | [`EffectListDialog::create_effect_list`] (`effect_list_asset`, `validate_export_modops`, `package_mod`) |
//! | `GETOBJ` (row columns) | 47188–47264 | [`EffectListDialog::add_object_row`] (TEXTFORID, region, rarity) |
//! | `TRACELISTFROMLV` / `TRACELISTRECURSE` | 53011–53033 / 52996–53010 | [`trace_guid_rows`], [`EffectListDialog::peek_guids`] |
//! | Item `$BTPEEK` | 73012–73014 | [`peek_guids_choice`], [`peek_list_rows`] |
//! | `CHECKINGREDIENTS` `$BTPEEK` (Farm/Factory/Public) | 66897–66899 | [`peek_guids_choice`], [`peek_list_rows`] |
//! | Item `$BTBOOSTER`/`$TABREFRESH` trace (no dialog) | 73061 | [`trace_guid_rows`] over all rows |
//! | `QUICKCHOICE` read-only contents dialog | 45681–45827 | [`peek_guids_choice`] (via `QuickChoice`) |
//! | `CREATEWINDOW` chrome | 67711–67732 | generated F48 table (`form_data_extra::form("F48")`) |
//!
//! The dialog is the 362×362 frameless layered popup at the main-shell centre
//! (`(1600-362)/2 = 619`, `(692-362)/2 = 165`): `CREATEWINDOW` chrome plus the
//! extra `top_clear` picture (68130), the yellow 20 pt "New Effect List"
//! label, eight tooltip icon buttons (`$BTADDTOLIST` 16, `$BTADDLIST` 46,
//! `$BTLOADLIST` 76, `$BTSAVELIST` 106, `$BTPEEKLIST` 160, `$BTDELFROMLIST`
//! 212, `$BTCLEARLIST` 242, all at y = 322, 24×24), `$BTCLOSELIST` "Close"
//! (270, 322, 76, 25) and the `$LVITEMLIST` ListView "Name|Type|GUID"
//! (16, 56, 330, 264; `LVS_REPORT|LVS_SHOWSELALWAYS|LVS_SORTASCENDING`,
//! column 0 = 200, 9 pt Bookman, `$COL_BACKCOLOR`).
//!
//! # Behaviour
//!
//! * `$BTADDTOLIST` — `QUICKLOAD("", "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;
//!   _tFactoriesMODs;_tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs", 1, 1,
//!   $PARENT, 1, 1)`: each `name->guid` result becomes a row
//!   `TEXTFORID(guid) | region (or "LIST") | guid` (68171–68184).
//! * `$BTADDLIST` — `QUICKLOAD("", "#_lEffects", 1, 1, $PARENT)`: effect-list
//!   files in `EditorFiles/_lEffects/<guid> *.xml` (else `_lEffectsMODs/`)
//!   are added as rows with `TEXTFORID(guid)` / filename fallback and region
//!   (or "LIST") (68194–68214).
//! * `$BTLOADLIST` — `QUICKLOAD("", "#_lEffects", -1, 0, $PARENT)`: one
//!   effect-list file is loaded and every `//EffectTargetGUIDs/Item/GUID`
//!   becomes a row `TEXTFORID(target) | rarity (or "LIST") | target`
//!   (68216–68240).
//! * `$BTPEEKLIST` — traces the selected rows (or all rows when nothing is
//!   selected) through `_lEffects` recursively and shows the leaf GUIDs in
//!   the read-only `QUICKCHOICE("Target list", "Contents", …)` dialog
//!   (68187–68188, 52996–53033). The trace and the dialog are also exposed as
//!   standalone helpers ([`trace_guid_rows`], [`peek_guids_choice`],
//!   [`peek_list_rows`]) for the editor `$BTPEEK` arms — see
//!   [Standalone peek helpers](#standalone-peek-helpers).
//! * `$BTDELFROMLIST` / `$BTCLEARLIST` delete selected rows / clear the list.
//! * `$BTSAVELIST` — collects the GUID column, asks `GETUSERVALUE("List
//!   Name")`, writes a new `lst_<clean>` mod folder (`EFFECTLISTTOARRAY`):
//!   `assets.xml` with `<ModOp GUID="6000018" Type="AddNextSibling">` and the
//!   `ItemEffectTargetPool` asset (`effect_list_asset`), validated by
//!   `validate_export_modops` and packaged by `package_mod` (`modtool.tag`
//!   content type `Effect list`, `SAVELANGUAGES` texts for the new GUID),
//!   closes the dialog and returns the new GUID.
//! * `$BTCLOSELIST` closes the dialog and returns 0 (`None`).
//!
//! # Fixed legacy defects / deviations
//!
//! 1. **`$BS_BITMAP` on the text button `$BTCLOSELIST`** (68159): the source
//!    passes `$BS_BITMAP` to a caption-only button, which hides "Close";
//!    the port uses `BS_PUSHBUTTON` so the translated caption is visible
//!    (same fix as the other wave dialogs). The icon buttons keep
//!    `BS_BITMAP` and their `bt_*.bmp` images.
//! 2. **Save target / mod packaging**: `$GGTARGET` is an explicit
//!    [`EffectListOptions::mods_root`] (tests use temp dirs; the shipped
//!    `ModTool_5.5` tree is never written). `EFFECTLISTTOARRAY`'s raw file
//!    copies into `EditorFiles/_lEffectsMODs`, `_tAll`, `_lEffects` and the
//!    in-memory `$G_EFFECTSARRAY` are replaced by the engine's
//!    `package_mod` output (assets.xml + modtool.tag + texts_<lang>.xml);
//!    the cache copies are intentionally not written. The new GUID comes
//!    from [`EffectListOptions::free_guid`] or the legacy `$G_BASEGUID`
//!    sequence (`dialogs::used_guids`, 1400000000+).
//! 3. **`GETUSERVALUE` multi-value prompt** (68056): the ported single-input
//!    GETUSERVALUE prompt (`app::build_prompt`, "List Name") is used;
//!    [`EffectListOptions::name_prompt`] is an injection hook.
//! 4. **`TRACELISTRECURSE` cycles** (52996–53010): a self-referencing or
//!    cyclic effect list recursed forever in the original; the port carries
//!    a visiting set and skips cycles. Unreadable list files act as leaves.
//! 5. **`GETOBJ` lookups** (47188–47264) use the loaded Rust catalog DOM
//!    (`TEXTFORID`, `Values/Building/AssociatedRegions` /
//!    `Values/Product/AssociatedRegion`, `_arc` template → "Arctic",
//!    `Values/Item/Rarity`). The `_iItemsAll` icon check (`Common` rarity
//!    fallback) and `_tAll` text cache are not replicated; without a loaded
//!    catalog the region/rarity column falls back to "LIST" like an unknown
//!    object.
//! 6. **`QUICKLOAD` / `QUICKCHOICE` / info overlays**: the pickers default
//!    to the ported `QuickLoad` / `QuickChoice` / `GETUSERVALUE` dialogs;
//!    [`EffectListOptions`] lets tests and editors inject deterministic
//!    replacements. `SHOWINFOMSG`/`HIDETOOLTIP` are visual-only overlays and
//!    not part of the standalone dialog.
//! 7. **Keyboard/close**: the source has no `$GUI_EVENT_CLOSE`, `Esc` or
//!    `Enter` handling; the port treats window close and `Esc` as
//!    `$BTCLOSELIST` (returns `None`). Save failures are reported as a notice
//!    / message box instead of the original `YESNO("", "Illegal name: " & path,
//!    2)` (which was also used for any file-open failure).
//! 8. **`StringSplit($entry, "->")`** takes the text after the *last* `->`
//!    as the GUID (names containing `->` no longer break the split).
//! 9. **Hidden `$LVITEMLIST` sort order**: rows are read back from the live
//!    ListView after every change so [`EffectListDialog::rows`] matches the
//!    `LVS_SORTASCENDING` display order.
//! 10. **`DESATURATEGUI_ON/OFF`** (68127, 68254/68261): adopted in the
//!     blocking [`EffectListDialog::run`] loop through
//!     `dialogs::ModalDesaturation::fixed(parent, resources, -50, -25)` —
//!     `DESATURATEGUI_ON($PARENT, -50, -25)` (fixed saturation `-50`, step
//!     `-25`, still gated by `$G_DESATURATE_VALUE == 0 → no-op`, 74560; the
//!     value is read from `AssetEditor.ini` `desaturate_value` / the
//!     thread-local test override). The guard covers the whole modal loop and
//!     is released on every exit (save, Close/Esc/window close, `WM_QUIT`,
//!     drop) before the parent is explicitly re-enabled; guard-only fallback
//!     when capture fails/blank (`painted() == false`, parent still
//!     disabled/restored). Deviation: the source re-issues
//!     `DESATURATEGUI_ON($PARENT, -50, -25)` after each `QUICKLOAD` call
//!     (68172/68195/68217) because `ENDQUICKLOAD` (46967) turns the shared
//!     effect off while the nested picker is open when `$G_SET_NO_DESAT = 0`.
//!     In the port the single-slot guard stays held by the outer dialog, so
//!     the parent remains desaturated under nested QuickLoad/QuickChoice (the
//!     nested picker's own `Desaturation::on` sees the busy slot and falls
//!     back to plain parent disable) and no re-on calls are needed. The
//!     non-blocking [`EffectListDialog::open`] core creates no guard.
//!
//! **Standalone peek helpers**: [`trace_guid_rows`], [`peek_guids_choice`] and
//! [`peek_list_rows`] expose the `$BTPEEK`/`$BTPEEKLIST` trace plus the
//! read-only `QUICKCHOICE("Target list", "Contents", …)` dialog without owning
//! an [`EffectListDialog`]. AutoIt passes `$NUMSEL = 0, $CHECKBOXES = -1` for
//! the Item / `CHECKINGREDIENTS` `$BTPEEK` calls (66899, 73014) and
//! `$NUMSEL = -1` (checkboxes default) for the F48 `$BTPEEKLIST` call (68188);
//! all of them take `QUICKCHOICE`'s `$NUMSEL <= 0` read-only branch
//! (45719–45727), mapped to `numsel: -1, checkboxes: 0`. The parameters
//! already used by [`EffectListDialog::peek`] are kept unchanged
//! (`sort: false`, 400×300, `single: 0`, caller window as parent), so rows stay
//! in insertion order even though the source default `$SORT = 1` would set
//! `LVS_SORTASCENDING` (45681, 45702–45706). Leaf GUIDs keep trace order and
//! duplicates (the source appends every leaf via `_ARRAYADD`; only cycles are
//! skipped), and input rows are trimmed with empty entries skipped. Once the
//! Item/Public `$BTPEEK` arms call [`peek_list_rows`], their `not_ported`
//! notices ("List contents (QUICKCHOICE)" in `item_app.rs`, "Effect-list
//! content viewer (TRACELISTFROMLV/QUICKCHOICE)" in `public_app.rs`) can be
//! removed.
//!
//! # Standalone peek helpers
//!
//! The Item editor `$BTPEEK` handler (73012–73014) and the shared
//! `CHECKINGREDIENTS` `$BTPEEK` branch (Farm/Factory/Public when
//! `$MAX_ING >= 6`, 66897–66899) run
//! `TRACELISTFROMLV($LTARGETLIST, 0)` and, when the `|`-joined trace is
//! non-empty, `QUICKCHOICE("Target list", "Contents", $STR, <editor>, 0, -1)`.
//! `$LTARGETLIST` is the `List|ID` ListView (GUID column 1; created at 62516
//! for the Item editor and 66182 in `FARMCREATEEFFECTSLIST` for Farm/Factory/
//! Public), with `$ALL = 0` meaning "selected rows if any, otherwise all
//! rows". The F48 `$BTPEEKLIST` button (68187–68188) does the same on its own
//! `Name|Type|GUID` ListView (column 2); the Item `$BTBOOSTER`/`$TABREFRESH`
//! code (73061) traces **all** rows (`$ALL = 1`) for resident-target checks
//! without opening a dialog.
//!
//! ```ignore
//! // Editor side (e.g. Item/Public $BTPEEK): collect the GUID cells from the
//! // ListView (selected rows when $ALL = 0 and a selection exists, else all
//! // rows) and hand them to the standalone helper.
//! let rows: Vec<String> = /* GUID column cells */;
//! let opened = effectlist_ui::peek_list_rows(
//!     self.form.hwnd,
//!     self.lang,
//!     &self.resources,
//!     &self.texts,
//!     &rows,
//!     self.resources.editor_files.as_deref(),
//! ); // blocking read-only QUICKCHOICE; false = empty trace / no dialog
//! ```
//!
//! * [`trace_guid_rows`] — cycle-guarded `TRACELISTFROMLV` +
//!   `TRACELISTRECURSE` on any GUID list (`_lEffects` / `_lEffectsMODs`).
//! * [`peek_guids_choice`] — opens the read-only `QUICKCHOICE` with explicit
//!   title keys and leaf GUIDs.
//! * [`peek_list_rows`] — trace + dialog with the default `"Target list"` /
//!   `"Contents"` titles (Item/Public/`CHECKINGREDIENTS` `$BTPEEK`).

use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetKeyState, VK_CONTROL};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, IsWindow, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW,
    QS_ALLINPUT, SetForegroundWindow, TranslateMessage, WM_KEYDOWN, WM_QUIT,
};

use modtool_core::asset_xml::Document;
use modtool_features::editors_objects::effect_list_asset;
use modtool_features::translation::{CleanStringMode, clean_string};
use modtool_mods::guid::Guid;

use crate::choice::{QuickChoice, QuickChoiceParams};
use crate::dialogs::{LEGACY_GUID_BASE, ModalDesaturation, set_used_guids, used_guids};
use crate::form::{Lang, translate};
use crate::form_data_extra;
use crate::loader::LoadedCatalog;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box};
use crate::packaging::{ModPackageRequest, TextEntry, package_mod, validate_export_modops};
use crate::quickload::{QuickLoad, QuickLoadEnv};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// `$GUIW` (68125).
pub const EFFECTLIST_WIDTH: i32 = 362;
/// `$GUIH` (68126).
pub const EFFECTLIST_HEIGHT: i32 = 362;
/// `$BTADDTOLIST` `QUICKLOAD` filter (68171).
pub const ADD_OBJECTS_FILTER: &str = "_tFarmsAll;_tFarmsMODs;_tFactoriesAll;_tFactoriesMODs;_tPublicAll;_tPublicMODs;_sShipsAll;_sShipsMODs";
/// `$BTADDLIST` / `$BTLOADLIST` `QUICKLOAD` filter (68194, 68216).
pub const EFFECT_LISTS_FILTER: &str = "#_lEffects";
/// `EFFECTLISTTOARRAY` mod content type (`modtool.tag`, 68116).
pub const EFFECT_LIST_CONTENT_TYPE: &str = "Effect list";
/// `<ModOp GUID="6000018" Type="AddNextSibling">` anchor (68075).
pub const EFFECT_LIST_MODOP_GUID: &str = "6000018";
/// `GUI_TRANSLATE("Target list")` title of the read-only contents
/// `QUICKCHOICE` (66899, 68188, 73014).
pub const PEEK_TITLE_KEY: &str = "Target list";
/// `GUI_TRANSLATE("Contents")` subtitle of the read-only contents
/// `QUICKCHOICE` (66899, 68188, 73014).
pub const PEEK_LIST_TITLE_KEY: &str = "Contents";
/// `$G_GUI_W` / `$G_GUI_H` of the 1600×692 main shell.
const MAIN_W: i32 = 1600;
const MAIN_H: i32 = 692;
const VK_ESCAPE: u32 = 0x1B;
const VK_RETURN: u32 = 0x0D;

fn live_parent(parent: HWND) -> Option<HWND> {
    if !parent.is_null() && unsafe { IsWindow(parent) != 0 } {
        Some(parent)
    } else {
        None
    }
}

/// Local modal pump (same as `translator_ui`): shortcut keys in `intercept`
/// become [`UiEvent::Key`]; every other key is translated/dispatched so
/// focused EDIT controls stay typable.
fn pump_ui(intercept: &[u32], timeout_ms: u32) -> (bool, Vec<UiEvent>) {
    unsafe {
        MsgWaitForMultipleObjects(0, std::ptr::null(), 0, timeout_ms, QS_ALLINPUT);
    }
    let mut keys = Vec::new();
    let mut quit = false;
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            if message.message == WM_QUIT {
                quit = true;
                break;
            }
            let vk = message.wParam as u32;
            if message.message == WM_KEYDOWN && intercept.contains(&vk) {
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                keys.push(UiEvent::Key {
                    vk,
                    ctrl,
                    window: message.hwnd as isize,
                });
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    let mut events = drain_events();
    events.extend(keys);
    (quit, events)
}

/// `GETUSERVALUE("List Name", …, "", 0)` (68056) through the ported
/// single-input prompt; the owner window is disabled while the prompt is up.
fn ask_list_name(resources: &Resources, lang: Lang, owner: HWND) -> Option<String> {
    let message = translate(lang, "List Name");
    let mut prompt = crate::app::build_prompt(resources, lang, owner, &message, "").ok()?;
    let owner_alive = !owner.is_null() && unsafe { IsWindow(owner) != 0 };
    if owner_alive {
        unsafe {
            EnableWindow(owner, 0);
        }
    }
    let mut quit = false;
    while !prompt.done {
        let (q, events) = pump_ui(&[VK_RETURN, VK_ESCAPE], 10);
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

/// `QUICKLOAD("", filter, tag, mode, $PARENT)` replacement callback.
pub type QuickLoadPickerFn<'a> = &'a dyn Fn(&str, i32, i32) -> Option<String>;
/// `GETUSERVALUE("List Name", …)` replacement callback.
pub type NamePromptFn<'a> = &'a dyn Fn() -> Option<String>;
/// `GETFREEGUID($G_BASEGUID)` replacement callback.
pub type FreeGuidFn<'a> = &'a dyn Fn() -> String;
/// `$BTPEEKLIST` contents-dialog replacement: receives the traced leaf GUIDs.
pub type PeekFn<'a> = &'a dyn Fn(&[String]);

/// Inputs of [`EffectListDialog::open`] / [`effect_list_dialog`].
pub struct EffectListOptions<'a> {
    /// `TEXTFORID` / rarity lookup.
    pub texts: &'a GameTexts,
    /// Loaded asset catalog for `GETOBJ` region/rarity lookups.
    pub loaded: Option<&'a LoadedCatalog>,
    /// `EditorFiles` root for `_lEffects` / `_lEffectsMODs`; defaults to
    /// `resources.editor_files`.
    pub editor_files: Option<&'a Path>,
    /// `$GGTARGET`: mods folder that receives `lst_<clean>` on SAVE LIST.
    pub mods_root: Option<&'a Path>,
    /// Replacement for `QUICKLOAD("", filter, tag, mode, $PARENT)`.
    pub quickload: Option<QuickLoadPickerFn<'a>>,
    /// Replacement for `GETUSERVALUE("List Name", …)`.
    pub name_prompt: Option<NamePromptFn<'a>>,
    /// Replacement for `GETFREEGUID($G_BASEGUID)`.
    pub free_guid: Option<FreeGuidFn<'a>>,
    /// Replacement for the `$BTPEEKLIST` read-only contents dialog.
    pub on_peek: Option<PeekFn<'a>>,
}

impl<'a> EffectListOptions<'a> {
    /// Options with defaults for the optional hooks (texts required).
    pub fn new(texts: &'a GameTexts) -> Self {
        Self {
            texts,
            loaded: None,
            editor_files: None,
            mods_root: None,
            quickload: None,
            name_prompt: None,
            free_guid: None,
            on_peek: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Filesystem / catalog helpers (GETOBJ, FILENAMEWILD, effect target lists)
// ---------------------------------------------------------------------------

/// `FILENAMEWILD(dir & "\<guid> ")`: first sorted file whose name starts with
/// `"<guid> "` and ends with `.xml`.
fn find_guid_xml_in_dir(dir: &Path, guid: &str) -> Option<PathBuf> {
    let guid = guid.trim();
    if guid.is_empty() {
        return None;
    }
    let prefix = format!("{guid} ");
    let mut names: Vec<String> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .collect();
    names.sort();
    names
        .into_iter()
        .find(|name| name.starts_with(&prefix) && name.ends_with(".xml"))
        .map(|name| dir.join(name))
}

/// `$FNAME = FILENAMEWILD($G_APPDIR & "\_lEffects\" & $ID & " ")`, falling
/// back to `_lEffectsMODs` (68201–68202, 68220–68221).
fn find_effect_list_file(editor_files: &Path, guid: &str) -> Option<PathBuf> {
    find_guid_xml_in_dir(&editor_files.join("_lEffects"), guid)
        .or_else(|| find_guid_xml_in_dir(&editor_files.join("_lEffectsMODs"), guid))
}

/// `_XMLGETVALUE("//EffectTargetGUIDs/Item/GUID")` of an effect list file.
pub fn read_effect_targets(path: &Path) -> Result<Vec<String>, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let document = Document::parse_bytes(&bytes)
        .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;
    let Some(root) = document.root_element() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for pool in document.descendants_named(root, "EffectTargetGUIDs") {
        for item in document.children_named(pool, "Item") {
            if let Some(guid) = document.child_text(item, "GUID") {
                let text = guid.trim().to_owned();
                if !text.is_empty() {
                    out.push(text);
                }
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Standalone peek helpers (Item/Public $BTPEEK, F48 $BTPEEKLIST)
// ---------------------------------------------------------------------------

/// `TRACELISTRECURSE($ID, ByRef $IDLIST)` (52996–53010) with the cycle guard
/// documented above: an existing effect-list file is expanded recursively; a
/// missing or unreadable file is a leaf; an empty `EffectTargetGUIDs` list
/// traces nothing (`_XMLGETVALUE` returned -1).
fn trace_guid_into(
    editor_files: Option<&Path>,
    guid: &str,
    out: &mut Vec<String>,
    visiting: &mut Vec<String>,
) {
    if visiting.iter().any(|active| active == guid) {
        return; // fixed: cyclic list reference
    }
    let file = editor_files.and_then(|root| find_effect_list_file(root, guid));
    let Some(file) = file else {
        out.push(guid.to_owned());
        return;
    };
    match read_effect_targets(&file) {
        Ok(targets) => {
            if targets.is_empty() {
                return; // `_XMLGETVALUE` returned -1: nothing traced
            }
            visiting.push(guid.to_owned());
            for target in targets {
                trace_guid_into(editor_files, target.trim(), out, visiting);
            }
            visiting.pop();
        }
        Err(_) => out.push(guid.to_owned()),
    }
}

/// `TRACELISTFROMLV($LISTVIEW, …)` (53011–53033) over an arbitrary GUID list:
/// traces every row through `TRACELISTRECURSE` (`_lEffects` / `_lEffectsMODs`)
/// and returns the leaf GUIDs in trace order. Entries are trimmed and empty
/// rows are skipped (like the empty `$LVITEMLIST` GUID cells skipped by
/// [`EffectListDialog::peek_guids`]); a row without an effect-list file is a
/// leaf, an existing file with no targets traces nothing, a missing or
/// unreadable file is a leaf, and cycles are skipped (a self-referencing list
/// therefore emits nothing). Duplicates are preserved exactly as the source
/// appends every leaf (`_ARRAYADD`); each top-level row starts with a fresh
/// recursion stack.
pub fn trace_guid_rows(rows: &[String], editor_files: Option<&Path>) -> Vec<String> {
    let mut out = Vec::new();
    for row in rows {
        let guid = row.trim();
        if guid.is_empty() {
            continue;
        }
        let mut visiting = Vec::new();
        trace_guid_into(editor_files, guid, &mut out, &mut visiting);
    }
    out
}

/// Runs the modal loop of an already-open contents [`QuickChoice`]: `owner`
/// is disabled while the dialog is up, `VK_RETURN`/`VK_ESCAPE` are
/// intercepted as [`UiEvent::Key`], every other message is dispatched, and
/// `owner` is re-enabled + foregrounded after the dialog is dropped. Returns
/// when the dialog is done (OK/Close button, `Esc`, double-click, `WM_CLOSE`
/// or `WM_QUIT`) with the accepted rows.
pub(crate) fn run_choice_until_done(mut choice: QuickChoice, owner: HWND) -> Option<String> {
    let owner = live_parent(owner);
    if let Some(owner) = owner {
        unsafe {
            EnableWindow(owner, 0);
        }
    }
    while !choice.done {
        let (quit, events) = pump_ui(&[VK_RETURN, VK_ESCAPE], 10);
        if quit {
            break;
        }
        for event in events {
            if choice.handle_event(event) {
                break;
            }
        }
    }
    let result = choice.result.take().filter(|_| choice.accepted);
    drop(choice);
    if let Some(owner) = owner {
        unsafe {
            EnableWindow(owner, 1);
            SetForegroundWindow(owner);
        }
    }
    result
}

/// Opens the read-only `QUICKCHOICE` contents viewer (45681–45827) for
/// already traced leaf GUIDs: `QUICKCHOICE(GUI_TRANSLATE(title),
/// GUI_TRANSLATE(list_title), $GUIDS, parent, 0/-1, -1)` — the
/// `$NUMSEL <= 0` read-only branch (45719–45727) with the visible "OK"
/// (`$CANCEL` in the legacy naming) button, no checkboxes, 400×300,
/// `single: 0`, `sort: false` and `show_regions: false`: exactly the
/// [`QuickChoiceParams`] used by [`EffectListDialog::peek`]. `title` and
/// `list_title` are source keys translated with [`translate`] for `lang`
/// (Item/Public `$BTPEEK`: `"Target list"` / `"Contents"`, 66899, 73014; F48
/// `$BTPEEKLIST`: 68188). The call is modal: `parent` is disabled while the
/// dialog is open and re-enabled afterwards. Returns `false` without opening a
/// dialog when `guids` is empty (or only empty strings) or
/// [`QuickChoice::open`] fails; `true` once the dialog was opened (whatever
/// closes it).
pub fn peek_guids_choice(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    title: &str,
    list_title: &str,
    guids: &[String],
) -> bool {
    let choices: Vec<String> = guids
        .iter()
        .map(|guid| guid.trim().to_owned())
        .filter(|guid| !guid.is_empty())
        .collect();
    if choices.is_empty() {
        return false;
    }
    let title0 = translate(lang, title);
    let title1 = translate(lang, list_title);
    let Ok(choice) = QuickChoice::open(
        QuickChoiceParams {
            parent,
            lang,
            title0: &title0,
            title1: &title1,
            choices: &choices,
            numsel: -1,
            checkboxes: 0,
            width: 400,
            height: 300,
            sort: false,
            single: 0,
            show_regions: false,
            region_of: None,
            texts,
        },
        resources,
    ) else {
        return false;
    };
    run_choice_until_done(choice, parent);
    true
}

/// Trace + read-only contents dialog for editor `$BTPEEK` arms:
/// `TRACELISTFROMLV` (53011–53033) over `rows` — the GUID column of the
/// active ListView (Item/Public/`CHECKINGREDIENTS` `$LTARGETLIST`, column 1 of
/// the `List|ID` ListView created at 62516/66182) — followed, when the trace
/// is non-empty, by `QUICKCHOICE("Target list", "Contents", $STR, parent, 0,
/// -1)` (66899, 73014). Returns `false` without a dialog for an empty or
/// cycle-only trace. The caller decides whether `rows` are all rows or only
/// selected rows (`TRACELISTFROMLV(..., 0)` traces selected rows when a
/// selection exists and all rows otherwise; `$ALL = 1` at 73061 always traces
/// all rows and opens no dialog).
pub fn peek_list_rows(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    rows: &[String],
    editor_files: Option<&Path>,
) -> bool {
    let traced = trace_guid_rows(rows, editor_files);
    peek_guids_choice(
        parent,
        lang,
        resources,
        texts,
        PEEK_TITLE_KEY,
        PEEK_LIST_TITLE_KEY,
        &traced,
    )
}

fn stripped_xml_path(path: &Path) -> String {
    path.to_string_lossy().replace(".xml", "")
}

/// `GETOBJ` name column: `TEXTFORID($GUID)` (47191).
fn object_name(texts: &GameTexts, guid: &str) -> String {
    texts.text_for_id(guid)
}

/// `GETOBJ` region column (47233–47248): `Values/Building/AssociatedRegions`,
/// else `Values/Product/AssociatedRegion`, else `Arctic` for `_arc`
/// templates; parts are `GUI_TRANSLATE`d and joined with ", ".
pub(crate) fn object_region(lang: Lang, loaded: Option<&LoadedCatalog>, guid: &str) -> String {
    let Some(loaded) = loaded else {
        return String::new();
    };
    let Some(index) = loaded
        .catalog
        .assets
        .iter()
        .position(|asset| asset.guid == guid)
    else {
        return String::new();
    };
    let asset = &loaded.catalog.assets[index];
    let Some(node) = loaded.index.node_for_record(index, asset) else {
        return String::new();
    };
    let document = &loaded.document;
    let text_at = |path: &[&str]| -> String {
        document
            .find_path(node, path)
            .and_then(|value| document.text_content(value))
            .map(|text| text.trim().to_owned())
            .unwrap_or_default()
    };
    let mut region = text_at(&["Values", "Building", "AssociatedRegions"]);
    if region.is_empty() {
        region = text_at(&["Values", "Product", "AssociatedRegion"]);
    }
    if region.is_empty() && asset.template.contains("_arc") {
        region = "Arctic".to_owned();
    }
    if region.is_empty() {
        return String::new();
    }
    region
        .split(';')
        .filter(|part| !part.is_empty())
        .map(|part| translate(lang, part))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `GETOBJ` rarity column (47250–47257): `Values/Item/Rarity` translated via
/// `TEXTFORID($RARITY)`.
fn object_rarity(texts: &GameTexts, loaded: Option<&LoadedCatalog>, guid: &str) -> String {
    let Some(loaded) = loaded else {
        return String::new();
    };
    let Some(index) = loaded
        .catalog
        .assets
        .iter()
        .position(|asset| asset.guid == guid)
    else {
        return String::new();
    };
    let asset = &loaded.catalog.assets[index];
    let Some(node) = loaded.index.node_for_record(index, asset) else {
        return String::new();
    };
    let rarity = loaded
        .document
        .find_path(node, &["Values", "Item", "Rarity"])
        .and_then(|value| loaded.document.text_content(value))
        .map(|text| text.trim().to_owned())
        .unwrap_or_default();
    if rarity.is_empty() {
        return String::new();
    }
    texts.text_for_id(&rarity)
}

/// GUIDs of a `QUICKLOAD` result (`name->guid;name->guid` for mode 1 or a
/// single GUID for mode 0). Text after the last `->` is the GUID (fix for
/// names containing `->`).
fn quickload_result_guids(result: &str) -> Vec<String> {
    let mut guids = Vec::new();
    for entry in result.split(';') {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        let guid = match entry.rsplit_once("->") {
            Some((_, guid)) => guid.trim(),
            None => entry,
        };
        if !guid.is_empty() {
            guids.push(guid.to_owned());
        }
    }
    guids
}

fn legacy_free_guid() -> String {
    let mut candidate = crate::dialogs::guid_session_base()
        .unwrap_or_else(|| LEGACY_GUID_BASE.parse().unwrap_or(1_400_000_000));
    let mut used = used_guids();
    while used.contains(&candidate) {
        candidate += 1;
    }
    used.push(candidate);
    set_used_guids(&used);
    candidate.to_string()
}

// ---------------------------------------------------------------------------
// Dialog
// ---------------------------------------------------------------------------

/// Non-blocking `CREATEEFFECTLISTGUI` dialog core.
pub struct EffectListDialog<'a> {
    pub form: NativeForm,
    pub parent: HWND,
    pub lang: Lang,
    resources: &'a Resources,
    options: &'a EffectListOptions<'a>,
    /// `Some(new GUID)` after a successful `$BTSAVELIST`; `None` on close.
    pub result: Option<String>,
    pub done: bool,
    /// Mirror of `$LVITEMLIST` rows in current display order.
    pub rows: Vec<(String, String, String)>,
    notice: Option<String>,
}

impl<'a> EffectListDialog<'a> {
    /// Create the dialog: generated F48 inventory table (with the
    /// `$BTCLOSELIST` `BS_BITMAP` caption fix), column 0 = 200 (68164).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &'a Resources,
        options: &'a EffectListOptions<'a>,
    ) -> Result<Self, String> {
        let spec = form_data_extra::form("F48").ok_or("F48 CREATEEFFECTLISTGUI spec missing")?;
        let mut controls = spec.controls.to_vec();
        for control in &mut controls {
            if control.var == "$BTCLOSELIST" {
                // Fixed: BS_BITMAP on a text-only button hides the caption.
                control.style_value = 0; // BS_PUSHBUTTON
            }
        }
        let specs: &'static [crate::form::ControlSpec] = Box::leak(controls.into_boxed_slice());
        let owner = live_parent(parent);
        let form = NativeForm::create(
            &spec.window,
            specs,
            spec.menus,
            resources,
            lang,
            CreateOptions {
                position: None,
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: owner.map(|_| {
                    (
                        (MAIN_W - EFFECTLIST_WIDTH) / 2,
                        (MAIN_H - EFFECTLIST_HEIGHT) / 2,
                    )
                }),
            },
        )?;
        // `_GUICtrlListView_SetColumnWidth($LVITEMLIST, 0, 200)` (68164).
        form.listview_set_column_width("$LVITEMLIST", 0, 200);
        let dialog = Self {
            form,
            parent,
            lang,
            resources,
            options,
            result: None,
            done: false,
            rows: Vec::new(),
            notice: None,
        };
        dialog.form.show();
        dialog.form.foreground();
        Ok(dialog)
    }

    /// Pending user-facing notice (save errors), shown by [`Self::run`] and
    /// inspectable by non-blocking callers/tests.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    fn editor_files(&self) -> Option<&Path> {
        self.options
            .editor_files
            .or(self.resources.editor_files.as_deref())
    }

    /// Read `$LVITEMLIST` back into [`Self::rows`] (keeps the sorted display
    /// order of `LVS_SORTASCENDING`).
    pub fn sync_rows(&mut self) {
        let count = self.form.listview_count("$LVITEMLIST");
        self.rows = (0..count)
            .map(|row| {
                (
                    self.form.listview_cell("$LVITEMLIST", row, 0),
                    self.form.listview_cell("$LVITEMLIST", row, 1),
                    self.form.listview_cell("$LVITEMLIST", row, 2),
                )
            })
            .collect();
    }

    fn push_row(&mut self, name: &str, kind: &str, guid: &str) {
        self.form.listview_add_row(
            "$LVITEMLIST",
            &[name.to_owned(), kind.to_owned(), guid.to_owned()],
        );
        self.sync_rows();
    }

    /// `$BTADDTOLIST` row (68181–68183): `TEXTFORID | region (or "LIST") | guid`.
    pub fn add_object_row(&mut self, guid: &str) {
        let guid = guid.trim();
        if guid.is_empty() {
            return;
        }
        let name = object_name(self.options.texts, guid);
        let mut kind = object_region(self.lang, self.options.loaded, guid);
        if kind.is_empty() {
            kind = "LIST".to_owned();
        }
        self.push_row(&name, &kind, guid);
    }

    /// `$BTADDLIST` row (68208–68211): the effect-list file must exist.
    /// `TEXTFORID` (filename fallback) | region (or "LIST") | guid.
    pub fn add_effect_list_row(&mut self, guid: &str) {
        let guid = guid.trim();
        let Some(file) = self
            .editor_files()
            .and_then(|editor_files| find_effect_list_file(editor_files, guid))
        else {
            return;
        };
        let mut name = object_name(self.options.texts, guid);
        if name.is_empty() {
            name = stripped_xml_path(&file); // 68209 (source keeps the path)
        }
        let mut kind = object_region(self.lang, self.options.loaded, guid);
        if kind.is_empty() {
            kind = "LIST".to_owned();
        }
        self.push_row(&name, &kind, guid);
    }

    /// `$BTLOADLIST` row (68231–68234): `TEXTFORID` (filename fallback) |
    /// rarity (or "LIST") | target GUID.
    pub fn add_loaded_target_row(&mut self, file: &Path, target: &str) {
        let target = target.trim();
        if target.is_empty() {
            return;
        }
        let mut name = object_name(self.options.texts, target);
        if name.is_empty() {
            name = stripped_xml_path(file); // 68233
        }
        let mut kind = object_rarity(self.options.texts, self.options.loaded, target);
        if kind.is_empty() {
            kind = "LIST".to_owned();
        }
        self.push_row(&name, &kind, target);
    }

    fn run_quickload(&self, filter: &str, tag: i32, mode: i32) -> Option<String> {
        if let Some(callback) = self.options.quickload {
            return callback(filter, tag, mode);
        }
        // Default: the ported QUICKLOAD dialog.
        let mut quickload = QuickLoad::open(
            self.form.hwnd,
            self.lang,
            filter,
            tag,
            mode,
            "",
            self.resources,
            self.editor_files(),
            self.options.loaded,
            self.options.texts,
        )
        .ok()?;
        let env = QuickLoadEnv {
            resources: self.resources,
            loaded: self.options.loaded,
            texts: self.options.texts,
        };
        let owner = self.form.hwnd;
        unsafe {
            EnableWindow(owner, 0);
        }
        let mut quit = false;
        while !quickload.done {
            let (q, events) = pump_ui(&[VK_RETURN, VK_ESCAPE], 10);
            if q {
                quit = true;
                break;
            }
            for event in events {
                if quickload.handle_event(event, &env) {
                    break;
                }
            }
        }
        let result = if quit { None } else { quickload.result.clone() };
        drop(quickload);
        unsafe {
            EnableWindow(owner, 1);
            SetForegroundWindow(owner);
        }
        result.map(|result| result.text)
    }

    /// `$BTADDTOLIST` (68170–68185).
    pub fn add_objects(&mut self) -> bool {
        let Some(result) = self.run_quickload(ADD_OBJECTS_FILTER, 1, 1) else {
            return false;
        };
        let guids = quickload_result_guids(&result);
        for guid in &guids {
            self.add_object_row(guid);
        }
        !guids.is_empty()
    }

    /// `$BTADDLIST` (68193–68214).
    pub fn add_effect_lists(&mut self) -> bool {
        let Some(result) = self.run_quickload(EFFECT_LISTS_FILTER, 1, 1) else {
            return false;
        };
        let guids = quickload_result_guids(&result);
        for guid in &guids {
            self.add_effect_list_row(guid);
        }
        !guids.is_empty()
    }

    /// `$BTLOADLIST` (68215–68240): load one effect-list file.
    pub fn load_effect_list(&mut self) -> bool {
        let Some(result) = self.run_quickload(EFFECT_LISTS_FILTER, -1, 0) else {
            return false;
        };
        let Some(guid) = quickload_result_guids(&result).into_iter().next() else {
            return false;
        };
        let Some(file) = self
            .editor_files()
            .and_then(|editor_files| find_effect_list_file(editor_files, &guid))
        else {
            return false;
        };
        match read_effect_targets(&file) {
            Ok(targets) => {
                let before = self.rows.len();
                for target in &targets {
                    self.add_loaded_target_row(&file, target);
                }
                self.rows.len() > before || !targets.is_empty()
            }
            Err(error) => {
                self.notice = Some(error);
                false
            }
        }
    }

    /// `TRACELISTFROMLV($LVITEMLIST, 0, 0, 0, 2)` (53011–53033, 68187):
    /// selected rows, or all rows when nothing is selected, GUID column 2,
    /// traced through [`trace_guid_rows`] (`TRACELISTRECURSE`, cycle-guarded).
    pub fn peek_guids(&self) -> Vec<String> {
        let selected = self.form.listview_selected_rows("$LVITEMLIST");
        let rows: Vec<usize> = if selected.is_empty() {
            (0..self.form.listview_count("$LVITEMLIST")).collect()
        } else {
            selected
        };
        let guids: Vec<String> = rows
            .into_iter()
            .map(|row| self.form.listview_cell("$LVITEMLIST", row, 2))
            .collect();
        trace_guid_rows(&guids, self.editor_files())
    }

    /// `$BTPEEKLIST` (68186–68188): `QUICKCHOICE("Target list", "Contents",
    /// $STR, $PARENT, -1)` read-only contents dialog through the shared
    /// [`peek_guids_choice`] helper (the `on_peek` test hook still receives
    /// the traced GUIDs instead of opening the dialog).
    pub fn peek(&mut self) -> bool {
        let traced = self.peek_guids();
        if traced.is_empty() {
            return false;
        }
        if let Some(callback) = self.options.on_peek {
            callback(&traced);
            return true;
        }
        peek_guids_choice(
            self.form.hwnd,
            self.lang,
            self.resources,
            self.options.texts,
            PEEK_TITLE_KEY,
            PEEK_LIST_TITLE_KEY,
            &traced,
        )
    }

    /// `EFFECTLISTTOARRAY($ARRLIST)` (68054–68122) writer: builds the
    /// `ItemEffectTargetPool` asset (`effect_list_asset`), wraps it in
    /// `<ModOp GUID="6000018" Type="AddNextSibling">`, validates with
    /// `validate_export_modops` and packages `lst_<clean>` through
    /// `package_mod` (`modtool.tag` content type `Effect list`,
    /// `SAVELANGUAGES` text for the new GUID). Returns the new GUID.
    pub fn create_effect_list(&self, name: &str, guids: &[String]) -> Result<String, String> {
        let Some(mods_root) = self.options.mods_root else {
            return Err(
                "Effect list save target (mods folder, $GGTARGET) is not configured".to_owned(),
            );
        };
        let clean = clean_string(name, CleanStringMode::Lower);
        let folder_name = format!("lst_{clean}");
        let targets: Vec<String> = guids
            .iter()
            .map(|guid| guid.trim().to_owned())
            .filter(|guid| !guid.is_empty())
            .collect();
        if targets.is_empty() {
            return Err("effect list has no target GUIDs".to_owned());
        }
        let guid = match self.options.free_guid {
            Some(allocate) => allocate(),
            None => legacy_free_guid(),
        };
        let asset = effect_list_asset(&guid, name, &targets).map_err(|error| error.to_string())?;
        let modops = format!(
            "<ModOps>\n<ModOp GUID=\"{EFFECT_LIST_MODOP_GUID}\" Type=\"AddNextSibling\">\n{asset}\n</ModOp>\n</ModOps>\n"
        );
        // Authoritative ModOps validation before anything is written.
        validate_export_modops(&modops)?;
        let texts = [TextEntry::new(guid.clone(), name.to_owned())];
        package_mod(&ModPackageRequest {
            target_root: mods_root,
            folder_name: &folder_name,
            content_type: EFFECT_LIST_CONTENT_TYPE,
            description: None,
            assets_xml: &modops,
            texts: &texts,
            modinfo: None,
            overwrite: true,
        })?;
        Ok(guid)
    }

    /// `$BTSAVELIST` (68241–68259): ask for the list name and save.
    pub fn save_list(&mut self) -> bool {
        let count = self.form.listview_count("$LVITEMLIST");
        if count == 0 {
            return false;
        }
        let guids: Vec<String> = (0..count)
            .map(|row| self.form.listview_cell("$LVITEMLIST", row, 2))
            .filter(|guid| !guid.is_empty())
            .collect();
        if guids.is_empty() {
            return false;
        }
        let name = match self.options.name_prompt {
            Some(prompt) => prompt(),
            None => ask_list_name(self.resources, self.lang, self.form.hwnd),
        };
        let Some(name) = name else {
            return false;
        };
        if name.is_empty() {
            return false;
        }
        match self.create_effect_list(&name, &guids) {
            Ok(guid) => {
                self.result = Some(guid);
                self.done = true;
                true
            }
            Err(error) => {
                self.notice = Some(format!("Effect list could not be saved: {error}"));
                false
            }
        }
    }

    /// Process one UI event; returns `true` when the dialog is finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.done = true;
                true
            }
            UiEvent::Key { vk, .. } => {
                if vk == VK_ESCAPE {
                    self.done = true;
                }
                self.done
            }
            UiEvent::Command { window, id, code } if window == hwnd && code == 0 => {
                match self.form.var_by_control_id(id) {
                    Some("$BTADDTOLIST") => {
                        self.add_objects();
                        false
                    }
                    Some("$BTADDLIST") => {
                        self.add_effect_lists();
                        false
                    }
                    Some("$BTLOADLIST") => {
                        self.load_effect_list();
                        false
                    }
                    Some("$BTPEEKLIST") => {
                        self.peek();
                        false
                    }
                    Some("$BTDELFROMLIST") => {
                        self.form.listview_delete_selected("$LVITEMLIST");
                        self.sync_rows();
                        false
                    }
                    Some("$BTCLEARLIST") => {
                        self.form.listview_clear("$LVITEMLIST");
                        self.sync_rows();
                        false
                    }
                    Some("$BTSAVELIST") => self.save_list(),
                    Some("$BTCLOSELIST") => {
                        self.done = true;
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Blocking modal loop; returns the same value as [`effect_list_dialog`].
    pub fn run(mut self) -> Option<String> {
        let parent = self.parent;
        let parent_alive = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
        let _ = drain_events();
        // DESATURATEGUI_ON($PARENT, -50, -25) (68127): still gated by
        // $G_DESATURATE_VALUE == 0 inside DESATURATEGUI_ON (74560).
        let resources = self.resources;
        let desaturation = if parent_alive {
            Some(ModalDesaturation::fixed(parent, resources, -50, -25))
        } else {
            None
        };
        if parent_alive {
            unsafe {
                EnableWindow(parent, 0);
            }
        }
        self.form.show();
        self.form.foreground();
        let mut quit = false;
        while !self.done {
            let (q, events) = pump_ui(&[VK_ESCAPE], 10);
            if q {
                quit = true;
                break;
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
        let result = self.result.take();
        drop(self);
        // DESATURATEGUI_OFF (68254/68261) on every exit.
        drop(desaturation);
        if parent_alive {
            unsafe {
                EnableWindow(parent, 1);
                SetForegroundWindow(parent);
            }
        }
        result
    }
}

/// Blocking `CREATEEFFECTLISTGUI($TARGETLIST = 0)` (68123–68267): opens the
/// effect-list dialog owned by `parent`; returns the GUID of the saved
/// `ItemEffectTargetPool` asset (`$BTSAVELIST`), or `None` when closed.
///
/// The `$TARGETLIST` fill (`SCOLONSTRINGTOLISTVIEW`, 68252) is the caller's
/// job: editors append the returned GUID to their target list.
pub fn effect_list_dialog(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &EffectListOptions<'_>,
) -> Option<String> {
    match EffectListDialog::open(parent, lang, resources, options) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            eprintln!("warning: CREATEEFFECTLISTGUI dialog could not be created: {error}");
            None
        }
    }
}

/// Parse a new GUID string into the validated ModOps [`Guid`] type (helper
/// for callers that want to validate the blocking result).
pub fn parse_effect_list_guid(guid: &str) -> Option<Guid> {
    guid.trim().parse::<Guid>().ok()
}
