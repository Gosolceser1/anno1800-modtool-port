//! Native trigger picker/chooser UI helpers (Wave 5C follow-up) built on
//! [`crate::trigger_output`], [`crate::choice::QuickChoice`],
//! [`crate::pickers::FileDlgDialog`] and the shared dialogs.
//!
//! Source: `_research/autoit/AssetEditor.decoded.au3` 5.5.
//!
//! | AutoIt function / case | Lines | Rust entry points |
//! |---|---|---|
//! | `FINDTRIGGERS` multiple-candidate dialogs | 63446–63469 | [`TriggerChooser`], [`choose_trigger_match`], [`choose_trigger_match_for_role`], [`trigger_choice_entries`] |
//! | `QUICKCHOICE` (F09) | 45681–45827 | `crate::choice::QuickChoice` via [`TriggerPickList`] |
//! | `$BTFINDTRIGGER` (`CHECKTRIGGERRADIO`) | 52201–52209 | [`resolve_triggers_with_picker`], [`TriggerChoiceAdapter`] |
//! | `$BTIMPORTTRIGGER` (`CHECKTRIGGERRADIO`) | 52255–52258 | [`pick_trigger_import`], [`TriggerImportPicker`], [`trigger_import_candidates`] |
//! | `IMPORTTRIGGERS` / `FILENAMEWILD` | 63483–63519 / 48414–48445 | [`import_from_candidate`], `trigger_output::import_triggers_by_id` |
//! | `SAVETRIGGERS` cache restore | 63261–63312 / 63336–63392 | cache candidates in [`trigger_import_candidates`] / [`import_from_candidate`] |
//! | `FILEDLG` (F08) | 45616–45680 | [`pick_trigger_import_file`] via `crate::pickers::FileDlgDialog` |
//! | `HANDLETRIGGERRADIO` UI sync | 57322–57387 | [`apply_import_outcome`], [`apply_find_report`], [`trigger_ui_update`] |
//! | `$BTTRIGGERUNHIDEOBJECT` / `$BTTRIGGERUNLOCKOBJECT` (`CHECKTRIGGERRADIO`) | 52262–52297 | [`trigger_target_filter`], [`trigger_target_entries`], [`pick_trigger_target`] |
//! | `$BTTRIGGERUNHIDEPOPULATION` / `$BTTRIGGERUNLOCKPOPULATION` (`CHECKTRIGGERRADIO`) | 52298–52321 | [`trigger_target_filter`], [`trigger_target_entries`], [`pick_trigger_target`] |
//! | `$FLTALLBUILDINGS` / `QREFRESHLIST` target lists | 39320 / 46973–47169 | [`TRIGGER_OBJECT_FILTER`], [`TRIGGER_POPULATION_FILTER`], `picker_support::list_filter_entries` |
//! | `TEXTFORID` target button labels | 44854–44868 | [`trigger_target_label`] |
//! | `$CPARTICIPANTSQUICK` / `UPDATEPARTICIPANT` | 48264–48304 | participant quick-edit is `trigger_output::participant_quick_update` (not a list picker) |
//!
//! # What the helpers do
//!
//! * **[`choose_trigger_match`]** shows one of the multiple-candidate
//!   `QUICKCHOICE` dialogs of `FINDTRIGGERS` (63446–63455 "Select unlock
//!   trigger" / 63458–63469 "Select unhide trigger", both titled "Multiple
//!   triggers found", `$NUMSEL=1`, `$CHECKBOXES=0`, `$SORT=1`). Rows are
//!   formatted by [`trigger_choice_entries`] as
//!   `name — GUID (source, roles)`; returns the chosen **match index** or
//!   `None` on cancel. Empty matches → `None` without opening a dialog; one
//!   match → `Some(0)` without a dialog (AutoIt only opens `QUICKCHOICE` when
//!   `$TRARR[0] > 1`).
//! * **[`TriggerChoiceAdapter`]** wraps a
//!   `FnMut(&[TriggerMatch]) -> Option<usize>` closure as the
//!   `TriggerChoiceResolver` expected by
//!   `trigger_output::resolve_triggers`, so an editor can pass
//!   `choose_trigger_match` (or its own picker) directly to the backend
//!   workflow. A `None` (cancel) lets the backend fall back to the first
//!   candidate, reproducing the legacy `If $RES = "" Then ... $TRARR[1]`
//!   branch (63449–63454, 63465–63468).
//! * **[`resolve_triggers_with_picker`]** runs the full `$BTFINDTRIGGER`
//!   flow (`resolve_triggers(..., force = true)` + native choosers per role).
//! * **[`trigger_import_candidates`]** lists importable sources without
//!   loading the retail catalog: trigger definitions in
//!   `EditorFiles/Trigger/*.xml` (`TriggerCacheStore::trigger_definition_files`,
//!   parsed through `import_triggers`) and `_tTriggers/<guid>.xml` cache rows
//!   (restorable states). Callers may also pass their own
//!   [`TriggerImportCandidate`] list (parsed IDs / mod trigger assets).
//! * **[`pick_trigger_import`]** shows [`TriggerImportPicker`] (a
//!   `QUICKCHOICE` list of candidate triggers) plus an optional manual XML
//!   file entry handled by [`pick_trigger_import_file`] (`FILEDLG`, folder
//!   `EditorFiles/Trigger`, filter `*.xml`); returns the resulting
//!   `ImportTriggerOutcome`. Definition candidates import via
//!   `import_triggers(path)` / `import_triggers_by_id` (`FILENAMEWILD` incl.
//!   `_tAll` fallback); cache candidates restore the saved state.
//! * **[`apply_import_outcome`]** / **[`apply_find_report`]** /
//!   **[`trigger_ui_update`]** convert an import/find result into the
//!   [`TriggerUiSnapshot`] editors apply to their trigger panel (checked
//!   radio, `HANDLETRIGGERRADIO` layout variable updates via
//!   `trigger_control_var`, target texts via `trigger_target_vars`).
//! * **[`trigger_target_filter`]** returns the exact `QUICKLOAD` filters of
//!   the four target buttons in `CHECKTRIGGERRADIO`: populations use
//!   `"_lPopulation"` (52299/52311), objects use
//!   `"_tFarmsAll;_tFactoriesAll;_tPublicAll;_bMonument;_sShipsAll;`
//!   `_tFarmsMods;_tFactoriesMods;_sShipsMods;_tPublicMods"` (52263/52281 with
//!   `$FLTALLBUILDINGS = "_tPublicAll;_bMonument"` at 39320).
//!   [`trigger_target_entries`] expands that filter through
//!   `TEXTFORID`; [`pick_trigger_target`] opens the blocking 400×300 F07
//!   `QUICKFROMDICT` picker via `picker_support::pick_entries` over those
//!   entries and returns the chosen GUID (`None` on cancel or an empty list).
//!   [`trigger_target_label`] mirrors `TEXTFORID` (44854–44868): `""` for
//!   empty input/`"0"`, the translated name, else the raw GUID.
//!
//! All dialogs are real native Win32 windows owned by `parent`; blocking
//! helpers disable the parent while open and re-enable/focus it afterwards.
//! Nothing is written to disk by this module (imports only read; cache
//! restores only read).
//!
//! # Deviations / gaps
//!
//! 1. **Chooser geometry.** `FINDTRIGGERS` uses `QUICKCHOICE(..., 300, 200)`;
//!    the port widens the dialog to 460×220 so the formatted
//!    name/GUID/source rows are readable. `$NUMSEL=1`, `$CHECKBOXES=0` and
//!    ascending sort are unchanged; the dialog is the F09 `QuickChoice`.
//! 2. **Row text.** `QuickChoice` renders `TEXTFORID(entry)` in column 0 and
//!    the raw entry in column 1; formatted labels are unknown to the game
//!    text dictionary, so both columns show the formatted row.
//!    [`trigger_choice_entries`] makes duplicate labels unique with a
//!    ` (#N)` suffix so the selected label maps back to the exact match
//!    index even with sorting. Source `QUICKCHOICE` rows were the file names
//!    (`$RET_UNLOCK` / `$RET_UNHIDE` "|"-lists).
//! 3. **Cancel semantics.** [`choose_trigger_match`] returns `None` on cancel
//!    (requirement) instead of silently selecting the first candidate;
//!    through [`TriggerChoiceAdapter`] the backend still applies the legacy
//!    first-candidate fallback for `None`.
//! 4. **`$BTIMPORTTRIGGER` source.** AutoIt 52255–52258 opened `QUICKLOAD`
//!    with the asset-browser filter
//!    `_tFarmsAll;_tFactoriesAll;_iItemsAll;_pProductsAll;_sShipsAll` and then
//!    ran `FINDTRIGGERS($RES)`. No lightweight catalog view exists in the
//!    GUI crate, so the port lists trigger definitions and cache rows
//!    directly (or accepts caller candidates) in `QUICKCHOICE` instead of
//!    loading the 289 MB catalog. The search-then-pick workflow remains
//!    available through [`resolve_triggers_with_picker`].
//! 5. **Manual XML file.** `FILEDLG` only lists the immediate files of one
//!    folder (`EditorFiles/Trigger`, filter `*.xml`); it does not browse
//!    arbitrary folders. The edit field still accepts any file name inside
//!    that folder.
//! 6. **Cache candidates.** `_tTriggers/<guid>.xml` stores a saved trigger
//!    state, not a trigger asset XML file. Selecting one returns a synthetic
//!    `ImportTriggerOutcome` (`file` = cache path, `state` = restored state,
//!    `mode` = restored mode, `asset_guids = [target GUID]`, no
//!    `template`/`update`/`trigger_guids`); the unlock/unhide role binding is
//!    not applied because the cache is already a complete state.
//! 7. **Role-specific titles in [`resolve_triggers_with_picker`].** The
//!    backend resolver callback carries only the candidate list, so the role
//!    is inferred from the match flags (`unlock && !unhide` → "Select unlock
//!    trigger", `unhide && !unlock` → "Select unhide trigger", mixed → generic
//!    "Select unlock trigger"). Editors needing different titles build a
//!    [`TriggerChoiceAdapter`] with their own closure.
//! 8. **Error reporting.** Dialog creation errors, import failures and
//!    missing definition files show a native `message_box` (warning/error)
//!    and return `None`; nothing panics.
//! 9. **Trigger target picker dialog.** AutoIt opens the 780×640 `QUICKLOAD`
//!    dialog (F09) with `$TAG = 1` for objects (initially `_tFarmsAll`, with
//!    tag buttons for the other object folders/All) and `$TAG = 0` for
//!    `_lPopulation`, always mode 0 (return GUID). The port uses the already
//!    ported F07 `QUICKFROMDICT` 400×300 picker through
//!    `picker_support::pick_entries` (instead of `pick_from_filter`, whose
//!    strict UTF-8 cache reader would drop the Latin-1 `_lPopulation` list;
//!    see below); the multi-folder object filter is
//!    shown as one flattened sorted list instead of starting on tag 1 with
//!    tag tabs (empty shipped MOD folders contribute no rows). The shipped
//!    `_lPopulation/xml.list` is Latin-1 (`Ä` byte in `114330
//!    [Älteste].xml`), which the strict UTF-8 reader in `picker_support`
//!    rejects; [`trigger_target_entries`] retries such a folder with a lossy
//!    read-only decode so all 13 shipped population targets appear (a fixed
//!    defect/workaround; `picker_support` itself is unchanged). `initial` is
//!    accepted for call-site symmetry but F07 has no initial-row parameter;
//!    the user picks a row explicitly. No clear row exists in the source
//!    handlers (52262–52321 only update when `StringLen($RES)`): cancel or
//!    close returns `None`; clearing controls (`GUICtrlSetData(..., "")`,
//!    52482–52500), `$G_BIND_TRIGGERS` paired-button copies and the default
//!    `"1"` amount are editor-side.
//! 10. **Participant quick edit.** `$CPARTICIPANTSQUICK` (48264–48304) is a
//!     checkbox applied when a participant is selected in the existing
//!     `CBPARTICIPANTS` combo, not a `QUICKLOAD` list; the participant table is
//!     handled by `trigger_output::participant_quick_update` and no extra
//!     participant picker helper is added here.

