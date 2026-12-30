//! Native port of the "Fertility Editor" dialog (`CREATEFERTILITYGUI`, form
//! **F29**).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! SHA-256 `0D2723C6…EF22F716`). Every line reference below is to that file.
//!
//! | AutoIt function | Lines | Rust entry point |
//! |---|---|---|
//! | `CREATEFERTILITYGUI` | 58707–58795 | [`FertilityDialog`], [`create_fertility_gui`] |
//! | `FERTUPDATE` | 58149–58197 | [`FertilityDialog::reload_checks_from_work_dir`] + `modtool_features::editors::fert_update` |
//! | `FERTGETCHECKPOS` | 58140–58148 | `modtool_features::editors::fert_get_check_pos` |
//! | `FERTRESTORE` | 58198–58201 | [`FertilityDialog::restore_all`] + `modtool_features::editors::fert_restore` |
//! | `FERTSAVE` | 58035–58139 | [`FertilityDialog::save_mod`] / [`FertilityDialog::save_mod_internal`] |
//! | `FERTCREATEFARMFIXMOD` / `FERTCLOSEFARMFIXMOD` | 58023–58034 | `modtool_features::editors::fert_save` + `fert_close_farm_fix_mod` |
//! | `SEPMODLOAD` / `UNPACKMOD` | 58796–58841 / 69493–69527 | [`unpack_fertility_mod`] |
//! | `PACKMOD` | 69462–69492 | [`pack_mod_file`] |
//! | `CREATEMODTAG` | 69447–69461 | [`FertilityDialog::save_mod_internal`] (`modtool.tag`) |
//! | `ASKAUTOINSTALL` / `AUTOINSTALL` | 58842–58849 / 54390–54407 | [`FertilityDialog::install_saved`] |
//! | `INFOBOX("#fertilities")` | 58776–58777 | native F49 `HtmlPanel` (`html_ui::show_info_box`) |
//!
//! # Behaviour
//!
//! * Native 720×320 layered popup owned by the parent at the source offset
//!   `((1600-720)/2, (692-320)/2) = (440, 186)`: `CREATEWINDOW(720, 320, 1)`
//!   border pictures (67713–67720), yellow "Fertility Editor" title (20 pt
//!   bold Bookman), `$BTHELPFERT` bitmap help button `(670, 0, 50, 40)`,
//!   `$BTSAVEFRT` "Create mod" `(40, 272, 120, 25)`, `$BTRESTOREFRT` "Import"
//!   `(213, 272, 120, 25)`, `$BTRESTOREALLFRT` "Restore all"
//!   `(387, 272, 120, 25)`, `$BTCANCELFRT` "Close" `(560, 272, 120, 25)`
//!   (bold), the `_GUICtrlTab_SetBkColor` background label and `$TABFRT`
//!   `(16, 52, 689, 209)`.
//! * Four tabs (`TEXTFORID($RID[$TAB])` for `5000000`, `5000001`, `160001`,
//!   `114327`) with 28 checkboxes each (`TEXTFORID($FERTGUIDS[$T])`,
//!   160×20, placed in 4 columns of 160 px, 7 rows of 24 px from `(24, 88)`,
//!   tooltip = fertility GUID string); the fourth tab (Africa) uses
//!   `$BS_AUTO3STATE` (`BS_AUTO3STATE` 0x6) for the unchecked → checked →
//!   indeterminate irrigation cycle.
//! * Opening restores the working `Temp\Fertility` folder from the pristine
//!   `EditorFiles\Fertility` template when missing (`FERTRESTORE`, 58742–58744)
//!   and applies `FERTUPDATE` (58149–58197) through the backend
//!   (`editors::fert_update`) over the four `<RID> *.xml` region documents and
//!   `000000 [FarmFix].xml`.
//! * `$BTRESTOREALLFRT` calls `FERTRESTORE` then `FERTUPDATE` (58784–58786);
//!   `$BTRESTOREFRT` lists `<new_mods>\<sorter>0fert_*` folders, asks with the
//!   ported `QUICKCHOICE` dialog (`Import` / `Fertility`, `$NUMSEL = 1`,
//!   `$CHECKBOXES = 0`, 400×300) and unpacks the chosen package (`UNPACKMOD`:
//!   copy `data`, split the `<!-- START … -->` / `<!-- END … -->` blocks of
//!   `assets.xml` into region/farm-fix XML files, delete the copied
//!   `assets.xml` and `data`), then `FERTUPDATE`.
//! * `$BTSAVEFRT` (`FERTSAVE`): asks `GETUSERVALUE("New MOD Name", …,
//!   GUI_TRANSLATE("Fertility"))` via the ported prompt, prefixes `0fert_`
//!   when missing, asks `YESNO("Mod exists. Overwrite?")` when the target
//!   exists, diffs the four region documents and builds the farm-fix ModOps
//!   with the backend (`editors::fert_save`), writes the patched documents in
//!   the working folder, validates the assembled `assets.xml` with
//!   [`crate::packaging::validate_export_modops`], writes
//!   `<new_mods>\<sorter><name>\data\config\export\main\asset\assets.xml`
//!   (`PACKMOD`) and `modtool.tag` (`CREATEMODTAG`: `[ModTool]`,
//!   `Fertility settings`, `GUIDs used:`), shows `Success.` and asks
//!   `Install MOD?` (`ASKAUTOINSTALL`) before copying the package to
//!   `<game>\mods`.
//! * `$BTCANCELFRT` closes the dialog (no return value, 58778–58781).
//! * `$BTHELPFERT` opens `INFOBOX("#fertilities")` (58776–58777) in the
//!   in-process native F49 `HtmlPanel` (`html_ui::show_info_box`); missing
//!   help HTML produces an honest notice (no browser fallback).
//!
//! # Fixed legacy defects / deviations
//!
//! 1. **Region XML validation** — the original pasted the four region files
//!    and the farm-fix file into `assets.xml` line by line without any XML
//!    check. The port validates the assembled ModOps document with
//!    [`validate_export_modops`] before writing anything; parse/ModOps errors
//!    abort the save instead of producing a broken package.
//! 2. **Atomic writes** — modified region documents, the farm-fix file, the
//!    packaged `assets.xml` and `modtool.tag` are written via sibling temp
//!    files/`fs::write` after validation instead of truncating in place.
//! 3. **`FERTRESTORE` validation** — `editors::fert_restore` validates the
//!    template directory before removing the working copy (the original
//!    deleted the working folder first).
//! 4. **Unchanged selections stay byte-identical** — `editors::fert_save`
//!    patches `AllowedFertilities` surgically while preserving order, comments
//!    and unknown fertility GUIDs (6250/6251); the original delete/re-append
//!    loop reordered items and dropped comments.
//! 5. **Missing/corrupt region files** — missing region files skip that tab's
//!    contribution (like `ContinueLoop`, 58060) without shifting the other
//!    regions; corrupt XML aborts the save with an honest error instead of
//!    writing a truncated document.
//! 6. **`MODDELETE` on overwrite / `MODBACKUP` on install** — `ASKOVERWRITE`
//!    removed the old mod's `EditorFiles\_tAll\*_MOD].xml` cache files and
//!    `AUTOINSTALL` backed up an existing installed mod. The Rust port only
//!    replaces the writable target folder (`new_mods\<package>` /
//!    `<game>\mods\<package>`); the shipped `EditorFiles` tree stays
//!    read-only and no backup is created.
//! 7. **Folder-name sanitising** — the prompt's `$CLEAN = 0` allowed path
//!    characters in the folder name. The port validates the final
//!    `<sorter>0fert_<name>` folder with
//!    [`crate::packaging::sanitize_mod_folder_name`] and reports `Illegal name`
//!    instead of writing outside `new_mods`.
//! 8. **`BS_AUTO3STATE` boxes** — all 112 boxes are `Kind::Checkbox`; the 28
//!    Africa boxes pass the explicit `style_value = 6` (`$BS_AUTO3STATE`),
//!    which `form::native_style` now preserves verbatim (the default
//!    `BS_AUTOCHECKBOX` 0x3 is only added when no button-type bits are
//!    given). Check states are applied/read through `NativeForm`'s
//!    `set_check_state`/`check_state` helpers.
//! 9. **Help** (`INFOBOX("#fertilities")`, 58777) — opens the native F49
//!    `HtmlPanel` (`html_ui::show_info_box`) at `#fertilities`, owned by the
//!    dialog and routed through `handle_event` (Close button / `Esc`); a
//!    missing help file records an honest notice naming
//!    `settings::HelpAnchor::Fertilities` (no browser fallback).
//! 10. **Interactive save/import dialogs** use the ported `GETUSERVALUE`
//!     prompt (`app::build_prompt`), `YESNO` (`crate::dialogs::yes_no`) and
//!     `QUICKCHOICE` (`crate::choice::QuickChoiceEvent`); `SHOWINFOMSG`
//!     overlays are replaced by native `message_box` notices / recorded
//!     notices, and `CURSORWAIT` is omitted.
//! 11. **Window close / Esc** — the original loop has no `$GUI_EVENT_CLOSE`
//!     case; the port treats `WM_CLOSE` and Esc as `$BTCANCELFRT`.
//! 12. **Language switch** — F7 recreates the form in the other language while
//!     preserving every checkbox state and the selected tab (the source
//!     rebuilds the main shell on F7).
//! 13. **Sandbox paths** — `FertilityLayout::sandbox` keeps the writable
//!     `Temp\Fertility` and `new_mods` folders under
//!     `<workspace>/target/modtool-work/ModTool` because the shipped
//!     `ModTool_5.5/ModTool` tree is read-only in the Rust workspace.
//! 14. **`DESATURATEGUI_ON/OFF`** (58708 / 58779) — adopted in the blocking
//!     [`FertilityDialog::run`] loop through
//!     `dialogs::ModalDesaturation::on(parent, resources)`:
//!     `DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE)` with the default step
//!     `-20`, gated by the INI `desaturate_value` setting (0 = no-op like
//!     74560). The guard covers the whole modal loop and is released on every
//!     exit (Close, Esc, window close, parent close, `WM_QUIT`, drop) before
//!     the parent is explicitly re-enabled; guard-only fallback when capture
//!     fails/blank (`painted() == false`, parent still disabled/restored).
//!     Non-blocking [`FertilityDialog::open`] does not create a guard.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, IsWindow, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW,
    PostMessageW, QS_ALLINPUT, SetForegroundWindow, TranslateMessage, WM_CLOSE, WM_KEYDOWN,
    WM_QUIT,
};

