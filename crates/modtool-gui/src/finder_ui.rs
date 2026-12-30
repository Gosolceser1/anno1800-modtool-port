//! Native global finder tool (`GLOBALFINDER`, form `F55`).
//!
//! Source: `_research/autoit/AssetEditor.decoded.au3` 71287–71504
//! (`GLOBALFINDER`, 608×208 popup `$DLGGETVAL`), `FINDASSET` 70669–70702,
//! `INITVALIDASSETS` 44265–44282, `EDITORFROMTEMPLATE` 47306–47330,
//! `MODGETTEMPLATE` 66930–66939 and the `WM_COMMAND` `EN_CHANGE` hook
//! 45304–45312 (`$HWND = $DLGGETVAL` → `$G_GLOBAL_FINDER = 7701`).
//!
//! | AutoIt | Lines | Rust |
//! |---|---|---|
//! | `GLOBALFINDER($TEXT, $PARENT, $DEF)` | 71287–71504 | [`FinderDialog`], [`global_finder`] |
//! | `FINDASSET` | 70669–70702 | [`FinderCatalog::search`] |
//! | `INITVALIDASSETS` | 44265–44282 | [`FinderCatalog::from_resources`] |
//! | `EDITORFROMTEMPLATE` | 47306–47330 | [`editor_from_template`] |
//! | `MODGETTEMPLATE` | 66930–66939 | `icons::mod_get_template` |
//! | `QUICKDICT("Multiple entries", "Choose an object", ..., 540, 420, 1, 2)` | 71431 | `pickers::QuickFromDictDialog` |
//! | `$LASTUSERINPUT` | 39076 | `dialogs::last_user_input` / `set_last_user_input` |
//!
//! # Ported behaviour (1:1)
//!
//! * Forms: generated F55 table (`form_data_extra::form("F55")`, 19 controls,
//!   0 menus, 0 skipped) — frame pictures, `$DTEXT` (12 pt bold double-blue),
//!   `$DSTATUS1`/`$DSTATUS2`, "Name" / "GUID" / "Template" / "Count" labels,
//!   `$DUSERINPUTOVER` green, `$DUSERINPUTGUID` yellow, `$DUSERINPUTTEMPLATE`
//!   blue, `$DUSERINPUTCOUNT` button, "Type to find (name or GUID)",
//!   `$DUSERINPUT`, `$_OK` ("Load object", green, initially disabled) and
//!   `$_NO` ("Cancel").
//! * Created hidden with `owner: Some(parent)` centred on the canonical
//!   1600×692 editor (`owner_offset = ((1600-608)/2, (692-208)/2) = (496, 242)`).
//! * `$DTEXT` prompt, `$DUSERINPUT` default (`$DEF`, or `$LASTUSERINPUT` when
//!   `$DEF` is empty), focus on `$DUSERINPUT`.
//! * Typing (`EN_CHANGE`) arms the 500 ms debounce (`$G_GLOBAL_FINDER =
//!   7701` → `STARTTIMER` → 7702). After 500 ms, text longer than 2 characters
//!   and different from `$OLDTEXT` runs `FINDASSET`: GUID or name contains the
//!   query (case-insensitive `StringInStr`), then keeps entries where
//!   `EDITORFROMTEMPLATE(MODGETTEMPLATE(guid))` or
//!   (`$G_GLOBAL_SEARCH = 1` and `TEXTFORID(guid) != guid`).
//! * First match fills `$DUSERINPUTOVER` (+ tooltip), `$DUSERINPUTGUID`,
//!   `$DUSERINPUTTEMPLATE`; `$DUSERINPUTCOUNT` = match count with green
//!   (1) / red (>1) / back colour (0); status labels
//!   "Press ENTER to load!" (1) or "Multiple entries" + "Press TAB to select,
//!   ENTER to load!" (>1); `$_OK` enabled when `$DUSERINPUTGUID` is non-empty.
//! * Clicking `$DUSERINPUTCOUNT`/`$DUSERINPUTTEMPLATE`/`$DUSERINPUTOVER`/
//!   `$DUSERINPUTGUID` or pressing Tab with more than one match opens
//!   `QUICKDICT` (540×420, `$NUMSEL=-1`, `$CHECKBOXES=0`, sort, `$SHOWREGIONS=2`,
//!   title0 "Multiple entries", title1 "Choose an object") and applies the
//!   chosen GUID (input = translated name, count "1", green, template, GUID).
//! * Enter / `$_OK` returns the GUID text and stores `$LASTUSERINPUT` =
//!   input text; Esc / `$_NO` / close returns `None`.
//!
//! # Catalog data
//!
//! `$ODICTVALIDASSETS` is built from every `xml.list` below
//! `EditorFiles\` (line GUID = `Int(line)`, value = `TEXTFORID(GUID)`,
//! de-duplicated in first-seen order) plus `EditorFiles\_tAll\*_MOD].xml`
//! filenames. Templates come from `EditorFiles\_tAll\<guid> *.xml`
//! (`icons::mod_get_template`). The shipped 5.5 distribution has no `_tAll`
//! folder, so template lookups return `""` there; the diagnostic flag
//! [`FinderCatalog::has_templates`] reports this and callers can pass
//! `global_search: true` to fall back to translated names (the name of the
//! original `$G_GLOBAL_SEARCH` global).
//!
//! # Deliberate deviations / fixed defects
//!
//! 1. **Zero-match results clear the fields.** In the original the
//!    `If $ODICTRESULT.Count = 0` branch (71368–71372) was nested inside
//!    `Count > 0`, and `$DUSERINPUTCOUNT`/status/OK were only updated inside
//!    `Count > 0` (71362–71398), so an empty result left the previous object
//!    and an enabled "Load object" button. The port clears
//!    `$DUSERINPUTOVER`/`GUID`/`TEMPLATE`, status labels and disables `$_OK`
//!    when the query yields nothing (and when the query drops to ≤ 2 chars).
//! 2. **Debounce state.** The original left `$G_GLOBAL_FINDER = 7702` when
//!    no match was found and re-ran the search every loop iteration with the
//!    input disabled/enabled. The port runs the search once per debounce
//!    expiry (`FinderDialog::tick_at`).
//! 3. **`StringInStr` case-insensitivity** is preserved with Unicode
//!    lower-casing (GUID/name match); `EDITORFROMTEMPLATE` template names are
//!    compared ASCII case-insensitively like AutoIt `=`.
//! 4. **QuickDict selection updates status/OK.** The original only updated
//!    the fields/count after choosing an entry (71433–71440) and left the
//!    "Multiple entries"/red state; the port also sets the single-result
//!    status/green/OK state and `$OLDTEXT` (so the next debounce tick does not
//!    search for the name text again).
//! 5. **Chooser cancel** re-enables the dialog and keeps the previous fields;
//!    main-window close while the chooser is open cancels both.
//! 6. **`MODGETTEMPLATE` / catalog fallback.** The shipped `_tAll` cache is
//!    absent; `FinderCatalog::from_resources` works with what exists
//!    (`xml.list` GUIDs + game texts + optional `_tAll`). No catalog load is
//!    required, matching the original's lightweight dictionary.
//! 7. **Esc / close** cancel the dialog (the source only handled `$FILTERGUI`
//!    keys for Esc/Enter/Tab and had no `$GUI_EVENT_CLOSE` case; window close
//!    was ignored).
//! 8. **Region column** in the QuickDict chooser is empty because `FINDASSET`
//!    results carry no region lookup (`$SHOWREGIONS = 2` prints templates in
//!    column 2); the 4-column layout is preserved.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, PostQuitMessage, SetForegroundWindow};