use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, PostQuitMessage, SetForegroundWindow};

use modtool_mods::Guid;

use crate::app::APP_TITLE;
use crate::choice::{QuickChoice, QuickChoiceParams};
use crate::form::{Lang, translate};
use crate::native::{NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::picker_support::{
    PickerEntry, apply_texts, filter_folders, list_cache_entries, pick_entries, resolve_folder,
};
use crate::pickers::{FileDlgDialog, FileDlgOptions};
use crate::product::parse_list_file_name;
use crate::resources::Resources;
use crate::texts::GameTexts;
use crate::trigger_output::{
    AssetPoolIndex, ImportTriggerOutcome, TriggerCacheStore, TriggerChoiceResolver,
    TriggerDefinitionFile, TriggerFindReport, TriggerMatch, TriggerMatchSource, TriggerRole,
    TriggerState, TriggerTargetKind, TriggerTextSource, TriggerUiSnapshot, import_triggers,
    import_triggers_by_id, resolve_triggers, trigger_ui_snapshot,
};

/// `QUICKCHOICE` width used by the trigger match chooser (source 300, widened
/// so formatted rows read `name — GUID (source, roles)`).
pub const TRIGGER_CHOICE_WIDTH: i32 = 460;
/// `QUICKCHOICE` height used by the trigger match chooser.
pub const TRIGGER_CHOICE_HEIGHT: i32 = 220;
/// `QUICKCHOICE` width used by the trigger import picker.
pub const TRIGGER_IMPORT_WIDTH: i32 = 500;
/// `QUICKCHOICE` height used by the trigger import picker.
pub const TRIGGER_IMPORT_HEIGHT: i32 = 320;
/// Row appended by [`TriggerImportPicker`] for manual XML selection through
/// `FILEDLG`.
pub const MANUAL_FILE_LABEL: &str = "Browse trigger XML file...";

// ---------------------------------------------------------------------------
// Row formatting
// ---------------------------------------------------------------------------

fn translated_name(texts: &dyn TriggerTextSource, guid: Guid) -> Option<String> {
    if guid.value() == 0 {
        return None;
    }
    let raw = guid.to_string();
    let text = texts.text_for_id(&raw);
    if text.is_empty() || text == raw {
        None
    } else {
        Some(text)
    }
}

fn source_label(source: TriggerMatchSource) -> &'static str {
    match source {
        TriggerMatchSource::Cache => "cache",
        TriggerMatchSource::TriggerDefinition => "definition",
    }
}