use modtool_core::asset_xml::Document;
use modtool_features::editors::{
    FERTILITY_FIELDS, FERTILITY_GUIDS, FERTILITY_REGION_RIDS, FERTILITY_ROWS, FertilityCheck,
    FertilityChecks, NameMap, fert_close_farm_fix_mod, fert_restore, fert_save, fert_update,
    name_map_from_texts_doc,
};
use modtool_features::settings::HelpAnchor;

use crate::APP_TITLE;
use crate::app::build_prompt;
use crate::choice::{QuickChoice, QuickChoiceParams};
use crate::dialogs::{ModalDesaturation, YesNoOptions, YesNoResult, yes_no};
use crate::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, translate};
use crate::form_data_extra;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::packaging::{sanitize_mod_folder_name, validate_export_modops};
use crate::resources::Resources;
use crate::texts::GameTexts;

/// Inventory form id of `CREATEFERTILITYGUI`.
pub const FORM_ID: &str = "F29";
/// `$COL_BACKCOLOR` (38611) / `GUISetBkColor(14340007)` (58723).
pub const BACKCOLOR: i32 = 14_340_007;
/// Bookman Old Style (`$G_LVFONT`, 38671).
const BOOKMAN: &str = "Bookman Old Style";
/// Source window geometry (58709–58710).
pub const WINDOW_W: i32 = 720;
pub const WINDOW_H: i32 = 320;
/// Owner offset (`$G_GUI_X + (1600-720)/2`, `$G_GUI_Y + (692-320)/2`).
pub const OWNER_OFFSET: (i32, i32) = ((1600 - WINDOW_W) / 2, (692 - WINDOW_H) / 2);
/// `$FARMMOD` filename created by `FERTCREATEFARMFIXMOD` (58025).
pub const FARM_FIX_FILE: &str = "000000 [FarmFix].xml";
/// `CREATEMODTAG(..., "Fertility settings")` (58135).
pub const MOD_TAG_TYPE: &str = "Fertility settings";
/// `$BS_AUTO3STATE` (Africa tab boxes, 58755).
pub const BS_AUTO3STATE: i32 = 6;

/// `$FERTTABS[$TAB]` variable names (58752).
const TAB_VARS: [&str; 4] = [
    "$FERTTABS[1]",
    "$FERTTABS[2]",
    "$FERTTABS[3]",
    "$FERTTABS[4]",
];

/// Paths used by `CREATEFERTILITYGUI` / `FERTSAVE` / `SEPMODLOAD`.
#[derive(Debug, Clone)]
pub struct FertilityLayout {
    /// `$APPTEMP & "Fertility"` — working copies of the four region documents
    /// and `000000 [FarmFix].xml`.
    pub work_dir: PathBuf,
    /// `$APPSOURCE & "Fertility"` — pristine template
    /// (`EditorFiles/Fertility`, read-only is fine).
    pub template_dir: PathBuf,
    /// `$GGTARGET` — `<ModTool>\new_mods`.
    pub new_mods_dir: PathBuf,
    /// `$GGANNOPATH & "\mods"` — `AUTOINSTALL` destination (optional).
    pub game_mods_dir: Option<PathBuf>,
    /// `SORTER()` — `"_"` when `$G_MODTOOL_FIRST = 1` (default), else `""`.
    pub sorter_prefix: String,
}

impl FertilityLayout {
    /// Explicit layout with the default `SORTER() = "_"`.
    pub fn new(
        work_dir: impl Into<PathBuf>,
        template_dir: impl Into<PathBuf>,
        new_mods_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            work_dir: work_dir.into(),
            template_dir: template_dir.into(),
            new_mods_dir: new_mods_dir.into(),
            game_mods_dir: None,
            sorter_prefix: "_".to_owned(),
        }
    }

    pub fn with_game_mods_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.game_mods_dir = Some(dir.into());
        self
    }

    pub fn with_modtool_first(mut self, modtool_first: bool) -> Self {
        self.sorter_prefix = if modtool_first { "_" } else { "" }.to_owned();
        self
    }

    /// Writable sandbox layout: `<workspace>/target/modtool-work/ModTool`
    /// holds `Temp/Fertility` and `new_mods`; the template is the shipped
    /// read-only `EditorFiles/Fertility` (or `EditorFiles` override).
    pub fn sandbox(resources: &Resources) -> Self {
        let workspace = resources
            .workspace_root
            .clone()
            .unwrap_or_else(|| PathBuf::from("."));
        let app_dir = workspace
            .join("target")
            .join("modtool-work")
            .join("ModTool");
        let editor_files = resources
            .editor_files
            .clone()
            .or_else(|| {
                resources
                    .modtool_dir
                    .as_ref()
                    .map(|dir| dir.join("EditorFiles"))
            })
            .unwrap_or_else(|| app_dir.join("EditorFiles"));
        let game_dir = std::env::var_os("MODTOOL_GAME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| workspace.join("target").join("worldmap-game"));
        Self {
            work_dir: app_dir.join("Temp").join("Fertility"),
            template_dir: editor_files.join("Fertility"),
            new_mods_dir: app_dir.join("new_mods"),
            game_mods_dir: Some(game_dir.join("mods")),
            sorter_prefix: "_".to_owned(),
        }
    }
}