use modtool_features::icons::{
    TEMPLATES_FACTORIES, TEMPLATES_FARMS, TEMPLATES_ITEMS, TEMPLATES_PRODUCTS, TEMPLATES_PUBLIC,
    TEMPLATES_VEHICLES, mod_get_template,
};
use modtool_features::translation::GameTextDictionary;

use crate::dialogs::{last_user_input, set_last_user_input};
use crate::form::{Lang, translate};
use crate::form_data_extra;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, pump_messages};
use crate::pickers::{QuickFromDictDialog, QuickFromDictOptions};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// Inventory id of the global finder (`GLOBALFINDER`).
pub const FINDER_FORM_ID: &str = "F55";
/// `$GUIW` (71294).
pub const FINDER_WIDTH: i32 = 608;
/// `$GUIH` (71295).
pub const FINDER_HEIGHT: i32 = 208;
/// Debounce before searching (`DIFFTIMER() > 500`, 71352).
pub const FINDER_DEBOUNCE: Duration = Duration::from_millis(500);
/// Minimum text length for a search (`StringLen($CURTEXT) > 2`, 71354).
pub const FINDER_MIN_QUERY_CHARS: usize = 3;
/// Minimum text length inside `FINDASSET` (`StringLen($CURTEXT) > 1`, 70681).
pub const FINDASSET_MIN_QUERY_CHARS: usize = 2;
/// `$COL_GREEN` (38605).
pub const COL_GREEN: u32 = 10_547_360;
/// `$COL_RED` (38603).
pub const COL_RED: u32 = 15_769_760;
/// `$COL_BACKCOLOR` (38611).
pub const COL_BACKCOLOR: u32 = 14_340_007;
/// Centring offset relative to the 1600×692 editor.
pub const FINDER_OWNER_OFFSET: (i32, i32) = ((1600 - FINDER_WIDTH) / 2, (692 - FINDER_HEIGHT) / 2);