/// Format one [`TriggerMatch`] as a chooser row:
/// `name — GUID (source, roles)` where `roles` is `unlock`, `unhide`,
/// `unlock+unhide` or omitted when neither flag is set.
///
/// The name is `match.name`; when empty the text dictionary translation of
/// the GUID is used, else the GUID itself.
pub fn trigger_choice_label(match_: &TriggerMatch, texts: &dyn TriggerTextSource) -> String {
    let guid_text = match_.guid.to_string();
    let name = match_.name.trim();
    let name = if name.is_empty() {
        translated_name(texts, match_.guid).unwrap_or_else(|| guid_text.clone())
    } else {
        name.to_owned()
    };
    let roles = match (match_.unlock, match_.unhide) {
        (true, true) => ", unlock+unhide",
        (true, false) => ", unlock",
        (false, true) => ", unhide",
        (false, false) => "",
    };
    format!(
        "{name} — {guid_text} ({}{roles})",
        source_label(match_.source)
    )
}

fn unique_entries(labels: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut entries: Vec<String> = Vec::new();
    for label in labels {
        let mut candidate = label.clone();
        let mut occurrence = 1usize;
        while entries.contains(&candidate) {
            occurrence += 1;
            candidate = format!("{label} (#{occurrence})");
        }
        entries.push(candidate);
    }
    entries
}

/// Format all matches as unique chooser rows (order = match index order;
/// duplicate labels get a ` (#2)`, ` (#3)`, … suffix so the selected entry
/// maps back to the exact match index even when the dialog sorts rows).
pub fn trigger_choice_entries(
    matches: &[TriggerMatch],
    texts: &dyn TriggerTextSource,
) -> Vec<String> {
    unique_entries(
        matches
            .iter()
            .map(|match_| trigger_choice_label(match_, texts)),
    )
}

fn import_source_label(source: TriggerImportSource) -> &'static str {
    match source {
        TriggerImportSource::TriggerDefinition => "definition",
        TriggerImportSource::Cache => "cache",
        TriggerImportSource::Caller => "candidate",
    }
}

fn candidate_id_text(candidate: &TriggerImportCandidate) -> String {
    let id = candidate.trigger_id.trim();
    if !id.is_empty() {
        return id.to_owned();
    }
    candidate
        .path
        .as_ref()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "?".to_owned())
}

/// Format one [`TriggerImportCandidate`] as a picker row:
/// `name — ID (source[, Template])`.
pub fn trigger_import_label(
    candidate: &TriggerImportCandidate,
    texts: &dyn TriggerTextSource,
) -> String {
    let id = candidate_id_text(candidate);
    let name = candidate.name.trim();
    let name = if name.is_empty() {
        let numeric = id.parse::<u32>().ok().map(Guid::new);
        numeric
            .and_then(|guid| translated_name(texts, guid))
            .unwrap_or_else(|| id.clone())
    } else {
        name.to_owned()
    };
    let template = candidate
        .template
        .as_deref()
        .map(str::trim)
        .filter(|template| !template.is_empty())
        .map(|template| format!(", {template}"))
        .unwrap_or_default();
    format!(
        "{name} — {id} ({}{template})",
        import_source_label(candidate.source)
    )
}

/// Unique chooser rows for all import candidates (same uniquifier as
/// [`trigger_choice_entries`]).
pub fn trigger_import_entries(
    candidates: &[TriggerImportCandidate],
    texts: &dyn TriggerTextSource,
) -> Vec<String> {
    unique_entries(
        candidates
            .iter()
            .map(|candidate| trigger_import_label(candidate, texts)),
    )
}

// ---------------------------------------------------------------------------
// Generic QUICKCHOICE list wrapper
// ---------------------------------------------------------------------------

/// Non-blocking native `QUICKCHOICE` wrapper used by the trigger chooser and
/// the trigger import picker: `$NUMSEL=1`, `$CHECKBOXES=0`, ascending sort;
/// the result is mapped from the selected entry text back to its index in
/// `entries`.
pub struct TriggerPickList {
    choice: QuickChoice,
    entries: Vec<String>,
    finished: bool,
    accepted: bool,
    chosen: Option<usize>,
}

impl TriggerPickList {
    /// Open the dialog with `entries` as choices (already formatted unique
    /// rows). `texts` is the dialog's `TEXTFORID` dictionary.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        title0: &str,
        title1: &str,
        entries: &[String],
        texts: &GameTexts,
        width: i32,
        height: i32,
    ) -> Result<Self, String> {
        let choices: Vec<String> = entries.to_vec();
        let params = QuickChoiceParams {
            parent,
            lang,
            title0,
            title1,
            choices: &choices,
            numsel: 1,
            checkboxes: 0,
            width,
            height,
            sort: true,
            single: 0,
            show_regions: false,
            region_of: None,
            texts,
        };
        let choice = QuickChoice::open(params, resources)?;
        Ok(Self {
            choice,
            entries: entries.to_vec(),
            finished: false,
            accepted: false,
            chosen: None,
        })
    }

    /// The native F09 form (`$QTITLE0`, `$QTITLE1`, `$QPICKLIST2`, `$OK`,
    /// `$CANCEL`).
    pub fn form(&self) -> &NativeForm {
        &self.choice.form
    }

    /// Rows in match/candidate index order.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// `true` after OK/Enter/double-click accepted or cancel/Esc/close.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// `true` when finished through OK/Enter/double-click.
    pub fn is_accepted(&self) -> bool {
        self.accepted
    }

    /// Index into `entries` of the accepted row (`None` while open or on
    /// cancel).
    pub fn chosen_index(&self) -> Option<usize> {
        if self.accepted { self.chosen } else { None }
    }

    /// Selected entry text.
    pub fn chosen_entry(&self) -> Option<&str> {
        self.chosen_index()
            .and_then(|index| self.entries.get(index))
            .map(String::as_str)
    }

    /// Feed one synthetic/native event. Returns `true` when finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.finished {
            return true;
        }
        let done = self.choice.handle_event(event);
        if done {
            self.finished = true;
            self.accepted = self.choice.accepted;
            if self.accepted
                && let Some(result) = &self.choice.result
            {
                let selected = result.split('|').next().unwrap_or(result);
                self.chosen = self.entries.iter().position(|entry| entry == selected);
            }
        }
        self.finished
    }
}

// ---------------------------------------------------------------------------
// Trigger match chooser (FINDTRIGGERS 63446–63469)
// ---------------------------------------------------------------------------

/// Non-blocking native trigger chooser for the `FINDTRIGGERS` multiple-candidate
/// dialogs. Open with [`Self::open`], feed events with [`Self::handle_event`],
/// then read [`Self::chosen_index`].
pub struct TriggerChooser {
    list: TriggerPickList,
    matches_len: usize,
}