/// Inputs of [`FertilityDialog::open`] / [`create_fertility_gui`].
#[derive(Debug, Clone)]
pub struct FertilityOptions {
    pub parent: HWND,
    pub lang: Lang,
    pub layout: FertilityLayout,
    /// `$G_AUTOINSTALL = 1` (58843).
    pub auto_install: bool,
    /// Test/automation option: suppress blocking prompts/dialogs and use the
    /// `queued_*` hook fields / record notices in `last_notice`.
    pub suppress_dialogs: bool,
}

impl FertilityOptions {
    pub fn sandbox(parent: HWND, lang: Lang, resources: &Resources) -> Self {
        Self {
            parent,
            lang,
            layout: FertilityLayout::sandbox(resources),
            auto_install: false,
            suppress_dialogs: false,
        }
    }
}

/// Result of [`FertilityDialog::save_mod`] / `save_mod_internal` (`FERTSAVE`
/// + `PACKMOD` + `CREATEMODTAG`).
#[derive(Debug, Clone)]
pub struct FertilitySaveReport {
    /// `$NAME` after the `0fert_` prefix (58048).
    pub mod_name: String,
    /// `SORTER() & $NAME` — the folder under `new_mods`.
    pub package_name: String,
    pub package_dir: PathBuf,
    /// Validated ModOps XML written to `data/config/export/main/asset/assets.xml`.
    pub assets_xml: String,
    /// Contents of `modtool.tag` (`CREATEMODTAG`).
    pub tag_text: String,
    /// `$FERTREGIONSTRING[$T]` (index `row`): `;`-joined region list.
    pub region_strings: [String; FERTILITY_ROWS],
    /// `$FERTIRRIGATION[$T] <> ""` (Africa irrigation flag).
    pub irrigation: [bool; FERTILITY_ROWS],
    /// Number of region documents found and patched.
    pub patched_regions: usize,
    /// Anno 1800 ModOps lint notes from `validate_export_modops`.
    pub notes: Vec<String>,
    /// Region files written back into the working folder.
    pub region_files_written: Vec<String>,
    /// Install destination after a successful `AUTOINSTALL`.
    pub installed_dir: Option<PathBuf>,
}

/// Report of [`unpack_fertility_mod`] (`UNPACKMOD`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnpackReport {
    pub package: String,
    /// XML files extracted from the `<!-- START … -->` blocks.
    pub extracted_files: Vec<String>,
    pub warnings: Vec<String>,
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// `$CFERTILITIES[$TAB][$T]` variable for region 0..4, row 0..28.
pub fn checkbox_var(region: usize, row: usize) -> String {
    format!("$CFERTILITIES[{}][{}]", region + 1, row + 1)
}

/// Build the complete F29 control table (`CREATEFERTILITYGUI`, 58716–58768).
///
/// The first 16 controls are copied from the generated `form_data_extra` F29
/// table (8 `CREATEWINDOW` pictures + label + help + 4 buttons + tab + tab
/// background label); the 4 tab items and 4×28 checkboxes are generated from
/// the source loops with `TEXTFORID` texts for `lang`.
pub fn control_specs(_lang: Lang, texts: &GameTexts) -> Vec<ControlSpec> {
    let base = form_data_extra::form(FORM_ID).expect("F29 exists in form_data_extra");
    let mut specs: Vec<ControlSpec> = Vec::with_capacity(16 + 4 + 4 * FERTILITY_ROWS + 1);
    specs.extend_from_slice(&base.controls[..16]);
    // Drop the static placeholder tab item/checkbox entries; they are rebuilt
    // below with all 28 rows per tab.
    let tab_texts: Vec<&'static str> = FERTILITY_REGION_RIDS
        .iter()
        .map(|rid| leak(texts.text_for_id(rid)))
        .collect();
    let fertility_texts: Vec<&'static str> = FERTILITY_GUIDS
        .iter()
        .map(|guid| leak(texts.text_for_id(guid)))
        .collect();
    let font = FontSpec::new(8.0, 400, BOOKMAN);
    for (tab_index, _rid) in FERTILITY_REGION_RIDS.iter().enumerate() {
        let tab = tab_index + 1;
        let label = tab_texts[tab_index];
        specs.push(ControlSpec {
            instance: leak(format!("F29-TAB{tab}")),
            line: 58752,
            function: "CREATEFERTILITYGUI",
            kind: Kind::TabItem,
            var: TAB_VARS[tab_index],
            text_key: "",
            text_en: label,
            text_de: label,
            rect: Rect::new(0, 0, 0, 0),
            style_value: -1,
            style_expr: "",
            exstyle_value: -1,
            exstyle_expr: "",
            parent: "",
            image: "",
            images: &[],
            dynamic_image: false,
            tooltip_key: "",
            tooltip_en: "",
            tooltip_de: "",
            font,
            fg: -1,
            bg: -3,
            visible: true,
            enabled: true,
            checked: false,
            condition: Condition::None,
            init_kinds: &[],
            init_lines: &[],
        });
        let africa = tab == 4;
        let mut cx = 24;
        let mut cy = 88;
        for row in 1..=FERTILITY_ROWS {
            let guid = FERTILITY_GUIDS[row - 1];
            let text = fertility_texts[row - 1];
            specs.push(ControlSpec {
                instance: leak(format!("F29-CHK{tab}-{row:02}")),
                line: if africa { 58755 } else { 58757 },
                function: "CREATEFERTILITYGUI",
                // Africa tri-state boxes keep their explicit BS_AUTO3STATE
                // style (form::native_style preserves explicit button types).
                kind: Kind::Checkbox,
                var: leak(checkbox_var(tab_index, row - 1)),
                text_key: "",
                text_en: text,
                text_de: text,
                rect: Rect::new(cx, cy, 160, 20),
                style_value: if africa { BS_AUTO3STATE } else { -1 },
                style_expr: if africa { "$BS_AUTO3STATE" } else { "" },
                exstyle_value: -1,
                exstyle_expr: "",
                parent: "",
                image: "",
                images: &[],
                dynamic_image: false,
                tooltip_key: guid,
                tooltip_en: guid,
                tooltip_de: guid,
                font,
                fg: -1,
                bg: if africa { BACKCOLOR } else { -3 },
                visible: true,
                enabled: true,
                checked: false,
                condition: Condition::None,
                init_kinds: &[],
                init_lines: &[],
            });
            // 58760–58765: Mod($T, 4) = 0 -> next row, else next column.
            if row % 4 == 0 {
                cy += 24;
                cx = 24;
            } else {
                cx += 160;
            }
        }
    }
    // 58768: GUICtrlCreateTabItem("") closes the tab structure.
    specs.push(ControlSpec {
        instance: "F29-I0025",
        line: 58768,
        function: "CREATEFERTILITYGUI",
        kind: Kind::TabItem,
        var: "",
        text_key: "",
        text_en: "",
        text_de: "",
        rect: Rect::new(0, 0, 0, 0),
        style_value: -1,
        style_expr: "",
        exstyle_value: -1,
        exstyle_expr: "",
        parent: "",
        image: "",
        images: &[],
        dynamic_image: false,
        tooltip_key: "",
        tooltip_en: "",
        tooltip_de: "",
        font,
        fg: -1,
        bg: -3,
        visible: true,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    });
    specs
}