/// Editor category returned by `EDITORFROMTEMPLATE` (47306–47330).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinderEditorMode {
    Product,
    Farm,
    Factory,
    Item,
    Vehicle,
    Public,
}

/// `EDITORFROMTEMPLATE($TMPL)` (47306–47330): maps a template name to one of
/// the six editor modes using the `icons` template tables (38229–38234).
/// AutoIt `=` comparisons are case-insensitive, mirrored here.
pub fn editor_from_template(template: &str) -> Option<FinderEditorMode> {
    let template = template.trim();
    if template.is_empty() {
        return None;
    }
    let contains = |table: &[&str], expected: FinderEditorMode| {
        table
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(template))
            .then_some(expected)
    };
    contains(TEMPLATES_PRODUCTS, FinderEditorMode::Product)
        .or_else(|| contains(TEMPLATES_FARMS, FinderEditorMode::Farm))
        .or_else(|| contains(TEMPLATES_FACTORIES, FinderEditorMode::Factory))
        .or_else(|| contains(TEMPLATES_ITEMS, FinderEditorMode::Item))
        .or_else(|| contains(TEMPLATES_VEHICLES, FinderEditorMode::Vehicle))
        .or_else(|| contains(TEMPLATES_PUBLIC, FinderEditorMode::Public))
}

/// One entry of `$ODICTVALIDASSETS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinderEntry {
    /// Numeric GUID as canonical decimal text (`String(Int(line))`).
    pub guid: String,
    /// `TEXTFORID(guid)` (equals `guid` when untranslated).
    pub text: String,
    /// `MODGETTEMPLATE(guid)`; `None` when no `_tAll` wrapper exists.
    pub template: Option<String>,
}

impl FinderEntry {
    /// Template text or `""` (`MODGETTEMPLATE` fallback).
    pub fn template_text(&self) -> &str {
        self.template.as_deref().unwrap_or("")
    }
}

/// Searchable asset catalog used by [`FinderDialog`].
#[derive(Debug, Clone, Default)]
pub struct FinderCatalog {
    entries: Vec<FinderEntry>,
    by_guid: HashMap<String, usize>,
    dictionary: GameTextDictionary,
    global_search: bool,
    any_templates: bool,
}

impl FinderCatalog {
    /// Build from explicit entries (tests / embedding). Later duplicates of a
    /// GUID are ignored (`DICTADD` does not overwrite). `text_for` resolves
    /// through the entry texts and falls back to the GUID.
    pub fn from_entries(entries: Vec<FinderEntry>, global_search: bool) -> Self {
        let mut catalog = Self {
            global_search,
            ..Self::default()
        };
        for entry in entries {
            let guid = entry.guid.trim().to_owned();
            if guid.is_empty() || catalog.by_guid.contains_key(&guid) {
                continue;
            }
            let text = if entry.text.trim().is_empty() {
                guid.clone()
            } else {
                entry.text.clone()
            };
            let template = entry
                .template
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            if template.is_some() {
                catalog.any_templates = true;
            }
            catalog.dictionary.add_text(&guid, &text);
            catalog.by_guid.insert(guid.clone(), catalog.entries.len());
            catalog.entries.push(FinderEntry {
                guid,
                text,
                template,
            });
        }
        catalog
    }

    /// Build `$ODICTVALIDASSETS` from the ModTool tree (see module docs):
    /// every recursive `xml.list` (line `GUID ...`), every
    /// `_tAll\*_MOD].xml` filename GUID, `TEXTFORID` from
    /// `texts_<lang>.xml` and templates through `icons::mod_get_template`.
    pub fn from_resources(resources: &Resources, lang: Lang, global_search: bool) -> Self {
        let mut dictionary = GameTextDictionary::new();
        if let Some(path) = resources.texts_path(lang)
            && let Ok(loaded) = GameTextDictionary::from_game_texts_xml(&path)
        {
            dictionary = loaded;
        }
        let editor_files = resources.editor_files.clone().or_else(|| {
            resources
                .modtool_dir
                .as_ref()
                .map(|dir| dir.join("EditorFiles"))
        });
        let Some(editor_files) = editor_files else {
            return Self {
                dictionary,
                global_search,
                ..Self::default()
            };
        };
        Self::from_editor_files(&editor_files, dictionary, global_search)
    }