impl TriggerChooser {
    /// Open the chooser for `matches` (must be non-empty) with titles
    /// `title0`/`title1`. `texts` is used for labels (fallback names) and as
    /// the dialog's text dictionary.
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        matches: &[TriggerMatch],
        texts: &GameTexts,
        title0: &str,
        title1: &str,
    ) -> Result<Self, String> {
        if matches.is_empty() {
            return Err("no trigger matches to choose from".to_owned());
        }
        let entries = trigger_choice_entries(matches, texts);
        let list = TriggerPickList::open(
            parent,
            lang,
            resources,
            title0,
            title1,
            &entries,
            texts,
            TRIGGER_CHOICE_WIDTH,
            TRIGGER_CHOICE_HEIGHT,
        )?;
        Ok(Self {
            list,
            matches_len: matches.len(),
        })
    }

    /// The native F09 form.
    pub fn form(&self) -> &NativeForm {
        self.list.form()
    }

    /// Formatted chooser rows in match order.
    pub fn entries(&self) -> &[String] {
        self.list.entries()
    }

    /// Feed one event; returns `true` when the chooser finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        self.list.handle_event(event)
    }

    /// `true` after accept or cancel.
    pub fn is_finished(&self) -> bool {
        self.list.is_finished()
    }

    /// `true` when accepted (not cancelled).
    pub fn is_accepted(&self) -> bool {
        self.list.is_accepted()
    }

    /// Chosen match index (`None` while open, on cancel, or out of range).
    pub fn chosen_index(&self) -> Option<usize> {
        let index = self.list.chosen_index()?;
        (index < self.matches_len).then_some(index)
    }
}

fn run_chooser_modal(
    mut chooser: TriggerChooser,
    parent: HWND,
    mut hook: Option<&mut dyn FnMut(&mut TriggerChooser)>,
) -> Option<usize> {
    let has_parent = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    if let Some(hook) = hook.as_mut() {
        hook(&mut chooser);
    }
    while !chooser.is_finished() {
        if !pump_messages(10) {
            unsafe {
                PostQuitMessage(0);
            }
            break;
        }
        for event in drain_events() {
            if chooser.handle_event(event) {
                break;
            }
        }
    }
    let result = chooser.chosen_index();
    drop(chooser);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
        }
    }
    result
}

/// Blocking trigger-match chooser with explicit titles: opens
/// [`TriggerChooser`], pumps messages, disables `parent` while open and
/// re-enables/focuses it afterwards.
///
/// * `matches.is_empty()` → `None` without opening a dialog.
/// * exactly one match → `Some(0)` without a dialog (AutoIt only opens
///   `QUICKCHOICE` for `$TRARR[0] > 1`).
/// * multiple matches → native `QUICKCHOICE`; `None` on cancel.
pub fn choose_trigger_match_titled(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    matches: &[TriggerMatch],
    texts: &GameTexts,
    title0: &str,
    title1: &str,
) -> Option<usize> {
    choose_trigger_match_with_hook(
        parent, lang, resources, matches, texts, title0, title1, None,
    )
}

/// [`choose_trigger_match_titled`] with a test/embedding hook run once right
/// after the dialog opens (before the message pump starts).
#[allow(clippy::too_many_arguments)]
pub fn choose_trigger_match_with_hook(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    matches: &[TriggerMatch],
    texts: &GameTexts,
    title0: &str,
    title1: &str,
    hook: Option<&mut dyn FnMut(&mut TriggerChooser)>,
) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    if matches.len() == 1 {
        return Some(0);
    }
    let chooser =
        match TriggerChooser::open(parent, lang, resources, matches, texts, title0, title1) {
            Ok(chooser) => chooser,
            Err(error) => {
                message_box(
                    parent,
                    &format!("Could not open the trigger chooser: {error}"),
                    APP_TITLE,
                    0x30,
                );
                return None;
            }
        };
    run_chooser_modal(chooser, parent, hook)
}

/// Blocking trigger chooser with generic titles ("Multiple triggers found" /
/// "Select unlock trigger"-independent "Select trigger").
pub fn choose_trigger_match(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    matches: &[TriggerMatch],
    texts: &GameTexts,
) -> Option<usize> {
    let title0 = translate(lang, "Multiple triggers found");
    let title1 = translate(lang, "Select trigger");
    choose_trigger_match_titled(parent, lang, resources, matches, texts, &title0, &title1)
}

/// Blocking trigger chooser with the role-specific `FINDTRIGGERS` titles:
/// `Unlock` → "Select unlock trigger", `Unhide` → "Select unhide trigger"
/// (both titled "Multiple triggers found").
pub fn choose_trigger_match_for_role(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    matches: &[TriggerMatch],
    texts: &GameTexts,
    role: TriggerRole,
) -> Option<usize> {
    let title0 = translate(lang, "Multiple triggers found");
    let title1 = match role {
        TriggerRole::Unlock => translate(lang, "Select unlock trigger"),
        TriggerRole::Unhide => translate(lang, "Select unhide trigger"),
    };
    choose_trigger_match_titled(parent, lang, resources, matches, texts, &title0, &title1)
}

// ---------------------------------------------------------------------------
// TriggerChoiceResolver bridge
// ---------------------------------------------------------------------------

fn definition_to_match(
    definition: &TriggerDefinitionFile,
    role: TriggerRole,
    texts: Option<&GameTexts>,
) -> TriggerMatch {
    let guid = definition
        .trigger_guid
        .or(definition.trigger_id)
        .unwrap_or_else(|| Guid::new(0));
    let file_stem = definition
        .path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    let name = definition
        .name
        .clone()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .or_else(|| texts.and_then(|texts| translated_name(texts, guid)))
        .unwrap_or_else(|| {
            if file_stem.is_empty() {
                guid.to_string()
            } else {
                file_stem
            }
        });
    TriggerMatch {
        guid,
        trigger_id: definition.trigger_id,
        name,
        path: definition.path.clone(),
        source: TriggerMatchSource::TriggerDefinition,
        unlock: role == TriggerRole::Unlock,
        unhide: role == TriggerRole::Unhide,
    }
}

/// Adapter from the requirement's match-chooser interface
/// (`FnMut(&[TriggerMatch]) -> Option<usize>`) to the backend
/// [`TriggerChoiceResolver`] used by `trigger_output::resolve_triggers`.
///
/// Converts each `TriggerDefinitionFile` candidate into a [`TriggerMatch`]
/// (`source = TriggerDefinition`, role flag set, name from `Standard/Name`,
/// optional text dictionary, or file stem) and calls the closure with that
/// slice. `None` (cancel) or an out-of-range index resolves to `None`, so the
/// backend applies its legacy first-candidate fallback.
pub struct TriggerChoiceAdapter<'a, 't> {
    chooser: &'a mut (dyn FnMut(&[TriggerMatch]) -> Option<usize> + 't),
    texts: Option<&'a GameTexts>,
}

impl<'a, 't> TriggerChoiceAdapter<'a, 't> {
    /// Wrap a closure; candidate names fall back to `Standard/Name` /
    /// file stem.
    pub fn new(chooser: &'a mut (dyn FnMut(&[TriggerMatch]) -> Option<usize> + 't)) -> Self {
        Self {
            chooser,
            texts: None,
        }
    }

    /// Wrap a closure with `GameTexts` fallback for candidates without a
    /// `Standard/Name`.
    pub fn with_texts(
        chooser: &'a mut (dyn FnMut(&[TriggerMatch]) -> Option<usize> + 't),
        texts: &'a GameTexts,
    ) -> Self {
        Self {
            chooser,
            texts: Some(texts),
        }
    }
}