fn read_document(path: &Path) -> Result<Document, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    Document::parse(&text).map_err(|error| format!("cannot parse {}: {error}", path.display()))
}

fn copy_dir_recursive(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|error| format!("cannot create {}: {error}", to.display()))?;
    let entries =
        fs::read_dir(from).map_err(|error| format!("cannot read {}: {error}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", from.display()))?;
        let source = entry.path();
        let target = to.join(entry.file_name());
        if source.is_dir() {
            copy_dir_recursive(&source, &target)?;
        } else {
            fs::copy(&source, &target).map_err(|error| {
                format!(
                    "cannot copy {} to {}: {error}",
                    source.display(),
                    target.display()
                )
            })?;
        }
    }
    Ok(())
}

/// Find `<work>\<RID> *.xml` (`FILEFULLNAME($APPTEMP & "Fertility\" & $RID
/// & " *")`, 58055 / 58156). Returns the first match alphabetically.
pub fn find_region_file(work_dir: &Path, rid: &str) -> Option<PathBuf> {
    let prefix = format!("{rid} ");
    let entries = fs::read_dir(work_dir).ok()?;
    let mut matches: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().starts_with(&prefix))
                .unwrap_or(false)
        })
        .collect();
    matches.sort_by_key(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    matches.into_iter().next()
}

/// `$APPTEMP & "Fertility\000000 [FarmFix].xml"` (58168); case-insensitive
/// fallback like Windows.
pub fn farm_fix_path(work_dir: &Path) -> PathBuf {
    let exact = work_dir.join(FARM_FIX_FILE);
    if exact.exists() {
        return exact;
    }
    if let Ok(entries) = fs::read_dir(work_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.eq_ignore_ascii_case(FARM_FIX_FILE) {
                return entry.path();
            }
        }
    }
    exact
}

/// `PACKMOD($PACKAGE, $FOLDER)` (69462–69492): wrap every `*.xml` file
/// of the working folder into one `<ModOps>` document with
/// `<!-- START <file> -->` / `<!-- END <file> -->` markers, skipping the
/// per-file `<ModOps>`/`<?xml …?>` envelopes.
pub fn pack_mod_file(files: &BTreeMap<String, String>) -> String {
    let mut xml = String::from("<?xml version=\"1.0\"?>\r\n<ModOps>\r\n");
    for (name, content) in files {
        xml.push_str(&format!("<!-- START {name} -->\r\n"));
        for line in content.lines() {
            if line.contains("<ModOps>")
                || line.contains("</ModOps>")
                || line.contains("<?xml version")
            {
                continue;
            }
            xml.push_str(line);
            xml.push_str("\r\n");
        }
        xml.push_str(&format!("<!-- END {name} -->\r\n"));
    }
    xml.push_str("</ModOps>\r\n");
    xml
}

/// `//Standard/GUID` values of a document (`CREATEMODTAG`'s `GUIDs used:`
/// list).
fn standard_guids(xml: &str) -> Vec<String> {
    let Ok(doc) = Document::parse(xml) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for standard in doc.descendants_named(doc.root(), "Standard") {
        if let Some(value) = doc.child_text(standard, "GUID") {
            let value = value.trim();
            if !value.is_empty() {
                out.push(value.to_owned());
            }
        }
    }
    out
}

/// `TEXTFORID` name map for `fert_save`'s farm-field comments.
fn text_name_map(resources: &Resources, lang: Lang) -> NameMap {
    let Some(path) = resources.texts_path(lang) else {
        return NameMap::new();
    };
    let Ok(text) = fs::read_to_string(&path) else {
        return NameMap::new();
    };
    let Ok(doc) = Document::parse(&text) else {
        return NameMap::new();
    };
    name_map_from_texts_doc(&doc)
}

/// `UNPACKMOD($PACKAGE, $APPTEMP & "Fertility")` (58796–58841 caller): copy
/// `<new_mods>\<sorter>0fert_<choice>\data` to `work_dir\data`, split the
/// `<!-- START … -->` blocks of `assets.xml` into standalone `<ModOps>`
/// documents in `work_dir`, delete the copied `assets.xml`, and validate every
/// extracted ModOps file with [`validate_export_modops`].
pub fn unpack_fertility_mod(
    new_mods_dir: &Path,
    sorter_prefix: &str,
    choice: &str,
    work_dir: &Path,
) -> Result<UnpackReport, String> {
    let choice = choice.trim();
    if choice.is_empty()
        || choice.contains(['/', '\\'])
        || choice.contains("..")
        || choice.contains(':')
    {
        return Err(format!("invalid fertility package name {choice:?}"));
    }
    let package = format!("{sorter_prefix}0fert_{choice}");
    let package_dir = new_mods_dir.join(&package);
    if !package_dir.is_dir() {
        return Err(format!("{} does not exist", package_dir.display()));
    }
    let data_dir = package_dir.join("data");
    if !data_dir.is_dir() {
        return Err(format!("{} has no data folder", package_dir.display()));
    }
    if work_dir.exists() {
        fs::remove_dir_all(work_dir).map_err(|error| {
            format!(
                "cannot clear working folder {}: {error}",
                work_dir.display()
            )
        })?;
    }
    copy_dir_recursive(&data_dir, &work_dir.join("data"))?;
    let assets_path = package_dir
        .join("data")
        .join("config")
        .join("export")
        .join("main")
        .join("asset")
        .join("assets.xml");
    let text = fs::read_to_string(&assets_path)
        .map_err(|error| format!("error: unpackmod: {}: {error}", assets_path.display()))?;
    let lines: Vec<&str> = text.lines().collect();
    let mut report = UnpackReport {
        package,
        extracted_files: Vec::new(),
        warnings: Vec::new(),
    };
    let mut index = 0usize;
    while index < lines.len() {
        if lines[index].contains("<!-- START ") {
            let outfile = lines[index].replace("<!-- START ", "").replace(" -->", "");
            let outfile = outfile.trim().to_owned();
            if outfile.is_empty()
                || outfile.contains(['/', '\\'])
                || outfile.contains("..")
                || outfile.contains(':')
            {
                report
                    .warnings
                    .push(format!("skipped unsafe XML part name {outfile:?}"));
                index += 1;
                continue;
            }
            let mut xml = String::from("<?xml version=\"1.0\"?>\n<ModOps>\n");
            index += 1;
            while index < lines.len() && !lines[index].contains("<!-- END ") {
                xml.push_str(lines[index]);
                xml.push('\n');
                index += 1;
            }
            xml.push_str("</ModOps>\n");
            match validate_export_modops(&xml) {
                Ok(_) => {
                    let target = work_dir.join(&outfile);
                    fs::write(&target, xml.as_bytes())
                        .map_err(|error| format!("cannot write {}: {error}", target.display()))?;
                    report.extracted_files.push(outfile);
                }
                Err(error) => report.warnings.push(format!("{outfile} skipped: {error}")),
            }
        }
        index += 1;
    }
    // UNPACKMOD tail: FileDelete($FOLDER & "\data\config\export\main\asset\assets.xml").
    let copied_assets = work_dir
        .join("data")
        .join("config")
        .join("export")
        .join("main")
        .join("asset")
        .join("assets.xml");
    let _ = fs::remove_file(copied_assets);
    Ok(report)
}