    /// [`Self::from_resources`] with an explicit `EditorFiles` root and text
    /// dictionary (tests / embedding).
    pub fn from_editor_files(
        editor_files: &Path,
        dictionary: GameTextDictionary,
        global_search: bool,
    ) -> Self {
        let mut guids: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut xml_lists = Vec::new();
        collect_xml_lists(editor_files, &mut xml_lists);
        xml_lists.sort();
        for list in xml_lists {
            let Ok(bytes) = fs::read(&list) else {
                continue;
            };
            let content = decode_xml_list(&bytes);
            for line in content.lines() {
                if let Some(guid) = parse_leading_guid(line)
                    && seen.insert(guid.clone())
                {
                    guids.push(guid);
                }
            }
        }
        let t_all = editor_files.join("_tAll");
        if let Ok(read_dir) = fs::read_dir(&t_all) {
            let mut mod_files: Vec<String> = read_dir
                .flatten()
                .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
                .filter(|name| name.to_ascii_lowercase().ends_with("_mod].xml"))
                .collect();
            mod_files.sort();
            for name in mod_files {
                if let Some(guid) = parse_leading_guid(&name)
                    && seen.insert(guid.clone())
                {
                    guids.push(guid);
                }
            }
        }
        let mut entries = Vec::with_capacity(guids.len());
        let mut any_templates = false;
        for guid in guids {
            let text = dictionary.text_for_id(&guid);
            let template = if t_all.is_dir() {
                mod_get_template(&t_all, &guid).filter(|value| !value.trim().is_empty())
            } else {
                None
            };
            if template.is_some() {
                any_templates = true;
            }
            entries.push(FinderEntry {
                guid,
                text,
                template,
            });
        }
        let mut catalog = Self::from_entries(entries, global_search);
        catalog.dictionary = dictionary;
        catalog.any_templates = any_templates;
        catalog
    }

    /// `$G_GLOBAL_SEARCH` flag used by the filter.
    pub fn global_search(&self) -> bool {
        self.global_search
    }

    /// Set `$G_GLOBAL_SEARCH` (takes effect for the next search).
    pub fn set_global_search(&mut self, global_search: bool) {
        self.global_search = global_search;
    }

    /// Whether any entry carries a template (false on the shipped tree, which
    /// has no `_tAll` folder).
    pub fn has_templates(&self) -> bool {
        self.any_templates
    }

    /// Number of catalog entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when the catalog is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// All entries in dictionary order.
    pub fn entries(&self) -> &[FinderEntry] {
        &self.entries
    }

    /// `TEXTFORID(guid)` through the catalog's dictionary.
    pub fn text_for(&self, guid: &str) -> String {
        self.dictionary.text_for_id(guid.trim())
    }

    /// `MODGETTEMPLATE(guid)` or `""`.
    pub fn template_of(&self, guid: &str) -> String {
        self.by_guid
            .get(guid.trim())
            .and_then(|index| self.entries[*index].template.clone())
            .unwrap_or_default()
    }

    /// `true` when `guid` is in the catalog.
    pub fn contains(&self, guid: &str) -> bool {
        self.by_guid.contains_key(guid.trim())
    }

    /// `FINDASSET($CURTEXT, $DICT)` (70669–70702) followed by GLOBALFINDER's
    /// filter (71357–71360):
    /// * query shorter than 2 characters → no matches;
    /// * GUID or translated name contains the query (case-insensitive);
    /// * keep when `EDITORFROMTEMPLATE(MODGETTEMPLATE(guid))` or
    ///   (`global_search` and `TEXTFORID(guid) != guid`).
    pub fn search(&self, query: &str) -> Vec<FinderEntry> {
        if query.chars().count() < FINDASSET_MIN_QUERY_CHARS {
            return Vec::new();
        }
        let needle = query.to_lowercase();
        let mut matches = Vec::new();
        for entry in &self.entries {
            let hit = entry.guid.to_lowercase().contains(&needle)
                || entry.text.to_lowercase().contains(&needle);
            if !hit {
                continue;
            }
            let editor_supported = editor_from_template(entry.template_text()).is_some();
            let translated = !entry.text.is_empty() && entry.text != entry.guid;
            if editor_supported || (self.global_search && translated) {
                matches.push(entry.clone());
            }
        }
        matches
    }
}

/// Decode one `EditorFiles/**/xml.list` file: UTF-16LE/BE with BOM, otherwise
/// UTF-8 lossy. The shipped caches are legacy CP1252 text and may contain
/// non-UTF-8 bytes (for example `_lPopulation/xml.list` has `Älteste`), which
/// `fs::read_to_string` would reject, dropping the whole folder's GUIDs.
fn decode_xml_list(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn collect_xml_lists(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    children.sort();
    for path in children {
        if path.is_dir() {
            collect_xml_lists(&path, out);
        } else if path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("xml.list"))
        {
            out.push(path);
        }
    }
}

/// `String(Int($LINE))`: leading decimal digits of a line/filename, canonical
/// without leading zeros (`1010017 [Name].xml` → `"1010017"`).
fn parse_leading_guid(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    let digits: String = trimmed.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u64>().ok().map(|value| value.to_string())
}

/// Test/embedding hook run once by the blocking helper after opening.
pub type OpenedHook = Box<dyn FnMut(&mut FinderDialog)>;