impl TriggerChoiceResolver for TriggerChoiceAdapter<'_, '_> {
    fn choose(&mut self, role: TriggerRole, candidates: &[TriggerDefinitionFile]) -> Option<usize> {
        if candidates.is_empty() {
            return None;
        }
        let matches: Vec<TriggerMatch> = candidates
            .iter()
            .map(|definition| definition_to_match(definition, role, self.texts))
            .collect();
        let chosen = (self.chooser)(&matches)?;
        (chosen < matches.len()).then_some(chosen)
    }
}

/// Full `$BTFINDTRIGGER` workflow with native pickers: runs
/// `trigger_output::resolve_triggers` with `force = true` and a
/// [`TriggerChoiceAdapter`] that calls [`choose_trigger_match_for_role`].
/// Role titles are inferred from the candidate flags (all unlock-only → unlock
/// title, all unhide-only → unhide title, mixed → unlock title).
#[allow(clippy::too_many_arguments)]
pub fn resolve_triggers_with_picker(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    store: &TriggerCacheStore,
    pools: &AssetPoolIndex,
    target: Guid,
    initial_state: &TriggerState,
    texts: &GameTexts,
) -> Result<TriggerFindReport, String> {
    find_triggers_with_picker(
        parent,
        lang,
        resources,
        store,
        pools,
        target,
        true,
        initial_state,
        texts,
    )
}

/// `FINDTRIGGERS($GUID, $FORCE)` (63313): without `force` the cache file is
/// used, which is what loading an object does.
#[allow(clippy::too_many_arguments)]
pub fn find_triggers_with_picker(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    store: &TriggerCacheStore,
    pools: &AssetPoolIndex,
    target: Guid,
    force: bool,
    initial_state: &TriggerState,
    texts: &GameTexts,
) -> Result<TriggerFindReport, String> {
    let mut picker = |matches: &[TriggerMatch]| -> Option<usize> {
        let role = if !matches.is_empty() && matches.iter().all(|item| item.unhide && !item.unlock)
        {
            TriggerRole::Unhide
        } else {
            TriggerRole::Unlock
        };
        choose_trigger_match_for_role(parent, lang, resources, matches, texts, role)
    };
    let mut adapter = TriggerChoiceAdapter::with_texts(&mut picker, texts);
    resolve_triggers(
        store,
        pools,
        target,
        force,
        initial_state,
        &mut adapter,
        texts,
    )
}

// ---------------------------------------------------------------------------
// Trigger import picker
// ---------------------------------------------------------------------------

/// Where a [`TriggerImportCandidate`] comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TriggerImportSource {
    /// `EditorFiles/Trigger/*.xml` definition (imported through
    /// `import_triggers` / `import_triggers_by_id`).
    TriggerDefinition,
    /// `EditorFiles/_tTriggers/<guid>.xml` saved state (restored, not
    /// imported as an XML asset).
    Cache,
    /// Caller-supplied candidate (e.g. mod trigger asset or parsed list).
    Caller,
}

/// One importable trigger candidate shown by [`TriggerImportPicker`] /
/// [`pick_trigger_import`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerImportCandidate {
    /// Numeric `IDFROMFILENAME` / cache GUID text (`""` when unknown; then
    /// `path` is required).
    pub trigger_id: String,
    /// Display name (empty → text dictionary lookup of `trigger_id`).
    pub name: String,
    /// Known XML file (definition/cache path); when present the import reads
    /// this exact file instead of resolving `trigger_id` through `FILENAMEWILD`.
    pub path: Option<PathBuf>,
    /// Candidate origin (row source label + import behaviour).
    pub source: TriggerImportSource,
    /// Condition template when known (`ConditionEvent`, …).
    pub template: Option<String>,
    /// Target asset GUIDs referenced by the trigger actions, when known.
    pub asset_guids: Vec<Guid>,
    /// `Standard/GUID` of the trigger asset, when known.
    pub trigger_guid: Option<Guid>,
}

fn leading_digit_id(name: &str) -> Option<String> {
    let digits: String = name
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u64>().ok().map(|value| value.to_string())
    }
}

/// List importable trigger candidates from the legacy `EditorFiles` tree:
///
/// * every `Trigger/*.xml` definition (file-name order), parsed through
///   `import_triggers` for template/name/target assets; unparsable files are
///   listed with their file stem and no template so selecting them reports
///   the honest import error;
/// * every `_tTriggers/*.xml` cache file (sorted by GUID) as a restorable
///   state row.
///
/// `target` filters definition candidates to those whose action assets
/// contain the GUID and keeps only the cache row for that GUID. `_tAll`
/// fallback resolution (`FILENAMEWILD`) is performed by
/// `import_triggers_by_id` when a candidate is imported by ID.
pub fn trigger_import_candidates(
    editor_files: &Path,
    target: Option<Guid>,
    texts: &dyn TriggerTextSource,
) -> Vec<TriggerImportCandidate> {
    let mut candidates: Vec<TriggerImportCandidate> = Vec::new();
    let store = TriggerCacheStore::new(editor_files);
    if let Ok(files) = store.trigger_definition_files() {
        for path in files {
            let file_name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let file_stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("")
                .trim()
                .to_owned();
            let trigger_id = leading_digit_id(&file_name).unwrap_or_default();
            match import_triggers(&path, TriggerRole::Unlock, &TriggerState::default()) {
                Ok(outcome) => {
                    let trigger_guid = outcome.trigger_guid;
                    let asset_guids = outcome.asset_guids.clone();
                    if let Some(target) = target
                        && !asset_guids.contains(&target)
                    {
                        continue;
                    }
                    let name = outcome
                        .trigger_name
                        .clone()
                        .filter(|name| !name.trim().is_empty())
                        .or_else(|| trigger_guid.and_then(|guid| translated_name(texts, guid)))
                        .unwrap_or_else(|| {
                            if file_stem.is_empty() {
                                file_name.clone()
                            } else {
                                file_stem.clone()
                            }
                        });
                    candidates.push(TriggerImportCandidate {
                        trigger_id,
                        name,
                        path: Some(path),
                        source: TriggerImportSource::TriggerDefinition,
                        template: outcome.template,
                        asset_guids,
                        trigger_guid,
                    });
                }
                Err(_) => {
                    if target.is_some() {
                        continue;
                    }
                    candidates.push(TriggerImportCandidate {
                        trigger_id,
                        name: if file_stem.is_empty() {
                            file_name
                        } else {
                            file_stem
                        },
                        path: Some(path),
                        source: TriggerImportSource::TriggerDefinition,
                        template: None,
                        asset_guids: Vec::new(),
                        trigger_guid: None,
                    });
                }
            }
        }
    }
    let mut cache_entries: Vec<(u64, String, PathBuf)> = Vec::new();
    if let Ok(read_dir) = fs::read_dir(editor_files.join("_tTriggers")) {
        for entry in read_dir.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !name.to_ascii_lowercase().ends_with(".xml") {
                continue;
            }
            let Some(id) = leading_digit_id(name) else {
                continue;
            };
            let Ok(value) = id.parse::<u32>() else {
                continue;
            };
            cache_entries.push((u64::from(value), id, path));
        }
    }
    cache_entries.sort_by_key(|(value, _, _)| *value);
    for (value, id, path) in cache_entries {
        let target_guid = Guid::new(value as u32);
        if let Some(target) = target
            && target != target_guid
        {
            continue;
        }
        let name = translated_name(texts, target_guid).unwrap_or_else(|| id.clone());
        candidates.push(TriggerImportCandidate {
            trigger_id: id,
            name,
            path: Some(path),
            source: TriggerImportSource::Cache,
            template: None,
            asset_guids: vec![target_guid],
            trigger_guid: None,
        });
    }
    candidates
}