/// Modal message pump that forwards all non-shortcut keys to the focused
/// control (so a prompt's EDIT receives typed text) and converts only
/// `intercept` key-downs into [`UiEvent::Key`]. Window/control notifications
/// still go through the native window procedure into [`drain_events`].
fn pump_with_text_input(intercept: &[u32], timeout_ms: u32) -> (bool, Vec<UiEvent>) {
    unsafe {
        MsgWaitForMultipleObjects(0, std::ptr::null(), 0, timeout_ms, QS_ALLINPUT);
    }
    let mut events = Vec::new();
    loop {
        let mut message: MSG = unsafe { std::mem::zeroed() };
        let got = unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) };
        if got == 0 {
            break;
        }
        if message.message == WM_QUIT {
            return (true, events);
        }
        if message.message == WM_KEYDOWN && intercept.contains(&(message.wParam as u32)) {
            events.push(UiEvent::Key {
                vk: message.wParam as u32,
                ctrl: false,
                window: message.hwnd as isize,
            });
            continue;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    (false, events)
}

/// The four working region documents, the optional farm-fix document and the
/// region file paths they were read from (`FERTUPDATE` inputs).
struct WorkDocuments {
    docs: [Document; 4],
    farm_fix: Option<Document>,
    paths: [Option<PathBuf>; 4],
}

/// Non-blocking core of the native Fertility Editor dialog (F29).
pub struct FertilityDialog {
    pub form: NativeForm,
    pub lang: Lang,
    resources: Resources,
    opts: FertilityOptions,
    /// Last info / error / prompt message (tests avoid modal boxes).
    pub last_notice: Option<String>,
    /// Report of the last successful save.
    pub last_save: Option<FertilitySaveReport>,
    /// Suffix of the last imported `new_mods\<sorter>0fert_<suffix>` package.
    pub last_import: Option<String>,
    /// Test hook: value returned by the `New MOD Name` prompt when
    /// `suppress_dialogs` is set (`None` = user cancelled).
    pub queued_mod_name: Option<String>,
    /// Test hook: answer for `Mod exists. Overwrite?` (`None` = Yes).
    pub queued_overwrite_confirm: Option<bool>,
    /// Test hook: answer for `Install MOD?` (`None` = No).
    pub queued_install_answer: Option<bool>,
    /// Test hook: choice returned by the import `QUICKCHOICE` dialog.
    pub queued_import_choice: Option<String>,
    pub done: bool,
    pub warnings: Vec<String>,
    /// In-process `INFOBOX` help panel (`#fertilities`), F49 `html_ui`.
    help_panel: Option<crate::html_ui::HtmlPanel>,
}