/// Inputs of [`FinderDialog::open`] / [`global_finder`].
pub struct FinderOptions<'a> {
    /// `$TEXT`: heading label text and tooltip (71300–71303).
    pub text: &'a str,
    /// `$DEF`: initial input text; when empty `$LASTUSERINPUT` is used
    /// (71330–71332).
    pub default: &'a str,
    /// Debounce before a search runs (default [`FINDER_DEBOUNCE`]; tests may
    /// pass `Duration::ZERO`).
    pub debounce: Duration,
    /// Disable `parent` while the blocking helper runs (source disables the
    /// parent at 71296).
    pub modal: bool,
    /// Test/embedding hook run once by the blocking helper after opening.
    pub on_opened: Option<OpenedHook>,
}

impl Default for FinderOptions<'_> {
    fn default() -> Self {
        Self {
            text: "",
            default: "",
            debounce: FINDER_DEBOUNCE,
            modal: true,
            on_opened: None,
        }
    }
}

impl<'a> FinderOptions<'a> {
    /// Options with prompt and default text.
    pub fn new(text: &'a str, default: &'a str) -> Self {
        Self {
            text,
            default,
            ..Self::default()
        }
    }
}

/// Native F55 `GLOBALFINDER` dialog.
pub struct FinderDialog {
    /// Native F55 form (19 controls).
    pub form: NativeForm,
    lang: Lang,
    resources: Resources,
    texts: GameTexts,
    catalog: FinderCatalog,
    prompt_text: String,
    debounce: Duration,
    /// `$OLDTEXT`: text of the last processed search.
    old_text: String,
    /// Current matches (`$ODICTRESULT` keys in dictionary order).
    matches: Vec<FinderEntry>,
    /// `$G_GLOBAL_FINDER`-style pending debounce deadline.
    deadline: Option<Instant>,
    /// Last selected / returned GUID (`$DUSERINPUTGUID` mirrored).
    result: Option<String>,
    done: bool,
    accepted: bool,
    /// Open `QUICKDICT` chooser for multiple entries.
    quick: Option<QuickFromDictDialog>,
    /// Last error opening the chooser (for tests/embedding).
    last_error: Option<String>,
    /// Test/embedding hook consumed by the blocking helper.
    on_opened: Option<OpenedHook>,
}