/// What the user selected in [`TriggerImportPicker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerImportSelection {
    /// Index into the candidate list passed to the picker.
    Candidate(usize),
    /// Manual XML file selection (`FILEDLG`).
    ManualFile,
}

/// Non-blocking native trigger import picker: a `QUICKCHOICE` list of
/// formatted candidate rows (Name/ID/Source/Template) plus an optional
/// "Browse trigger XML file..." row.
pub struct TriggerImportPicker {
    list: TriggerPickList,
    candidates: Vec<TriggerImportCandidate>,
    manual_index: Option<usize>,
    selection: Option<TriggerImportSelection>,
}

impl TriggerImportPicker {
    /// Open the picker. `role` selects the dialog subtitle ("Select unlock
    /// trigger" / "Select unhide trigger"). Returns `Err` when there is
    /// nothing to show (no candidates and `allow_manual_file == false`).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        candidates: &[TriggerImportCandidate],
        allow_manual_file: bool,
        role: TriggerRole,
        texts: &GameTexts,
    ) -> Result<Self, String> {
        let mut entries = trigger_import_entries(candidates, texts);
        let manual_index = if allow_manual_file {
            let index = entries.len();
            entries.push(MANUAL_FILE_LABEL.to_owned());
            Some(index)
        } else {
            None
        };
        if entries.is_empty() {
            return Err("no trigger candidates to import".to_owned());
        }
        let title0 = translate(lang, "Import original trigger");
        let title1 = match role {
            TriggerRole::Unlock => translate(lang, "Select unlock trigger"),
            TriggerRole::Unhide => translate(lang, "Select unhide trigger"),
        };
        let list = TriggerPickList::open(
            parent,
            lang,
            resources,
            &title0,
            &title1,
            &entries,
            texts,
            TRIGGER_IMPORT_WIDTH,
            TRIGGER_IMPORT_HEIGHT,
        )?;
        Ok(Self {
            list,
            candidates: candidates.to_vec(),
            manual_index,
            selection: None,
        })
    }

    /// The native F09 form.
    pub fn form(&self) -> &NativeForm {
        self.list.form()
    }

    /// Formatted picker rows (`candidates` first, then the manual entry when
    /// enabled).
    pub fn entries(&self) -> &[String] {
        self.list.entries()
    }

    /// Candidates shown by the picker.
    pub fn candidates(&self) -> &[TriggerImportCandidate] {
        &self.candidates
    }

    /// Feed one event; returns `true` when finished (accepted or cancelled).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.list.handle_event(event) && self.list.is_accepted() {
            if let Some(index) = self.list.chosen_index() {
                self.selection = if Some(index) == self.manual_index {
                    Some(TriggerImportSelection::ManualFile)
                } else if index < self.candidates.len() {
                    Some(TriggerImportSelection::Candidate(index))
                } else {
                    None
                };
            }
        }
        self.list.is_finished()
    }

    /// `true` after OK/Enter/double-click or cancel/Esc/close.
    pub fn is_finished(&self) -> bool {
        self.list.is_finished()
    }

    /// `true` when accepted (not cancelled).
    pub fn is_accepted(&self) -> bool {
        self.list.is_accepted()
    }

    /// Selection after a successful accept (`None` while open or cancelled).
    pub fn selected(&self) -> Option<TriggerImportSelection> {
        if self.is_accepted() {
            self.selection
        } else {
            None
        }
    }
}

fn run_picker_modal(
    mut picker: TriggerImportPicker,
    parent: HWND,
    mut hook: Option<&mut dyn FnMut(&mut TriggerImportPicker)>,
) -> Option<TriggerImportSelection> {
    let has_parent = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    if let Some(hook) = hook.as_mut() {
        hook(&mut picker);
    }
    while !picker.is_finished() {
        if !pump_messages(10) {
            unsafe {
                PostQuitMessage(0);
            }
            break;
        }
        for event in drain_events() {
            if picker.handle_event(event) {
                break;
            }
        }
    }
    let selection = picker.selected();
    drop(picker);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
        }
    }
    selection
}

/// Resolve one [`TriggerImportCandidate`] into an [`ImportTriggerOutcome`]:
///
/// * `Cache` candidates restore `_tTriggers/<guid>.xml` through
///   `TriggerCacheStore::load_state` and return a synthetic outcome carrying
///   the restored state (`mode`, `file`, `asset_guids = [target]`; no
///   `template`/`update`/`trigger_guids`);
/// * candidates with `path` import that exact XML file via `import_triggers`;
/// * candidates with only a numeric `trigger_id` resolve through
///   `import_triggers_by_id` (`FILENAMEWILD` incl. `_tAll` fallback).
///
/// Returns `Ok(None)` when `FILENAMEWILD` finds no definition file; errors are
/// returned as `Err(String)`.
pub fn import_from_candidate(
    candidate: &TriggerImportCandidate,
    editor_files: &Path,
    role: TriggerRole,
    state: &TriggerState,
) -> Result<Option<ImportTriggerOutcome>, String> {
    if candidate.source == TriggerImportSource::Cache {
        let store = TriggerCacheStore::new(editor_files);
        let Some(id) = candidate
            .trigger_id
            .trim()
            .parse::<u32>()
            .ok()
            .map(Guid::new)
        else {
            return Err(format!(
                "trigger cache candidate {:?} has no numeric GUID",
                candidate.trigger_id
            ));
        };
        let restored = store
            .load_state(id)
            .map_err(|error| format!("Could not restore trigger cache for {id}: {error}"))?;
        let Some(restored) = restored else {
            return Err(format!(
                "trigger cache {} is missing",
                store.cache_path(id).display()
            ));
        };
        let file = candidate
            .path
            .clone()
            .unwrap_or_else(|| store.cache_path(id));
        return Ok(Some(ImportTriggerOutcome {
            file,
            role,
            template: None,
            mode: Some(restored.state.mode),
            trigger_guid: None,
            trigger_name: None,
            trigger_guids: Vec::new(),
            asset_guids: vec![id],
            update: None,
            state: restored.state,
            info: None,
            warnings: restored.warnings,
        }));
    }
    if let Some(path) = &candidate.path {
        return import_triggers(path, role, state).map(Some);
    }
    let trigger_id = candidate.trigger_id.trim();
    if trigger_id.is_empty() {
        return Err("trigger candidate has neither a file nor a numeric trigger ID".to_owned());
    }
    import_triggers_by_id(editor_files, trigger_id, role, state)
}