impl FertilityDialog {
    /// Create the hidden native form, restore the working folder if missing
    /// (58742–58744), apply `FERTUPDATE` (58770), select tab 0 (58769) and show.
    pub fn open(resources: &Resources, options: FertilityOptions) -> Result<Self, String> {
        if !options.layout.work_dir.is_dir() {
            fert_restore(&options.layout.template_dir, &options.layout.work_dir)
                .map_err(|error| format!("FERTRESTORE failed: {error}"))?;
        }
        let base = form_data_extra::form(FORM_ID)
            .ok_or_else(|| format!("{FORM_ID} missing from form_data_extra"))?;
        let texts = resources.load_texts(options.lang).unwrap_or_default();
        let specs: &'static [ControlSpec] =
            Box::leak(control_specs(options.lang, &texts).into_boxed_slice());
        let form = NativeForm::create(
            &base.window,
            specs,
            base.menus,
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
        let mut dialog = Self {
            form,
            lang: options.lang,
            resources: resources.clone(),
            opts: options,
            last_notice: None,
            last_save: None,
            last_import: None,
            queued_mod_name: None,
            queued_overwrite_confirm: None,
            queued_install_answer: None,
            queued_import_choice: None,
            done: false,
            warnings: Vec::new(),
            help_panel: None,
        };
        dialog.form.select_tab("$TABFRT", 0);
        if let Err(error) = dialog.reload_checks_from_work_dir() {
            dialog.warnings.push(error.clone());
            dialog.last_notice = Some(error);
        }
        dialog.form.show();
        Ok(dialog)
    }

    fn read_region_documents(&self) -> Result<WorkDocuments, String> {
        let mut docs: Vec<Document> = Vec::with_capacity(4);
        let mut paths: [Option<PathBuf>; 4] = Default::default();
        for (index, rid) in FERTILITY_REGION_RIDS.iter().enumerate() {
            let path = find_region_file(&self.opts.layout.work_dir, rid);
            let doc = match &path {
                Some(path) => read_document(path)?,
                None => Document::parse("<ModOps></ModOps>")
                    .map_err(|error| format!("placeholder XML: {error}"))?,
            };
            paths[index] = path;
            docs.push(doc);
        }
        let farm_fix_file = farm_fix_path(&self.opts.layout.work_dir);
        let farm_fix = if farm_fix_file.is_file() {
            Some(read_document(&farm_fix_file)?)
        } else {
            None
        };
        let docs: [Document; 4] = docs
            .try_into()
            .map_err(|_| "expected four region documents".to_owned())?;
        Ok(WorkDocuments {
            docs,
            farm_fix,
            paths,
        })
    }

    /// `FERTUPDATE($CFERTILITIES)` (58149–58197): read the working region and
    /// farm-fix documents and apply the checkbox states.
    pub fn reload_checks_from_work_dir(&mut self) -> Result<FertilityChecks, String> {
        let work = self.read_region_documents()?;
        let checks = fert_update(&work.docs, work.farm_fix.as_ref())
            .map_err(|error| format!("FERTUPDATE failed: {error}"))?;
        self.apply_checks(&checks);
        Ok(checks)
    }

    /// Apply backend check states to the live Win32 checkboxes (`BM_SETCHECK`).
    pub fn apply_checks(&self, checks: &FertilityChecks) {
        for region in 0..4 {
            for row in 0..FERTILITY_ROWS {
                self.set_check(region, row, checks.get(region, row));
            }
        }
    }

    /// `_ISCHECKED($CFERTILITIES[$TAB][$T])` / `GUICtrlSetState` for one box
    /// (0 unchecked, 1 checked, 2 indeterminate) via
    /// [`NativeForm::set_check_state`].
    pub fn set_check(&self, region: usize, row: usize, state: FertilityCheck) {
        let var = checkbox_var(region, row);
        self.form.set_check_state(&var, state.autoit_state());
    }

    /// Current state of one checkbox via [`NativeForm::check_state`].
    pub fn check_state(&self, region: usize, row: usize) -> FertilityCheck {
        let var = checkbox_var(region, row);
        FertilityCheck::from_autoit_state(self.form.check_state(&var))
    }

    /// Snapshot of all 4×28 checkbox states (`$CFERTILITIES`).
    pub fn read_checks(&self) -> FertilityChecks {
        let mut checks = FertilityChecks::new();
        for region in 0..4 {
            for row in 0..FERTILITY_ROWS {
                checks.set(region, row, self.check_state(region, row));
            }
        }
        checks
    }

    /// Programmatically select a tab page (0 = Old World .. 3 = Enbesa).
    pub fn select_tab(&self, page: usize) -> bool {
        self.form.select_tab("$TABFRT", page)
    }

    /// Layout paths currently in use.
    pub fn layout(&self) -> &FertilityLayout {
        &self.opts.layout
    }

    /// `FERTRESTORE()` (58198–58201) + `FERTUPDATE`: replace the working
    /// folder with the pristine template and reload the checkboxes.
    pub fn restore_all(&mut self) -> Result<(), String> {
        fert_restore(&self.opts.layout.template_dir, &self.opts.layout.work_dir)
            .map_err(|error| format!("FERTRESTORE failed: {error}"))?;
        self.reload_checks_from_work_dir().map(|_| ())
    }

    /// `<sorter>0fert_*` folder suffixes in `new_mods` for `SEPMODLOAD("0fert",
    /// …)` (58797–58806).
    pub fn list_import_choices(&self) -> Vec<String> {
        let prefix = format!("{}0fert_", self.opts.layout.sorter_prefix);
        let mut names = Vec::new();
        if let Ok(entries) = fs::read_dir(&self.opts.layout.new_mods_dir) {
            for entry in entries.flatten() {
                if !entry.path().is_dir() {
                    continue;
                }
                let folder = entry.file_name().to_string_lossy().into_owned();
                if let Some(suffix) = folder.strip_prefix(&prefix) {
                    if !suffix.is_empty() {
                        names.push(suffix.to_owned());
                    }
                }
            }
        }
        names.sort_by_key(|name| name.to_lowercase());
        names
    }

    /// `SEPMODLOAD("0fert", …)` data part: unpack `choice` and refresh the
    /// checkboxes (`DirRemove(work\data)` + `FERTUPDATE`, 58789–58791).
    pub fn import_mod(&mut self, choice: &str) -> Result<(), String> {
        let report = unpack_fertility_mod(
            &self.opts.layout.new_mods_dir,
            &self.opts.layout.sorter_prefix,
            choice,
            &self.opts.layout.work_dir,
        )?;
        self.warnings.extend(report.warnings);
        let data_dir = self.opts.layout.work_dir.join("data");
        if data_dir.exists() {
            let _ = fs::remove_dir_all(&data_dir);
        }
        self.reload_checks_from_work_dir()?;
        self.last_import = Some(choice.to_owned());
        Ok(())
    }

    fn choose_import_choice(&mut self, choices: &[String]) -> Option<String> {
        let title0 = translate(self.lang, "Import");
        let title1 = translate(self.lang, "Fertility");
        let texts = self.resources.load_texts(self.lang).unwrap_or_default();
        let params = QuickChoiceParams {
            parent: self.form.hwnd,
            lang: self.lang,
            title0: &title0,
            title1: &title1,
            choices,
            numsel: 1,
            checkboxes: 0,
            width: 400,
            height: 300,
            sort: true,
            single: 0,
            show_regions: false,
            region_of: None,
            texts: &texts,
        };
        let mut dialog = match QuickChoice::open(params, &self.resources) {
            Ok(dialog) => dialog,
            Err(error) => {
                self.notice(&format!("Could not open the Import dialog: {error}"));
                return None;
            }
        };
        self.form.enable(false);
        let _ = drain_events();
        let parent_hwnd = self.form.hwnd as isize;
        loop {
            if !pump_messages(15) {
                break;
            }
            let mut finished = false;
            for event in drain_events() {
                if matches!(event, UiEvent::Close { window } if window == parent_hwnd) {
                    dialog.handle_event(UiEvent::Close {
                        window: dialog.form.hwnd as isize,
                    });
                    finished = true;
                    break;
                }
                if dialog.handle_event(event) {
                    finished = true;
                    break;
                }
            }
            if finished || dialog.done || !dialog.form.is_alive() {
                break;
            }
        }
        let result = if dialog.accepted {
            dialog.result.clone()
        } else {
            None
        };
        drop(dialog);
        self.form.enable(true);
        self.form.foreground();
        result
    }

    /// `$BTRESTOREFRT` (58787–58792): choose a `0fert_*` mod and import it.
    fn begin_import(&mut self) {
        let choices = self.list_import_choices();
        if choices.is_empty() {
            self.notice(&translate(self.lang, "No mods found."));
            return;
        }
        let choice = if self.opts.suppress_dialogs {
            self.queued_import_choice.take()
        } else {
            self.choose_import_choice(&choices)
        };
        let Some(choice) = choice else {
            if self.opts.suppress_dialogs {
                self.last_notice = Some(format!("Import prompt requested: {}", choices.join("|")));
            }
            return;
        };
        if !choices.iter().any(|candidate| candidate == &choice) {
            if self.opts.suppress_dialogs {
                self.last_notice = Some(format!("Import prompt requested: {}", choices.join("|")));
            }
            return;
        }
        if let Err(error) = self.import_mod(&choice) {
            self.notice(&error);
        }
    }

    fn notice(&mut self, message: &str) {
        self.last_notice = Some(message.to_owned());
        if self.opts.suppress_dialogs {
            eprintln!("{message}");
        } else {
            message_box(self.form.hwnd, message, APP_TITLE, 0x40);
        }
    }

    /// `FERTSAVE` prompt `GETUSERVALUE("New MOD Name", …, "Fertility", 0)`
    /// (58045).
    fn prompt_mod_name(&mut self) -> Option<String> {
        let default = translate(self.lang, "Fertility");
        let mut prompt = match build_prompt(
            &self.resources,
            self.lang,
            self.form.hwnd,
            "New MOD Name",
            &default,
        ) {
            Ok(prompt) => prompt,
            Err(error) => {
                self.notice(&format!("Could not open the New MOD Name prompt: {error}"));
                return None;
            }
        };
        self.form.enable(false);
        let _ = drain_events();
        prompt.form.foreground();
        let mut quit = false;
        while !prompt.done {
            let (q, events) = pump_with_text_input(&[0x0D, 0x1B], 15);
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
            if prompt.done {
                break;
            }
            for event in drain_events() {
                prompt.handle_event(event);
                if prompt.done {
                    break;
                }
            }
        }
        let accepted = prompt.accepted;
        let value = prompt.value.clone();
        drop(prompt);
        self.form.enable(true);
        self.form.foreground();
        if accepted && !quit { Some(value) } else { None }
    }

    /// `$BTSAVEFRT` (58782–58783) → `FERTSAVE`: prompt, confirm overwrite,
    /// save, show `Success.`, `ASKAUTOINSTALL`.
    fn begin_save(&mut self) {
        let name = if self.opts.suppress_dialogs {
            match self.queued_mod_name.take() {
                Some(name) => name,
                None => {
                    self.last_notice = Some("New MOD Name prompt requested".to_owned());
                    return;
                }
            }
        } else {
            match self.prompt_mod_name() {
                Some(name) => name,
                None => return,
            }
        };
        self.save_mod_interactive(&name);
    }

    fn confirm(&mut self, question: &str) -> bool {
        if self.opts.suppress_dialogs {
            return true;
        }
        yes_no(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &YesNoOptions {
                text: question,
                mode: 1,
                ..YesNoOptions::default()
            },
        ) == YesNoResult::Yes
    }

    fn save_mod_interactive(&mut self, raw_name: &str) {
        if raw_name.trim().is_empty() {
            return;
        }
        let mod_name = if raw_name.starts_with("0fert_") {
            raw_name.to_owned()
        } else {
            format!("0fert_{raw_name}")
        };
        let package_name = format!("{}{mod_name}", self.opts.layout.sorter_prefix);
        if let Err(error) = sanitize_mod_folder_name(&package_name) {
            self.notice(&format!("Illegal name: {package_name} ({error})"));
            return;
        }
        let target = self.opts.layout.new_mods_dir.join(&package_name);
        if target.exists() {
            let overwrite = if self.opts.suppress_dialogs {
                self.queued_overwrite_confirm.take().unwrap_or(true)
            } else {
                let question = translate(self.lang, "Mod exists. Overwrite?");
                self.confirm(&question)
            };
            if !overwrite {
                return;
            }
        }
        if let Err(error) = self.save_mod_internal(&mod_name, true) {
            self.notice(&error);
            return;
        }
        let success = translate(self.lang, "Success.");
        self.notice(&success);
        let install = if self.opts.auto_install {
            true
        } else if self.opts.suppress_dialogs {
            self.queued_install_answer.take().unwrap_or(false)
        } else {
            let question = translate(self.lang, "Install MOD?");
            self.confirm(&question)
        };
        if install {
            match self.install_saved() {
                Ok(target) => {
                    let message = format!("{success} ({})", target.display());
                    self.last_notice = Some(message);
                }
                Err(error) => self.notice(&error),
            }
        }
    }

    /// `FERTSAVE` data part (58054–58132) + validation + `PACKMOD` +
    /// `CREATEMODTAG` (58044–58135), without prompts/install.
    ///
    /// `mod_name` is the already prefixed name (`0fert_<name>`).
    pub fn save_mod_internal(
        &mut self,
        mod_name: &str,
        overwrite: bool,
    ) -> Result<FertilitySaveReport, String> {
        let package_name = format!("{}{mod_name}", self.opts.layout.sorter_prefix);
        sanitize_mod_folder_name(&package_name)?;
        let target = self.opts.layout.new_mods_dir.join(&package_name);
        if target.exists() && !overwrite {
            return Err(format!("{} already exists", target.display()));
        }
        let checks = self.read_checks();
        let WorkDocuments { docs, paths, .. } = self.read_region_documents()?;
        let mut docs = docs;
        // Source ContinueLoop (58060): a missing region file does not
        // contribute region strings or irrigation flags.
        let mut effective = checks.clone();
        for (region, path) in paths.iter().enumerate() {
            if path.is_none() {
                for row in 0..FERTILITY_ROWS {
                    effective.set(region, row, FertilityCheck::Unchecked);
                }
            }
        }
        let names = text_name_map(&self.resources, self.lang);
        let outcome = fert_save(&effective, &mut docs, &names)
            .map_err(|error| format!("err: fertSave(): {error}"))?;
        let farm_fix_text = fert_close_farm_fix_mod(&outcome.farm_fix);
        // PACKMOD packs every *.xml file of the working folder; keep extra
        // XML parts unpacked from an imported mod in addition to the patched
        // region documents and the farm fix.
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        if let Ok(entries) = fs::read_dir(&self.opts.layout.work_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.to_lowercase().ends_with(".xml") || files.contains_key(&name) {
                    continue;
                }
                if let Ok(text) = fs::read_to_string(&path) {
                    files.insert(name, text);
                }
            }
        }
        for (region, path) in paths.iter().enumerate() {
            if let Some(path) = path {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let text = String::from_utf8_lossy(&docs[region].to_bytes()).into_owned();
                files.insert(name, text);
            }
        }
        files.insert(FARM_FIX_FILE.to_owned(), farm_fix_text.clone());
        let assets_xml = pack_mod_file(&files);
        // Validate before writing anything (deviation 1).
        let notes = validate_export_modops(&assets_xml)?;

        // Write the patched working documents (FERTSAVE 58094 / 58132).
        let mut region_files_written = Vec::new();
        for (region, path) in paths.iter().enumerate() {
            let Some(path) = path else { continue };
            fs::write(path, docs[region].to_bytes())
                .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
            if let Some(name) = path.file_name() {
                region_files_written.push(name.to_string_lossy().into_owned());
            }
        }
        let farm_fix_target = self.opts.layout.work_dir.join(FARM_FIX_FILE);
        fs::write(&farm_fix_target, farm_fix_text.as_bytes())
            .map_err(|error| format!("cannot write {}: {error}", farm_fix_target.display()))?;

        // PACKMOD (SORTER() & $NAME, $APPTEMP & "Fertility").
        // Built in the working folder, then swapped in, so a failed save keeps
        // the previous mod.
        let stage = self.opts.layout.work_dir.join("package");
        if stage.exists() {
            fs::remove_dir_all(&stage)
                .map_err(|error| format!("cannot remove {}: {error}", stage.display()))?;
        }
        let asset_dir = stage
            .join("data")
            .join("config")
            .join("export")
            .join("main")
            .join("asset");
        fs::create_dir_all(&asset_dir)
            .map_err(|error| format!("cannot create {}: {error}", asset_dir.display()))?;
        let work_data = self.opts.layout.work_dir.join("data");
        if work_data.is_dir() {
            copy_dir_recursive(&work_data, &stage.join("data"))?;
        }
        let assets_target = asset_dir.join("assets.xml");
        fs::write(&assets_target, assets_xml.as_bytes())
            .map_err(|error| format!("cannot write {}: {error}", assets_target.display()))?;

        // CREATEMODTAG(SORTER() & $NAME, "Fertility settings") (58135).
        let mut tag_text = String::from("[ModTool]\r\n");
        tag_text.push_str(MOD_TAG_TYPE);
        tag_text.push_str("\r\n\r\nGUIDs used:\r\n");
        for guid in standard_guids(&assets_xml) {
            tag_text.push_str(&guid);
            tag_text.push_str("\r\n");
        }
        let tag_target = stage.join("modtool.tag");
        fs::write(&tag_target, tag_text.as_bytes())
            .map_err(|error| format!("cannot write {}: {error}", tag_target.display()))?;
        let target =
            crate::paths::replace_mod(&stage, &self.opts.layout.new_mods_dir, &package_name)?;
        let _ = fs::remove_dir_all(&stage);

        let patched_regions = paths.iter().filter(|path| path.is_some()).count();
        let report = FertilitySaveReport {
            mod_name: mod_name.to_owned(),
            package_name,
            package_dir: target,
            assets_xml,
            tag_text,
            region_strings: outcome.region_strings,
            irrigation: outcome.irrigation,
            patched_regions,
            notes,
            region_files_written,
            installed_dir: None,
        };
        self.last_save = Some(report.clone());
        Ok(report)
    }