impl FinderDialog {
    /// Create, initialise and show the dialog (`GLOBALFINDER` 71287–71347).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        catalog: FinderCatalog,
        options: &mut FinderOptions<'_>,
    ) -> Result<Self, String> {
        let spec = form_data_extra::form(FINDER_FORM_ID)
            .ok_or_else(|| "form spec F55 (GLOBALFINDER) is missing".to_owned())?;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let form = create_finder_form(resources, lang, parent, spec)?;
        let mut dialog = Self {
            form,
            lang,
            resources: resources.clone(),
            texts,
            catalog,
            prompt_text: options.text.to_owned(),
            debounce: options.debounce,
            old_text: String::new(),
            matches: Vec::new(),
            deadline: None,
            result: None,
            done: false,
            accepted: false,
            quick: None,
            last_error: None,
            on_opened: options.on_opened.take(),
        };
        dialog.initialise(options.default);
        dialog.form.show();
        Ok(dialog)
    }

    fn take_opened_hook(&mut self) -> Option<OpenedHook> {
        self.on_opened.take()
    }

    /// `GLOBALFINDER` setup 71299–71347: prompt text + tooltip, input default
    /// (`$DEF` or `$LASTUSERINPUT`), focus, `$_OK` disabled, initial label
    /// colours.
    fn initialise(&mut self, default: &str) {
        self.form.set_text("$DTEXT", &self.prompt_text);
        self.form.update_tip("$DTEXT", &self.prompt_text);
        let initial = if default.is_empty() {
            last_user_input()
        } else {
            default.to_owned()
        };
        self.form.set_text("$DUSERINPUT", &initial);
        self.form.set_enabled_var("$_OK", false);
        self.form.set_text("$DUSERINPUTCOUNT", "0");
        self.form
            .set_bk_color_var("$DUSERINPUTCOUNT", Some(COL_BACKCOLOR));
        // `Local $OLDTEXT = ""` (71337): the initial/default text is not
        // searched until an EN_CHANGE arms the timer.
        self.old_text = String::new();
        self.form.set_focus_var("$DUSERINPUT");
    }

    /// Current UI language.
    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// `$OLDTEXT` (last searched text).
    pub fn old_text(&self) -> &str {
        &self.old_text
    }

    /// Current matches in dictionary order.
    pub fn matches(&self) -> &[FinderEntry] {
        &self.matches
    }

    /// Selected/returned GUID (text of `$DUSERINPUTGUID` after a search or
    /// chooser pick).
    pub fn result_guid(&self) -> Option<&str> {
        self.result.as_deref()
    }

    /// `true` after Enter/`$_OK`/Esc/`$_NO`/close.
    pub fn is_finished(&self) -> bool {
        self.done
    }

    /// `true` when finished through Enter/`$_OK` with a non-empty GUID
    /// (source returns the GUID text; `None`/`""` for cancel).
    pub fn is_accepted(&self) -> bool {
        self.accepted
    }

    /// `Some(guid)` on accept, `None` on cancel.
    pub fn take_result(&mut self) -> Option<String> {
        if self.accepted {
            self.result.clone()
        } else {
            None
        }
    }

    /// Whether the `QUICKDICT` chooser is open.
    pub fn quick_active(&self) -> bool {
        self.quick.is_some()
    }

    /// The open `QUICKDICT` chooser form (tests / embedding).
    pub fn quick_form(&self) -> Option<&NativeForm> {
        self.quick.as_ref().map(|quick| &quick.form)
    }

    /// Mutable access to the open `QUICKDICT` chooser form (tests).
    #[doc(hidden)]
    pub fn quick_form_mut(&mut self) -> Option<&mut NativeForm> {
        self.quick.as_mut().map(|quick| &mut quick.form)
    }

    /// The catalog used for searches.
    pub fn catalog(&self) -> &FinderCatalog {
        &self.catalog
    }

    /// Last chooser creation error, if any.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Current debounce deadline (tests).
    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// Arm the 500 ms debounce (EN_CHANGE → `$G_GLOBAL_FINDER = 7701`,
    /// 45309–45311). With a zero debounce the search runs immediately.
    pub fn arm_search(&mut self) {
        if self.debounce.is_zero() {
            self.deadline = None;
            self.perform_search();
        } else {
            self.deadline = Some(Instant::now() + self.debounce);
        }
    }

    /// Advance the debounce timer. Returns `true` when a search ran.
    pub fn tick_at(&mut self, now: Instant) -> bool {
        let Some(deadline) = self.deadline else {
            return false;
        };
        if now >= deadline {
            self.deadline = None;
            self.perform_search();
            return true;
        }
        false
    }

    /// Test helper: run the debounced search immediately, ignoring the timer
    /// (equivalent to `DIFFTIMER() > 500`).
    pub fn search_now(&mut self) -> bool {
        self.deadline = None;
        self.perform_search()
    }

    /// Query currently in `$DUSERINPUT`.
    pub fn query(&self) -> String {
        self.form.text("$DUSERINPUT")
    }

    /// Set `$DUSERINPUT` text (no EN_CHANGE event is generated, like
    /// `GUICtrlSetData`).
    pub fn set_query(&self, text: &str) {
        self.form.set_text("$DUSERINPUT", text);
    }

    fn clear_result_fields(&self) {
        self.form.set_text("$DUSERINPUTTEMPLATE", "");
        self.form.set_text("$DUSERINPUTOVER", "");
        self.form.update_tip("$DUSERINPUTOVER", "");
        self.form.set_text("$DUSERINPUTGUID", "");
        self.form.set_text("$DSTATUS1", "");
        self.form.set_text("$DSTATUS2", "");
        self.form
            .set_bk_color_var("$DUSERINPUTCOUNT", Some(COL_BACKCOLOR));
        self.form.set_text("$DUSERINPUTCOUNT", "0");
        self.form.set_enabled_var("$_OK", false);
    }

    fn apply_matches(&mut self, matches: Vec<FinderEntry>) {
        self.matches = matches;
        let count = self.matches.len();
        if count == 0 {
            self.result = None;
            self.clear_result_fields();
            return;
        }
        let first = self.matches[0].clone();
        let template = first.template_text().to_owned();
        self.form.set_text("$DUSERINPUTTEMPLATE", &template);
        self.form.set_text("$DUSERINPUTOVER", &first.text);
        self.form.update_tip("$DUSERINPUTOVER", &first.text);
        self.form.set_text("$DUSERINPUTGUID", &first.guid);
        self.result = Some(first.guid.clone());
        if count == 1 {
            self.form.set_text("$DSTATUS1", "");
            self.form
                .set_text("$DSTATUS2", &translate(self.lang, "Press ENTER to load!"));
            self.form
                .set_bk_color_var("$DUSERINPUTCOUNT", Some(COL_GREEN));
        } else {
            self.form
                .set_text("$DSTATUS1", &translate(self.lang, "Multiple entries"));
            self.form.set_text(
                "$DSTATUS2",
                &translate(self.lang, "Press TAB to select, ENTER to load!"),
            );
            self.form
                .set_bk_color_var("$DUSERINPUTCOUNT", Some(COL_RED));
        }
        self.form.set_text("$DUSERINPUTCOUNT", &count.to_string());
        self.form.set_enabled_var("$_OK", true);
    }

    /// Debounced search body (71352–71402).
    fn perform_search(&mut self) -> bool {
        let current = self.form.text("$DUSERINPUT");
        let length = current.chars().count();
        if length < FINDER_MIN_QUERY_CHARS {
            if self.old_text != current {
                self.old_text = current;
                self.apply_matches(Vec::new());
            }
            return false;
        }
        if self.old_text == current {
            return false;
        }
        self.old_text = current.clone();
        let matches = self.catalog.search(&current);
        self.apply_matches(matches);
        true
    }

    fn open_multi_choice(&mut self) {
        let count = self
            .form
            .text("$DUSERINPUTCOUNT")
            .trim()
            .parse::<usize>()
            .unwrap_or(0);
        if count <= 1 || self.quick.is_some() {
            return;
        }
        let keys: Vec<String> = self
            .matches
            .iter()
            .map(|entry| entry.guid.clone())
            .collect();
        if keys.is_empty() {
            return;
        }
        let title0 = translate(self.lang, "Multiple entries");
        let title1 = translate(self.lang, "Choose an object");
        let catalog = &self.catalog;
        let template_of = |guid: &str| catalog.template_of(guid);
        let options = QuickFromDictOptions {
            title0: &title0,
            title1: &title1,
            choices: &keys,
            numsel: -1,
            checkboxes: 0,
            width: 540,
            height: 420,
            sort: true,
            show_regions: 2,
            single: 0,
            texts: &self.texts,
            region_of: None,
            template_of: Some(&template_of),
            is_mod_file: None,
        };
        match QuickFromDictDialog::open(&self.resources, self.lang, self.form.hwnd, &options) {
            Ok(dialog) => {
                self.form.enable(false);
                self.quick = Some(dialog);
            }
            Err(error) => {
                self.last_error = Some(error);
            }
        }
    }

    fn apply_chosen(&mut self, guid: &str) {
        let guid = guid.trim();
        let Some(entry) = self
            .catalog
            .entries()
            .iter()
            .find(|entry| entry.guid == guid)
            .cloned()
        else {
            return;
        };
        let template = entry.template_text().to_owned();
        self.old_text = entry.text.clone();
        self.matches = vec![entry.clone()];
        self.result = Some(entry.guid.clone());
        self.form.set_text("$DUSERINPUT", &entry.text);
        self.form.set_text("$DUSERINPUTOVER", &entry.text);
        self.form.update_tip("$DUSERINPUTOVER", &entry.text);
        self.form.set_text("$DUSERINPUTGUID", &entry.guid);
        self.form.set_text("$DUSERINPUTTEMPLATE", &template);
        self.form.set_text("$DUSERINPUTCOUNT", "1");
        self.form
            .set_bk_color_var("$DUSERINPUTCOUNT", Some(COL_GREEN));
        self.form.set_text("$DSTATUS1", "");
        self.form
            .set_text("$DSTATUS2", &translate(self.lang, "Press ENTER to load!"));
        self.form.set_enabled_var("$_OK", true);
    }

    fn handle_quick_event(&mut self, event: UiEvent) {
        let main_hwnd = self.form.hwnd as isize;
        let main_close = matches!(
            event,
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == main_hwnd
        );
        let Some(quick) = self.quick.as_mut() else {
            return;
        };
        let finished = quick.handle_event(event);
        if !finished && !main_close {
            return;
        }
        let quick = self.quick.take().expect("quick");
        let accepted = quick.accepted;
        let result = quick.result.clone();
        drop(quick);
        self.form.enable(true);
        self.form.foreground();
        if main_close {
            self.done = true;
            self.accepted = false;
            return;
        }
        if accepted {
            if let Some(joined) = result {
                let chosen = if let Some(index) = joined.rfind("->") {
                    &joined[index + 2..]
                } else {
                    joined.as_str()
                };
                // QUICKDICT returns the GUID column (the dictionary keys).
                let chosen = chosen
                    .split('|')
                    .find(|part| self.catalog.contains(part.trim()))
                    .unwrap_or(chosen)
                    .trim();
                self.apply_chosen(chosen);
            }
        }
    }

    fn accept(&mut self) {
        let guid = self.form.text("$DUSERINPUTGUID").trim().to_owned();
        set_last_user_input(&self.form.text("$DUSERINPUT"));
        if guid.is_empty() {
            self.result = None;
            self.accepted = false;
            self.done = true;
            return;
        }
        self.result = Some(guid);
        self.accepted = true;
        self.done = true;
    }

    fn cancel(&mut self) {
        if let Some(quick) = self.quick.take() {
            drop(quick);
            self.form.enable(true);
        }
        self.accepted = false;
        self.done = true;
    }

    /// Re-create the form in another language preserving the current state
    /// (not an AutoIt event; convenience for the port's F7 convention).
    pub fn set_language(&mut self, parent: HWND, lang: Lang) -> Result<(), String> {
        if lang == self.lang {
            return Ok(());
        }
        let spec = form_data_extra::form(FINDER_FORM_ID)
            .ok_or_else(|| "form spec F55 (GLOBALFINDER) is missing".to_owned())?;
        let texts = self.resources.load_texts(lang).unwrap_or_default();
        let form = create_finder_form(&self.resources, lang, parent, spec)?;
        let old = std::mem::replace(&mut self.form, form);
        drop(old);
        self.lang = lang;
        self.texts = texts;
        self.form.set_text("$DTEXT", &self.prompt_text);
        self.form.update_tip("$DTEXT", &self.prompt_text);
        self.form.set_enabled_var("$_OK", false);
        self.form.set_text("$DUSERINPUT", &self.old_text);
        self.form.set_text("$DUSERINPUTTEMPLATE", "");
        self.form.set_text("$DUSERINPUTOVER", "");
        self.form.update_tip("$DUSERINPUTOVER", "");
        self.form.set_text("$DUSERINPUTGUID", "");
        self.form.set_text("$DSTATUS1", "");
        self.form.set_text("$DSTATUS2", "");
        self.form.set_text("$DUSERINPUTCOUNT", "0");
        self.form
            .set_bk_color_var("$DUSERINPUTCOUNT", Some(COL_BACKCOLOR));
        let matches = std::mem::take(&mut self.matches);
        self.apply_matches(matches);
        self.form.show();
        Ok(())
    }

    /// Feed one event. Returns `true` when the dialog finished.
    ///
    /// * `$DUSERINPUT` `EN_CHANGE` (0x0300) → arm the debounce timer
    ///   (45309–45311).
    /// * `$_OK` / Enter → accept GUID + `$LASTUSERINPUT` (71443–71446).
    /// * `$_NO` / Esc / close → cancel (71447–71448).
    /// * `$DUSERINPUTCOUNT` / `$DUSERINPUTTEMPLATE` / `$DUSERINPUTOVER` /
    ///   `$DUSERINPUTGUID` click or Tab → `QUICKDICT` when count > 1
    ///   (71429–71442, 71409–71411).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        if self.quick.is_some() {
            self.handle_quick_event(event);
            return self.done;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == hwnd => {
                self.cancel();
            }
            UiEvent::Key { vk, .. } => match vk {
                0x1B => self.cancel(),
                0x0D => self.accept(),
                0x09 => self.open_multi_choice(),
                _ => {}
            },
            UiEvent::Command { window, id, code } if window == hwnd => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                if var == "$DUSERINPUT" && code == 0x0300 {
                    self.arm_search();
                    return false;
                }
                if code != 0 {
                    return false;
                }
                match var {
                    "$DUSERINPUTCOUNT"
                    | "$DUSERINPUTTEMPLATE"
                    | "$DUSERINPUTOVER"
                    | "$DUSERINPUTGUID" => self.open_multi_choice(),
                    "$_OK" => self.accept(),
                    "$_NO" => self.cancel(),
                    _ => {}
                }
            }
            _ => {}
        }
        self.done
    }
}