/// Inputs of [`pick_trigger_import`] / [`pick_trigger_import_with_hook`].
#[derive(Debug, Clone, Copy)]
pub struct TriggerImportPickOptions<'a> {
    /// Candidate list (built with [`trigger_import_candidates`] or supplied by
    /// the caller).
    pub candidates: &'a [TriggerImportCandidate],
    /// Import role: `Unlock` = legacy mode 0 (binds both halves), `Unhide` =
    /// mode 1 (sets only the unhide half).
    pub role: TriggerRole,
    /// Editor trigger state the import is applied to.
    pub state: &'a TriggerState,
    /// `EditorFiles` root for `_tAll` fallback / cache restoration / default
    /// manual folder (`<editor_files>/Trigger`).
    pub editor_files: &'a Path,
    /// Append a "Browse trigger XML file..." row that opens `FILEDLG`.
    pub allow_manual_file: bool,
    /// Folder used by `FILEDLG`; `None` → `<editor_files>/Trigger`.
    pub manual_folder: Option<&'a Path>,
}

impl<'a> TriggerImportPickOptions<'a> {
    /// Options with the manual XML file row enabled and the default
    /// `EditorFiles/Trigger` folder.
    pub fn new(
        candidates: &'a [TriggerImportCandidate],
        role: TriggerRole,
        state: &'a TriggerState,
        editor_files: &'a Path,
    ) -> Self {
        Self {
            candidates,
            role,
            state,
            editor_files,
            allow_manual_file: true,
            manual_folder: None,
        }
    }
}

/// Blocking manual XML trigger import through `FILEDLG` (folder
/// `trigger_folder`, filter `*.xml`, title "Import original trigger"): on OK
/// the chosen path is imported with `import_triggers(path, role, state)`.
/// Returns `None` on cancel/close or on an import error (which is reported in
/// a native message box).
pub fn pick_trigger_import_file(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    trigger_folder: &Path,
    role: TriggerRole,
    state: &TriggerState,
) -> Option<ImportTriggerOutcome> {
    pick_trigger_import_file_with_hook(parent, lang, resources, trigger_folder, role, state, None)
}

/// [`pick_trigger_import_file`] with a test/embedding hook receiving the open
/// `FileDlgDialog` before the pump loop starts.
pub fn pick_trigger_import_file_with_hook(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    trigger_folder: &Path,
    role: TriggerRole,
    state: &TriggerState,
    mut hook: Option<&mut dyn FnMut(&mut FileDlgDialog)>,
) -> Option<ImportTriggerOutcome> {
    let title = translate(lang, "Import original trigger");
    let folder = trigger_folder.to_string_lossy().into_owned();
    let options = FileDlgOptions {
        title: &title,
        folder: &folder,
        filter: "*.xml",
        must_exist: true,
    };
    let mut dialog = match FileDlgDialog::open(resources, lang, parent, &options) {
        Ok(dialog) => dialog,
        Err(error) => {
            message_box(
                parent,
                &format!("Could not open the trigger file dialog: {error}"),
                APP_TITLE,
                0x30,
            );
            return None;
        }
    };
    let has_parent = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    if let Some(hook) = hook.as_mut() {
        hook(&mut dialog);
    }
    while !dialog.done {
        if !pump_messages(10) {
            unsafe {
                PostQuitMessage(0);
            }
            break;
        }
        for event in drain_events() {
            if dialog.handle_event(event) {
                break;
            }
        }
    }
    let chosen = if dialog.accepted {
        dialog.result.clone()
    } else {
        None
    };
    drop(dialog);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
        }
    }
    let chosen = chosen?;
    let path = PathBuf::from(chosen);
    match import_triggers(&path, role, state) {
        Ok(outcome) => Some(outcome),
        Err(error) => {
            message_box(
                parent,
                &format!("Could not import trigger {}: {error}", path.display()),
                APP_TITLE,
                0x30,
            );
            None
        }
    }
}

/// Blocking `$BTIMPORTTRIGGER` picker: shows [`TriggerImportPicker`] (or goes
/// straight to `FILEDLG` when there are no candidates and `allow_manual_file`
/// is set), then resolves the selection into an `ImportTriggerOutcome`.
///
/// Returns `None` when there is nothing to choose from, on cancel, or when
/// the import fails (error shown in a native message box).
pub fn pick_trigger_import(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &TriggerImportPickOptions<'_>,
    texts: &GameTexts,
) -> Option<ImportTriggerOutcome> {
    pick_trigger_import_with_hook(parent, lang, resources, options, texts, None)
}