    /// `AUTOINSTALL($MODNAME)` (58848): copy the saved package into
    /// `<game>\mods\<package>`.
    pub fn install_saved(&mut self) -> Result<PathBuf, String> {
        let Some(report) = self.last_save.clone() else {
            return Err("no saved fertility mod to install".to_owned());
        };
        let Some(game_mods) = self.opts.layout.game_mods_dir.clone() else {
            return Err("Auto-install target is not configured.".to_owned());
        };
        let target =
            crate::paths::replace_mod(&report.package_dir, &game_mods, &report.package_name)?;
        if let Some(saved) = self.last_save.as_mut() {
            saved.installed_dir = Some(target.clone());
        }
        Ok(target)
    }

    /// `FERTSAVE` without prompt/install (testable core): returns `Ok(None)`
    /// when the name is empty or overwriting an existing folder is declined.
    pub fn save_mod(
        &mut self,
        raw_name: &str,
        confirm_overwrite: bool,
    ) -> Result<Option<FertilitySaveReport>, String> {
        if raw_name.trim().is_empty() {
            return Ok(None);
        }
        let mod_name = if raw_name.starts_with("0fert_") {
            raw_name.to_owned()
        } else {
            format!("0fert_{raw_name}")
        };
        let package_name = format!("{}{mod_name}", self.opts.layout.sorter_prefix);
        sanitize_mod_folder_name(&package_name)?;
        let target = self.opts.layout.new_mods_dir.join(&package_name);
        if target.exists() && !confirm_overwrite {
            return Ok(None);
        }
        self.save_mod_internal(&mod_name, true).map(Some)
    }