fn create_finder_form(
    resources: &Resources,
    lang: Lang,
    parent: HWND,
    spec: &form_data_extra::ExtraFormSpec,
) -> Result<NativeForm, String> {
    let owner = if parent.is_null() { None } else { Some(parent) };
    NativeForm::create(
        &spec.window,
        spec.controls,
        spec.menus,
        resources,
        lang,
        CreateOptions {
            position: None,
            owner,
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: Some(FINDER_OWNER_OFFSET),
        },
    )
}

/// Blocking `GLOBALFINDER($TEXT, $PARENT, $DEF)` helper (71287–71504).
///
/// Creates the dialog centred on the editor, disables `parent` when
/// `options.modal`, pumps messages, advances the 500 ms debounce on every
/// iteration, drops the form, re-enables/focuses `parent` and returns the
/// selected GUID text (`None` on cancel/empty result).
pub fn global_finder(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    catalog: FinderCatalog,
    options: &mut FinderOptions<'_>,
) -> Option<String> {
    let modal = options.modal;
    let mut dialog = match FinderDialog::open(parent, lang, resources, catalog, options) {
        Ok(dialog) => dialog,
        Err(_) => return None,
    };
    let has_parent = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
    let disable_parent = modal && has_parent;
    if disable_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    if let Some(mut hook) = dialog.take_opened_hook() {
        hook(&mut dialog);
    }
    while !dialog.is_finished() {
        dialog.tick_at(Instant::now());
        if dialog.is_finished() {
            break;
        }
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
    let result = dialog.take_result();
    drop(dialog);
    if disable_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
        }
    }
    result
}