/// [`pick_trigger_import`] with a test/embedding hook receiving the open
/// [`TriggerImportPicker`] before the pump loop starts. (The manual XML row
/// opens a second blocking `FILEDLG`; test that path through
/// [`pick_trigger_import_file_with_hook`].)
pub fn pick_trigger_import_with_hook(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &TriggerImportPickOptions<'_>,
    texts: &GameTexts,
    hook: Option<&mut dyn FnMut(&mut TriggerImportPicker)>,
) -> Option<ImportTriggerOutcome> {
    let manual_folder = options
        .manual_folder
        .map(Path::to_path_buf)
        .unwrap_or_else(|| options.editor_files.join("Trigger"));
    if options.candidates.is_empty() {
        if !options.allow_manual_file {
            return None;
        }
        return pick_trigger_import_file(
            parent,
            lang,
            resources,
            &manual_folder,
            options.role,
            options.state,
        );
    }
    let picker = match TriggerImportPicker::open(
        parent,
        lang,
        resources,
        options.candidates,
        options.allow_manual_file,
        options.role,
        texts,
    ) {
        Ok(picker) => picker,
        Err(error) => {
            message_box(
                parent,
                &format!("Could not open the trigger import picker: {error}"),
                APP_TITLE,
                0x30,
            );
            return None;
        }
    };
    match run_picker_modal(picker, parent, hook) {
        Some(TriggerImportSelection::Candidate(index)) => {
            let candidate = options.candidates.get(index)?;
            match import_from_candidate(
                candidate,
                options.editor_files,
                options.role,
                options.state,
            ) {
                Ok(Some(outcome)) => Some(outcome),
                Ok(None) => {
                    message_box(
                        parent,
                        &format!(
                            "No trigger definition file was found for trigger ID {}.",
                            candidate_id_text(candidate)
                        ),
                        APP_TITLE,
                        0x40,
                    );
                    None
                }
                Err(error) => {
                    message_box(
                        parent,
                        &format!("Could not import trigger: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                    None
                }
            }
        }
        Some(TriggerImportSelection::ManualFile) => pick_trigger_import_file(
            parent,
            lang,
            resources,
            &manual_folder,
            options.role,
            options.state,
        ),
        None => None,
    }
}

// ---------------------------------------------------------------------------
// Import / find -> UI snapshot
// ---------------------------------------------------------------------------

/// State plus the trigger-panel snapshot editors apply to their controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerUiUpdate {
    /// Resulting trigger state (after an import or `FINDTRIGGERS`).
    pub state: TriggerState,
    /// Radio/layout/target values from `trigger_output::trigger_ui_snapshot`.
    pub snapshot: TriggerUiSnapshot,
}

/// Build a [`TriggerUiUpdate`] for `state` (`trigger_ui_snapshot`).
pub fn trigger_ui_update(state: TriggerState, texts: &dyn TriggerTextSource) -> TriggerUiUpdate {
    TriggerUiUpdate {
        state,
        snapshot: trigger_ui_snapshot(&state, texts),
    }
}

/// Convert an `IMPORTTRIGGERS` result into the state + UI snapshot editors
/// apply to the trigger panel (checked radio `snapshot.checked_radio`,
/// `snapshot.layout.updates` with `trigger_control_var`, target rows with
/// `trigger_target_vars`).
pub fn apply_import_outcome(
    outcome: &ImportTriggerOutcome,
    texts: &dyn TriggerTextSource,
) -> TriggerUiUpdate {
    trigger_ui_update(outcome.state, texts)
}

/// Convert a `FINDTRIGGERS` report (`resolve_triggers`) into the state + UI
/// snapshot; `None` when the outcome has no state (`NoTriggerDefinitions`).
pub fn apply_find_report(
    report: &TriggerFindReport,
    texts: &dyn TriggerTextSource,
) -> Option<TriggerUiUpdate> {
    report.state.map(|state| trigger_ui_update(state, texts))
}

// ---------------------------------------------------------------------------
// Trigger target pickers (`CHECKTRIGGERRADIO` 52262–52321 / `TEXTFORID`)
// ---------------------------------------------------------------------------

/// Width passed to the F07 `QUICKFROMDICT` target picker (source QuickLoad is
/// 780×640; the shared picker helper uses 400×300).
pub const TRIGGER_TARGET_PICKER_WIDTH: i32 = 400;
/// Height passed to the F07 `QUICKFROMDICT` target picker.
pub const TRIGGER_TARGET_PICKER_HEIGHT: i32 = 300;
/// `$FLTALLBUILDINGS` (39320): public buildings + monuments.
pub const TRIGGER_ALL_BUILDINGS_FILTER: &str = "_tPublicAll;_bMonument";
/// Population target list (`QUICKLOAD("", "_lPopulation", 0, 0, ...)`,
/// 52299 and 52311).
pub const TRIGGER_POPULATION_FILTER: &str = "_lPopulation";
/// Object target list (52263/52281):
/// `"_tFarmsAll;_tFactoriesAll;" & $FLTALLBUILDINGS &
/// ";_sShipsAll;_tFarmsMods;_tFactoriesMods;_sShipsMods;_tPublicMods"`.
pub const TRIGGER_OBJECT_FILTER: &str = "_tFarmsAll;_tFactoriesAll;_tPublicAll;_bMonument;_sShipsAll;_tFarmsMods;_tFactoriesMods;_sShipsMods;_tPublicMods";

/// Exact `QUICKLOAD` filter used by `CHECKTRIGGERRADIO` for one of the four
/// trigger target buttons.
///
/// * [`TriggerTargetKind::UnhidePopulation`] / [`TriggerTargetKind::UnlockPopulation`]
///   → `"_lPopulation"` (lines 52299 / 52311, tag 0).
/// * [`TriggerTargetKind::UnhideObject`] / [`TriggerTargetKind::UnlockObject`]
///   → the expanded multi-folder object filter built from `$FLTALLBUILDINGS`
///   (lines 52263 / 52281, line 39320, tag 1).
pub fn trigger_target_filter(kind: TriggerTargetKind) -> &'static str {
    match kind {
        TriggerTargetKind::UnhidePopulation | TriggerTargetKind::UnlockPopulation => {
            TRIGGER_POPULATION_FILTER
        }
        TriggerTargetKind::UnhideObject | TriggerTargetKind::UnlockObject => TRIGGER_OBJECT_FILTER,
    }
}

/// Read one cache list with a lossy UTF-8 decode when `picker_support`'s
/// strict reader rejects the file. The shipped `_lPopulation/xml.list`
/// contains a Latin-1 `Ä` byte (`114330 [Älteste].xml`), which makes the
/// strict `read_to_string` path return no rows; this fallback keeps the
/// shipped population targets visible and is read-only.
fn lossy_cache_entries(editor_files: &Path, folder: &str) -> Vec<PickerEntry> {
    let Some(dir) = resolve_folder(editor_files, folder) else {
        return Vec::new();
    };
    let Ok(bytes) = fs::read(dir.join("xml.list")) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut out: Vec<PickerEntry> = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        let Some((guid, fallback)) = parse_list_file_name(line) else {
            continue;
        };
        if out.iter().any(|entry| entry.guid == guid) {
            continue;
        }
        out.push(PickerEntry {
            name: fallback.clone(),
            fallback,
            guid,
        });
    }
    out
}

fn target_filter_entries(resources: &Resources, filter: &str) -> Vec<PickerEntry> {
    let Some(editor_files) = resources.editor_files.as_deref() else {
        return Vec::new();
    };
    let mut out: Vec<PickerEntry> = Vec::new();
    for folder in filter_folders(resources, filter) {
        let mut folder_entries = list_cache_entries(resources, &folder);
        if folder_entries.is_empty() {
            folder_entries = lossy_cache_entries(editor_files, &folder);
        }
        for entry in folder_entries {
            if !out.iter().any(|existing| existing.guid == entry.guid) {
                out.push(entry);
            }
        }
    }
    out
}

/// Entries offered by the target picker for `kind`, expanded through
/// `picker_support::filter_folders` / `list_cache_entries` (with the
/// Latin-1-safe fallback above for the shipped `_lPopulation` cache) and
/// labelled with `TEXTFORID` via `picker_support::apply_texts`. Read-only;
/// empty when the `EditorFiles` caches are not available.
pub fn trigger_target_entries(
    resources: &Resources,
    texts: &GameTexts,
    kind: TriggerTargetKind,
) -> Vec<PickerEntry> {
    let mut entries = target_filter_entries(resources, trigger_target_filter(kind));
    apply_texts(&mut entries, texts);
    entries
}

/// `TEXTFORID`-style label for a trigger target value (44854–44868):
/// empty or `"0"` returns `""`, translated IDs return their text and unknown
/// IDs keep the raw value. (The target-button handlers store `""` when no
/// target is selected; there is no `"-"` placeholder in the AutoIt source.)
pub fn trigger_target_label(texts: &GameTexts, value: &str) -> String {
    let value = value.trim();
    if value.is_empty() || value == "0" {
        return String::new();
    }
    let label = texts.text_for_id(value);
    if label.is_empty() {
        value.to_owned()
    } else {
        label
    }
}

/// Native blocking chooser for the four `CHECKTRIGGERRADIO` trigger target
/// buttons (`$BTTRIGGERUNHIDEPOPULATION`, `$BTTRIGGERUNLOCKPOPULATION`,
/// `$BTTRIGGERUNHIDEOBJECT`, `$BTTRIGGERUNLOCKOBJECT`). Opens the F07
/// `QUICKFROMDICT` picker (`picker_support::pick_entries`, 400×300) over
/// [`trigger_target_entries`] and returns the selected GUID or `None` on
/// cancel/empty list. The source has no clear row, so `Some("")` is never
/// returned; clearing is editor-side (52482–52500). `initial` is kept for
/// call-site symmetry (F07 has no initial-row parameter).
pub fn pick_trigger_target(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    kind: TriggerTargetKind,
    initial: &str,
) -> Option<String> {
    let _ = initial;
    let entries = trigger_target_entries(resources, texts, kind);
    if entries.is_empty() {
        return None;
    }
    let title = translate(lang, "Choose Object");
    pick_entries(
        parent,
        lang,
        resources,
        texts,
        "",
        &title,
        &entries,
        TRIGGER_TARGET_PICKER_WIDTH,
        TRIGGER_TARGET_PICKER_HEIGHT,
        true,
    )
}