    /// `$BTHELPFERT` (58776–58777): `INFOBOX("#fertilities")` opens the native
    /// F49 `HtmlPanel` at `#fertilities`; a missing help file records an
    /// honest notice (no browser fallback).
    fn show_help(&mut self) {
        if let Err(error) = crate::html_ui::show_info_box(
            &mut self.help_panel,
            &self.resources,
            self.lang,
            "#fertilities",
            self.form.hwnd,
        ) {
            self.notice(&format!(
                "Help {} is not available: {error}",
                HelpAnchor::Fertilities
            ));
        }
    }

    /// Active native `INFOBOX` help panel (F49), when open.
    pub fn help_panel(&self) -> Option<&crate::html_ui::HtmlPanel> {
        self.help_panel.as_ref()
    }

    /// Rebuild the form in `lang`, preserving all checkbox states and the
    /// selected tab.
    pub fn switch_language(&mut self, lang: Lang, resources: &Resources) -> Result<(), String> {
        if self.done {
            return Ok(());
        }
        let checks = self.read_checks();
        let selected_tab = self.form.tab_selected("$TABFRT").unwrap_or(0);
        let base = form_data_extra::form(FORM_ID)
            .ok_or_else(|| format!("{FORM_ID} missing from form_data_extra"))?;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let specs: &'static [ControlSpec] =
            Box::leak(control_specs(lang, &texts).into_boxed_slice());
        let new_form = NativeForm::create(
            &base.window,
            specs,
            base.menus,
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
        self.apply_checks(&checks);
        self.form.select_tab("$TABFRT", selected_tab.min(3));
        self.form.show();
        Ok(())
    }

    /// Process a UI event; returns `true` once the dialog is closed.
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
                self.done = true;
                true
            }
            UiEvent::Key { vk, .. } => {
                if vk == 0x1B {
                    crate::html_ui::close_info_box(&mut self.help_panel);
                    self.done = true;
                }
                self.done
            }
            UiEvent::Command { window, id, .. } if window == hwnd => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match var {
                    "$BTHELPFERT" => self.show_help(),
                    "$BTCANCELFRT" => {
                        crate::html_ui::close_info_box(&mut self.help_panel);
                        self.done = true;
                    }
                    "$BTRESTOREALLFRT" => {
                        if let Err(error) = self.restore_all() {
                            self.notice(&error);
                        }
                    }
                    "$BTRESTOREFRT" => self.begin_import(),
                    "$BTSAVEFRT" => self.begin_save(),
                    _ => {}
                }
                self.done
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                if self.form.kind_by_control_id(id) == Some(Kind::Tab) && code as i32 == -551
                /* TCN_SELCHANGE */
                {
                    self.form.sync_tab_from_control(id);
                }
                false
            }
            _ => false,
        }
    }

    /// Blocking modal loop: create the `DESATURATEGUI_ON` guard (58708),
    /// disable the parent, pump messages until the dialog closes, drop the
    /// form and guard, re-enable and foreground the parent.
    pub fn run(mut self) {
        let parent = self.opts.parent;
        let parent_alive = !parent.is_null() && unsafe { IsWindow(parent) != 0 };
        // DESATURATEGUI_ON($PARENT, $G_DESATURATE_VALUE) (58708), gated by the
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
                    self.done = true;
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
        drop(self);
        // DESATURATEGUI_OFF($ISDESAT, 1, $FERTILITYGUI) (58779) on every exit.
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
    }
}

/// Blocking `CREATEFERTILITYGUI($PARENT, $MODE = 0)` (58707–58795): opens the
/// dialog and runs its modal loop until `$BTCANCELFRT`/Esc/Close.
pub fn create_fertility_gui(
    options: FertilityOptions,
    resources: &Resources,
) -> Result<(), String> {
    let dialog = FertilityDialog::open(resources, options)?;
    dialog.run();
    Ok(())
}

/// `$FERTFIELDS` constant table re-exported for tests.
pub const FARM_FIELDS: [&str; FERTILITY_ROWS] = FERTILITY_FIELDS;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_have_four_tabs_and_28_boxes_per_tab() {
        let texts = GameTexts::default();
        let specs = control_specs(Lang::English, &texts);
        // 8 pics + label + help + 4 buttons + tab + tab background = 16
        // + 4 tab items + 112 checkboxes + closing tab item = 133.
        assert_eq!(specs.len(), 16 + 4 + 4 * FERTILITY_ROWS + 1);
        let boxes: Vec<&ControlSpec> = specs
            .iter()
            .filter(|spec| spec.var.starts_with("$CFERTILITIES["))
            .collect();
        assert_eq!(boxes.len(), 112);
        let first = boxes
            .iter()
            .find(|spec| spec.var == "$CFERTILITIES[1][1]")
            .unwrap();
        assert_eq!(first.kind, Kind::Checkbox);
        assert_eq!(first.rect, Rect::new(24, 88, 160, 20));
        assert_eq!(first.text_en, "1010569");
        assert_eq!(first.tooltip_en, "1010569");
        let last = boxes
            .iter()
            .find(|spec| spec.var == "$CFERTILITIES[4][28]")
            .unwrap();
        assert_eq!(last.kind, Kind::Checkbox);
        assert_eq!(last.style_value, 6);
        assert_eq!(crate::form::native_style(last) & 0xF, 6);
        assert_eq!(crate::form::native_style(first) & 0xF, 3);
        assert_eq!(last.rect, Rect::new(504, 232, 160, 20));
        // Mod(T,4)=0 → next row, else next column: row 5 starts at x=24.
        let row5 = boxes
            .iter()
            .find(|spec| spec.var == "$CFERTILITIES[1][5]")
            .unwrap();
        assert_eq!(row5.rect, Rect::new(24, 112, 160, 20));
        let tabs: Vec<&ControlSpec> = specs
            .iter()
            .filter(|spec| spec.kind == Kind::TabItem)
            .collect();
        assert_eq!(tabs.len(), 5);
        assert!(tabs[4].text_en.is_empty(), "closing empty tab item");
    }

    #[test]
    fn pack_mod_file_skips_xml_envelopes_and_keeps_markers() {
        let mut files = BTreeMap::new();
        files.insert(
            "000000 [FarmFix].xml".to_owned(),
            "<?xml version=\"1.0\"?>\n<ModOps>\n  <ModOp GUID=\"1\" Type=\"replace\" Path=\"//X\">\n    <X/>\n  </ModOp>\n</ModOps>\n".to_owned(),
        );
        files.insert(
            "5000000 [Old].xml".to_owned(),
            "<?xml version=\"1.0\"?>\n<ModOps>\n\t<ModOp GUID=\"5000000\" Type=\"replace\" Path=\"//AllowedFertilities\">\n\t\t<AllowedFertilities>\n\t\t</AllowedFertilities>\n\t</ModOp>\n</ModOps>\n".to_owned(),
        );
        let xml = pack_mod_file(&files);
        assert!(xml.contains("<!-- START 000000 [FarmFix].xml -->"));
        assert!(xml.contains("<!-- END 000000 [FarmFix].xml -->"));
        assert!(xml.contains("<!-- START 5000000 [Old].xml -->"));
        assert_eq!(xml.matches("<ModOps>").count(), 1);
        assert_eq!(xml.matches("</ModOps>").count(), 1);
        assert!(xml.contains("<?xml version=\"1.0\"?>\r\n<ModOps>"));
        validate_export_modops(&xml).expect("packed ModOps validates");
    }

    #[test]
    fn checkbox_vars_match_source_indexing() {
        assert_eq!(checkbox_var(0, 0), "$CFERTILITIES[1][1]");
        assert_eq!(checkbox_var(3, 27), "$CFERTILITIES[4][28]");
    }
}
