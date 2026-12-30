//! The "Export MOD" window (`CREATEMOD`, AutoIt 53064–53283) and everything it
//! writes: the mod folder in `new_mods` with `assets.xml`, icon, model
//! (`FIXMODEL`), texts, `modtool.tag`, and the installed
//! copy in the game's mods (`AUTOINSTALL`, 54390).
//!
//! An editor fills a [`CreateModRequest`] and calls [`open_create_mod`]. Tests
//! drive the window itself through [`CreateModDialog`].
//!
//! The window is 360 pixels wide, or 600 when other mods in `new_mods` already
//! use one of the GUIDs; these are then listed and can be deleted.
//!
//! Different from the original on purpose:
//!
//! * The mod is written to a hidden folder first and then renamed, so a failed
//!   export never destroys an existing mod, and the window stays open.
//! * "Save" is disabled while the name cannot be a folder name. The original
//!   closes the window without saving.
//! * The mod being exported is not reported as a duplicate of itself.
//! * `modinfo.Json` (public buildings) goes into the folder of the mod. The
//!   original's `MAKEJSON` misses it when the names start with `_`.
//!
//! It never writes into the original program folder.

use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, SendMessageW};

use modtool_features::buildmenu::clean_string;
use modtool_features::export::{
    ExportLayout, ExportPlan, ExportRequest, InstallOptions, ModelCopyReport, ModelDimensions,
    OverwritePolicy, build_mod, plan_export,
};
use modtool_features::modmanager::{mod_delete, mod_get_guid};
use modtool_mods::{InstallOutcome, LegacyEditor, ModOpsDocument};

use crate::app::APP_TITLE;
use crate::desaturate::ModalDesaturation;
use crate::form::{ControlSpec, Lang, WindowSpec, translate};
use crate::form_data_extra::form as extra_form;
use crate::infomsg_ui::{InfoMsg, InfoMsgOptions};
use crate::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages, status,
};
use crate::packaging::{ASSETS_XML_RELATIVE_PATH, MOD_GUID_BASE, sanitize_mod_folder_name};
use crate::resources::Resources;

/// Form id in `form_data_extra`.
pub const FORM_ID: &str = "F14";
/// AutoIt entry point of the dialog.
pub const FORM_FUNCTION: &str = "CREATEMOD";
/// Base window width (`$GUIW = 360`, 53066).
pub const WINDOW_WIDTH: i32 = 360;
/// Window height (`$GUIH = 280`, 53067).
pub const WINDOW_HEIGHT: i32 = 280;
/// Extra width when duplicate GUIDs were found (`$GUIW += 240`, 53097).
pub const DOUBLE_GUID_EXTRA_WIDTH: i32 = 240;
/// `$G_BASEGUIDLOWEST` (38958) / [`MOD_GUID_BASE`].
pub const BASE_GUID_LOWEST: u32 = MOD_GUID_BASE;
/// `$GGTARGET` folder default name (`new_mods`).
pub const DEFAULT_NEW_MODS_DIR: &str = "new_mods";
/// `$COL_SHADE` (38610 = `0xE0DAB4`, RGB warm beige/tan), ListView background
/// in F14 and the per-row shade of duplicate rows in `$G_DBLLIST`.
pub const COL_SHADE: u32 = 14_735_028;
/// `$COL_RED` (38603), `$BTDELETEDBL` background and `SHOWINFOMSG("Error
/// installing MOD!")` (54404).
pub const COL_RED: u32 = 15_769_760;
/// `$COL_BLUE` (38606), `SHOWINFOMSG("Saving...")` (53260) and
/// `SHOWINFOMSG("MOD installed.")` (54400) overlay colour.
pub const COL_BLUE: u32 = 12_632_319;
/// `$COL_BACKCOLOR` (38945), `$IGUIDS_SAVE` background / `$C_BACKCOLOR`.
pub const COL_BACK: u32 = 14_340_007;
/// `$BTSAVE_SAVE` background (10551200, 53160).
pub const COL_SAVE: u32 = 10_551_200;
/// `$BTCANCEL_SAVE` background (16752800, 53143).
pub const COL_CANCEL: u32 = 16_752_800;
/// `$IMODNAME_SAVE` background (`$C_BACKCOLOR + 2105376`, 53139).
pub const COL_MODNAME: u32 = 16_445_383;

/// `IDYES` result of `MessageBoxW(MB_YESNO)`.
const IDYES: i32 = 6;
/// `MB_YESNO | MB_ICONQUESTION`.
const MB_YES_NO_QUESTION: u32 = 0x24;
/// `MB_ICONERROR`.
const MB_ICONERROR: u32 = 0x10;
/// `MB_ICONWARNING`.
const MB_ICONWARNING: u32 = 0x30;
/// `MB_ICONINFORMATION`.
const MB_ICONINFORMATION: u32 = 0x40;
/// `VK_RETURN`.
const VK_RETURN: u32 = 0x0D;
/// `VK_ESCAPE`.
const VK_ESCAPE: u32 = 0x1B;
/// `EN_CHANGE`.
const EN_CHANGE: u16 = 0x0300;
/// `BN_CLICKED`.
const BN_CLICKED: u16 = 0;
/// `EM_SETSEL`.
const EM_SETSEL: u32 = 0x00B1;

/// Whether the model's `.ifo` has no `<BuildBlocker>`, so `FIXMODEL` has to
/// ask for the size.
fn model_needs_size(layout: &ExportLayout, model: &str) -> bool {
    let root = layout
        .model_source_dir
        .clone()
        .unwrap_or_else(|| layout.modgraphics_dir());
    let relative = model
        .trim()
        .replace('\\', "/")
        .replace("modgraphics", "graphics");
    let cfg = root.join(relative);
    cfg.is_file()
        && fs::read(cfg.with_extension("ifo")).is_ok_and(|bytes| {
            !String::from_utf8_lossy(&bytes)
                .to_ascii_lowercase()
                .contains("<buildblocker")
        })
}

/// Paint every duplicate row of `$G_DBLLIST` with `$COL_SHADE` (53129) via
/// the native ListView per-row colour custom draw, clearing stale colours
/// first so a rebuilt/deleted list never keeps colours on out-of-range rows.
fn paint_duplicate_list_rows(form: &NativeForm) {
    form.listview_clear_row_colors("$G_DBLLIST");
    for row in 0..form.listview_count("$G_DBLLIST") {
        form.listview_set_row_color("$G_DBLLIST", row, COL_SHADE);
    }
}

// ---------------------------------------------------------------------------
// Mod name and metadata helpers
// ---------------------------------------------------------------------------

/// `CLEANSTRING` (44131–44182) as used by `CREATEMOD` (53166, 53231):
/// lowercase ASCII `[a-z0-9_]`, umlauts transliterated, spaces, `.` and `/`
/// (after the legacy intermediate `-` passes the final ASCII filter) become
/// `_`, other punctuation is removed or replaced with `_`.
pub fn clean_mod_name(raw: &str) -> String {
    clean_string(raw)
}

/// Validate and clean the raw `$IMODNAME_SAVE` text.
///
/// Applies `CLEANSTRING`, rejects an empty cleaned name, and validates the
/// final folder name `sorter + cleaned` with
/// [`sanitize_mod_folder_name`] (single path component, no reserved Windows
/// names, no trailing dot/space, ...), plus the 255-character component limit
/// (added by the port). Returns the cleaned mod name (without the sorter
/// prefix).
pub fn validate_mod_name_input(raw: &str, sorter: &str) -> Result<String, String> {
    let cleaned = clean_mod_name(raw);
    if cleaned.is_empty() {
        return Err(format!("mod name {raw:?} is empty after CLEANSTRING"));
    }
    let folder_name = format!("{sorter}{cleaned}");
    if folder_name.len() > 255 {
        return Err(format!(
            "mod folder name is too long ({} characters; Windows allows 255)",
            folder_name.len()
        ));
    }
    sanitize_mod_folder_name(&folder_name)?;
    Ok(cleaned)
}

/// Target folder name of an export (`SORTER()` + cleaned mod name).
pub fn target_folder_name(layout: &ExportLayout, cleaned_mod_name: &str) -> String {
    format!("{}{}", layout.sorter(), cleaned_mod_name)
}

/// Target folder path of an export under `new_mods` (`$GGTARGET`).
pub fn target_mod_dir(layout: &ExportLayout, cleaned_mod_name: &str) -> PathBuf {
    layout
        .new_mods_dir
        .join(target_folder_name(layout, cleaned_mod_name))
}

/// `AUTOINSTALL` / checkbox defaults (`$G_AUTOINSTALL = 1`,
/// `$G_AUTOINSTALLMODELS` recomputed at 53150–53158, `$G_BACKUPMODS = 0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateModInstall {
    /// `$GGANNOPATH\mods`: install destination for `AUTOINSTALL`. `None`
    /// means the hook is not configured; checking Install then reports
    /// honestly that the mod was not installed.
    pub mods_dir: Option<PathBuf>,
    /// `$G_BACKUPMODS`: move an existing installed mod to `-<name>.NNNN`
    /// (`CollisionPolicy::Backup`) instead of replacing it.
    pub backup_existing: bool,
    /// `$G_AUTOINSTALL` (default `true` = 38377): initial Install state.
    pub auto_install: bool,
    /// Explicit `$G_AUTOINSTALLMODELS`; `None` uses the legacy rule
    /// `!model_is_original || vehicle_with_skins`.
    pub auto_install_models: Option<bool>,
    /// `$ODICTCFG` contains the model path (the model is an original game
    /// model, so its graphics folder is not copied by default → Model
    /// unchecked at 53150–53154).
    pub model_is_original: bool,
    /// Vehicle editor with skins (`$LSKINS` count > 0) forces Model checked
    /// (53155–53157).
    pub vehicle_with_skins: bool,
}

impl Default for CreateModInstall {
    fn default() -> Self {
        Self {
            mods_dir: None,
            backup_existing: false,
            auto_install: true,
            auto_install_models: None,
            model_is_original: false,
            vehicle_with_skins: false,
        }
    }
}

impl CreateModInstall {
    fn initial_model_checked(&self) -> bool {
        match self.auto_install_models {
            Some(value) => value || self.vehicle_with_skins,
            None => self.vehicle_with_skins || !self.model_is_original,
        }
    }
}

/// Complete input of one `CREATEMOD` dialog session.
///
/// `export` carries the caller's save XML, outputs, names, registry, icon,
/// model and extra resources.
#[derive(Debug, Clone)]
pub struct CreateModRequest {
    /// Caller export request (`$SAVENAME`, `$ONAME`, `$MODEL`, outputs, ...).
    pub export: ExportRequest,
    /// `AUTOINSTALL` / checkbox defaults.
    pub install: CreateModInstall,
    /// Count shown in `GUIDs used (N total)` (`UBound($G_USEDGUIDS)`); `None`
    /// counts the program's used GUIDs.
    pub used_guids_total: Option<usize>,
    /// Further `$GGUIDCOLLECTOR` entries after the object and its text:
    /// `<guid> (production chain);<guid> (trigger unhide);…`.
    pub collector: String,
}

impl CreateModRequest {
    /// Request with the default settings.
    pub fn new(export: ExportRequest) -> Self {
        Self {
            export,
            install: CreateModInstall::default(),
            used_guids_total: None,
            collector: String::new(),
        }
    }

    /// `$GGUIDCOLLECTOR` with one GUID per line (53176).
    fn guids_text(&self, plan: &ExportPlan) -> String {
        let export = &self.export;
        let mut lines = vec![format!("{} (object name)", export.object_guid)];
        if numeric_at_least(&export.description_guid, 1) {
            lines.push(format!("{} (description text)", export.description_guid));
        }
        let extra = self.collector.split(';').map(str::trim);
        lines.extend(extra.filter(|entry| !entry.is_empty()).map(str::to_owned));
        for guid in &plan.collector_guids {
            if !lines
                .iter()
                .any(|line| line.split(' ').next() == Some(guid.as_str()))
            {
                lines.push(guid.clone());
            }
        }
        lines.join("\r\n")
    }
}

fn editor_supports_model_install(editor: LegacyEditor) -> bool {
    matches!(
        editor,
        LegacyEditor::Farm | LegacyEditor::Factory | LegacyEditor::Vehicle | LegacyEditor::Public
    )
}

fn numeric_at_least(raw: &str, minimum: u32) -> bool {
    raw.trim()
        .parse::<u64>()
        .is_ok_and(|value| value >= u64::from(minimum))
}

// ---------------------------------------------------------------------------
// Notices and results
// ---------------------------------------------------------------------------

/// Severity of a native notice produced by the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeLevel {
    Info,
    Warning,
    Error,
}

impl NoticeLevel {
    /// `MessageBoxW` icon flag for the level.
    pub const fn message_box_flags(self) -> u32 {
        match self {
            NoticeLevel::Info => MB_ICONINFORMATION,
            NoticeLevel::Warning => MB_ICONWARNING,
            NoticeLevel::Error => MB_ICONERROR,
        }
    }
}

/// One honest notice (validation error, unported help, scoped delete, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateModNotice {
    pub level: NoticeLevel,
    pub text: String,
}

/// Record of one `SHOWINFOMSG` overlay call attempted by the dialog
/// (test/evidence seam; the live window is exposed through
/// [`CreateModDialog::info_overlay`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoOverlayRecord {
    /// Translated `$TEXT` (`"Saving..."`, `"MOD installed."`,
    /// `"Error installing MOD!"`).
    pub text: String,
    /// `$CLOSE` in milliseconds (`0` = caller-managed / `$FORGET`).
    pub close_ms: u32,
    /// `$COLOR` (`COL_BLUE` / `COL_RED`).
    pub color: u32,
    /// `$FORGET` (closed by a later `HIDEINFOMSG`) vs auto-hide toast.
    pub forget: bool,
    /// Whether the native F17 window was created.
    pub shown: bool,
    /// HWND of the created F17 window (`None` when `shown` is false); tests
    /// can use this to verify the window is destroyed after hide/tick/drop.
    pub hwnd: Option<HWND>,
}

/// Successful result of one `CREATEMOD` save.
#[derive(Debug, Clone)]
pub struct CreateModResult {
    /// Final cleaned mod name without sorter prefix.
    pub mod_name: String,
    /// Final folder name (`SORTER()` + `mod_name`).
    pub folder_name: String,
    /// Final mod folder under `new_mods`.
    pub mod_dir: PathBuf,
    /// All mod-relative files in the published folder (sorted, `/`).
    pub files: Vec<String>,
    /// `modtool.tag` content type (`Product`, `Factory`, ...).
    pub tag_type: String,
    /// Icon base name (`CLEANSTRING($ONAME)` without region suffix).
    pub icon_name: String,
    /// Icon was copied into the mod folder.
    pub icon_copied: bool,
    /// Icon was mirrored into the app `modgraphics` preview cache.
    pub icon_mirrored: bool,
    /// `<Text>` entries per language file (`SAVELANGUAGES`).
    pub texts_entries: usize,
    /// Number of `texts_<lang>.xml` files written (always 11).
    pub texts_files: usize,
    /// `$GINSTALLFLAG` committed by Save: 0 = no install, 1 = install,
    /// 2 = install + model graphics folder.
    pub install_flag: u8,
    /// `$G_AUTOINSTALLMODELS` after Save.
    pub auto_install_models: bool,
    /// `AUTOINSTALL` outcome when an install target was configured and
    /// Install was checked.
    pub installed: Option<InstallOutcome>,
    /// Install failure / not-configured message (mod folder still created).
    pub install_error: Option<String>,
    /// An existing mod folder was replaced.
    pub replaced_existing: bool,
    /// First `Standard/GUID` of the replaced mod folder whose `EditorFiles`
    /// `_MOD].xml` wrappers were cleaned (`MODGETGUID`/`MODDELETE`,
    /// 61283–61286; `None` when no previous folder existed or its
    /// `assets.xml` had no readable GUID).
    pub overwritten_guid: Option<String>,
    /// Number of `EditorFiles` `_MOD].xml` wrapper files removed for
    /// [`Self::overwritten_guid`] (`MODDELETE`, 44687–44723).
    pub removed_wrappers: usize,
    /// Folders that could not be removed after publishing (normally empty).
    pub leftover_paths: Vec<PathBuf>,
    /// GUIDs allocated by the output builders (chain/trigger/reset).
    pub allocated_guids: Vec<String>,
    /// Other `new_mods` folders that contain a used GUID (final scan).
    pub duplicate_guids: Vec<String>,
    /// `FIXMODEL` copy report (never present for Product/Item, 53277).
    pub model: Option<ModelCopyReport>,
    /// Non-fatal warnings (duplicate GUIDs, icon/model/install, ...).
    pub warnings: Vec<String>,
}

impl CreateModResult {
    /// All `texts_<lang>.xml` paths in `files` (normally 11).
    pub fn language_files(&self) -> Vec<String> {
        self.files
            .iter()
            .filter(|file| file.starts_with("data/config/gui/texts_"))
            .cloned()
            .collect()
    }
}

// ---------------------------------------------------------------------------
// F14 form construction
// ---------------------------------------------------------------------------

struct F14Bindings {
    width: i32,
    has_duplicates: bool,
    object_name: &'static str,
    mod_name: &'static str,
    guids_text: &'static str,
    guids_label_en: &'static str,
    guids_label_de: &'static str,
    install_checked: bool,
    model_checked: bool,
    model_enabled: bool,
    save_enabled: bool,
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Build the F14 control table from the generated `F14` specification with
/// the resolved `$GUIW` coordinates, the dynamic texts and the initial
/// checkbox/Save states.
fn build_f14_specs(bindings: &F14Bindings) -> Vec<ControlSpec> {
    let spec = extra_form(FORM_ID).expect("F14 is registered in form_data_extra");
    let mut controls = Vec::with_capacity(spec.controls.len());
    for base in spec.controls {
        let mut control = *base;
        match control.instance {
            // CREATEWINDOW($GUIW, $GUIH, 1) 53104, 67710–67720.
            "F14-I0001" => control.rect.w = bindings.width - 50,
            "F14-I0003" => control.rect.x = bindings.width - 4,
            "F14-I0004" => control.rect.w = bindings.width,
            "F14-I0006" | "F14-I0008" => control.rect.x = bindings.width - 16,
            "F14-I0009" => control.rect.x = bindings.width - 50,
            "F14-I0010" => control.rect.w = bindings.width - 108,
            // Warning labels, ListView and Delete button exist only inside
            // `If $DBLARR[0] > 0 Then` (53116–53132).
            "F14-I0011" | "F14-I0012" | "F14-I0013" | "F14-I0014" => {
                if !bindings.has_duplicates {
                    continue;
                }
            }
            "F14-I0017" => {
                control.text_en = bindings.object_name;
                control.text_de = bindings.object_name;
            }
            "F14-I0019" => {
                control.text_en = bindings.mod_name;
                control.text_de = bindings.mod_name;
            }
            "F14-I0020" => {
                control.text_en = bindings.guids_label_en;
                control.text_de = bindings.guids_label_de;
            }
            "F14-I0021" => {
                control.text_en = bindings.guids_text;
                control.text_de = bindings.guids_text;
            }
            "F14-I0023" => control.checked = bindings.install_checked,
            "F14-I0024" => {
                control.checked = bindings.model_checked;
                control.enabled = bindings.model_enabled;
            }
            "F14-I0025" => control.enabled = bindings.save_enabled,
            _ => {}
        }
        controls.push(control);
    }
    controls
}

/// Canonicalize the deepest existing ancestor of `path` and append the
/// remaining components (the target folder may not exist yet).
fn canonical_with_missing(path: &Path) -> Option<PathBuf> {
    let mut current = path;
    let mut suffix: Vec<&std::ffi::OsStr> = Vec::new();
    loop {
        if let Ok(canonical) = fs::canonicalize(current) {
            let mut out = canonical;
            for part in suffix.iter().rev() {
                out.push(part);
            }
            return Some(out);
        }
        let name = current.file_name()?;
        suffix.push(name);
        current = current.parent()?;
    }
}

/// A live (non-null) window handle, used as the F17 overlay owner.
fn live_window(hwnd: HWND) -> Option<HWND> {
    (!hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0).then_some(hwnd)
}

fn path_is_inside(path: &Path, base: &Path) -> bool {
    if let (Some(path), Some(base)) = (canonical_with_missing(path), canonical_with_missing(base))
        && path.starts_with(&base)
    {
        return true;
    }
    path.starts_with(base)
}

/// Ensure the dialog never writes into `<workspace>/ModTool_5.5`.
fn ensure_writable_target(resources: &Resources, layout: &ExportLayout) -> Result<(), String> {
    let Some(root) = &resources.workspace_root else {
        return Ok(());
    };
    let shipped = root.join("ModTool_5.5");
    for path in [layout.app_dir(), layout.new_mods_dir.as_path()] {
        if path_is_inside(path, &shipped) {
            return Err(format!(
                "refusing to write into the read-only shipped ModTool tree: {}",
                path.display()
            ));
        }
    }
    Ok(())
}

fn current_state_valid(request: &CreateModRequest, raw_name: &str) -> bool {
    validate_mod_name_input(raw_name, request.export.layout.sorter()).is_ok()
}

// ---------------------------------------------------------------------------
// Dialog core
// ---------------------------------------------------------------------------

/// Overwrite confirmation callback (`$MODNAME`, current language) -> yes/no.
type OverwriteConfirm = Box<dyn FnMut(&str, Lang) -> bool>;
/// Question for the size of a model (`GET2VAL`), `None` keeps the default.
type SizeQuestion = Box<dyn FnMut() -> Option<ModelDimensions>>;

/// Non-blocking core of the native `CREATEMOD` (`F14`) dialog.
///
/// Save writes the mod into the `new_mods` directory of the layout.
pub struct CreateModDialog {
    /// The live native F14 form.
    pub form: NativeForm,
    /// Current UI language.
    pub lang: Lang,
    parent: HWND,
    resources: Resources,
    request: CreateModRequest,
    plan: ExportPlan,
    duplicate_mods: Vec<String>,
    removed_duplicates: Vec<String>,
    notices: Vec<CreateModNotice>,
    overwrite_confirm: Option<OverwriteConfirm>,
    size_question: Option<SizeQuestion>,
    /// The dialog finished (saved or cancelled).
    pub done: bool,
    /// The dialog was cancelled (Cancel/Esc/Close/overwrite declined).
    pub cancelled: bool,
    /// Result of a successful Save.
    pub result: Option<CreateModResult>,
    last_error: Option<String>,
    /// Live native F17 `SHOWINFOMSG` overlay (`"Saving..."`, `"MOD
    /// installed."`, `"Error installing MOD!"`); non-blocking: tick/handle
    /// events or drop it.
    info_overlay: Option<InfoMsg>,
    /// History of `SHOWINFOMSG` calls attempted by this dialog (test seam).
    overlay_history: Vec<InfoOverlayRecord>,
}

impl CreateModDialog {
    /// Create the real F14 window for `request`.
    ///
    /// Runs the non-writing preflight (`plan_export`, default mod name and
    /// duplicate-GUID scan) and rejects layouts targeting the shipped tree.
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        request: &CreateModRequest,
    ) -> Result<Self, String> {
        ensure_writable_target(resources, &request.export.layout)?;
        status(&translate(lang, "scanning all GUIDs..."), 0);
        let mut preflight = request.export.clone();
        preflight.mod_name = None;
        preflight.overwrite = OverwritePolicy::Fail;
        preflight.install = InstallOptions::default();
        let plan = plan_export(&preflight)
            .map_err(|error| format!("CREATEMOD preflight failed: {error}"))?;
        let duplicate_mods = plan.duplicate_guids.clone();
        let form = Self::create_form(parent, lang, resources, request, &plan, &duplicate_mods)?;
        let mut dialog = Self {
            form,
            lang,
            parent,
            resources: resources.clone(),
            request: request.clone(),
            plan,
            duplicate_mods,
            removed_duplicates: Vec::new(),
            notices: Vec::new(),
            overwrite_confirm: None,
            size_question: None,
            done: false,
            cancelled: false,
            result: None,
            last_error: None,
            info_overlay: None,
            overlay_history: Vec::new(),
        };
        dialog.refresh_save_enabled();
        dialog.form.show();
        dialog.form.foreground();
        if let Some(hwnd) = dialog.form.hwnd_by_var("$IMODNAME_SAVE") {
            dialog.form.set_focus_var("$IMODNAME_SAVE");
            unsafe {
                SendMessageW(hwnd, EM_SETSEL, 0, -1);
            }
        }
        if let Some(error) = &dialog.last_error {
            dialog.push_notice(NoticeLevel::Error, error.clone());
        }
        Ok(dialog)
    }

    fn create_form(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        request: &CreateModRequest,
        plan: &ExportPlan,
        duplicate_mods: &[String],
    ) -> Result<NativeForm, String> {
        let width = if duplicate_mods.is_empty() {
            WINDOW_WIDTH
        } else {
            WINDOW_WIDTH + DOUBLE_GUID_EXTRA_WIDTH
        };
        let used_total = request
            .used_guids_total
            .or_else(|| {
                crate::dialogs::guid_session_base().map(|_| crate::dialogs::used_guids().len())
            })
            .unwrap_or(plan.collector_guids.len());
        let bindings = F14Bindings {
            width,
            has_duplicates: !duplicate_mods.is_empty(),
            object_name: leak(request.export.object_name.clone()),
            mod_name: leak(plan.default_mod_name.clone()),
            guids_text: leak(request.guids_text(plan)),
            guids_label_en: leak(format!(
                "{} ({} total)",
                translate(Lang::English, "GUIDs used"),
                used_total
            )),
            guids_label_de: leak(format!(
                "{} ({} total)",
                translate(Lang::German, "GUIDs used"),
                used_total
            )),
            install_checked: request.install.auto_install,
            model_checked: request.install.initial_model_checked(),
            model_enabled: request.install.auto_install
                && editor_supports_model_install(request.export.editor),
            save_enabled: current_state_valid(request, &plan.default_mod_name),
        };
        let specs: &'static [ControlSpec] =
            Box::leak(build_f14_specs(&bindings).into_boxed_slice());
        let window = WindowSpec {
            title: "",
            width,
            height: WINDOW_HEIGHT,
            style: 0x8000_0000,       // $WS_POPUP (53103)
            exstyle: 0x0008_0000,     // $WS_EX_LAYERED (53103)
            color_key: 0x00FF_00FF,   // 16711935 (53113)
            background: 0x00DA_CF_A7, // $C_BACKCOLOR (53111)
            function: FORM_FUNCTION,
            source_line: 53103,
        };
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: None,
                owner: Some(parent),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: Some(((1600 - width) / 2, (692 - WINDOW_HEIGHT) / 2)),
            },
        )?;
        // Bind runtime states (checkboxes are also in the specs; set them
        // explicitly so the native form is authoritative).
        form.set_checked("$CBSAVE_SAVEINSTALL", bindings.install_checked);
        form.set_checked("$CBSAVE_SAVEINSTALLMODELS", bindings.model_checked);
        form.set_enabled_var("$CBSAVE_SAVEINSTALLMODELS", bindings.model_enabled);
        form.set_enabled_var("$BTSAVE_SAVE", bindings.save_enabled);
        if !duplicate_mods.is_empty() {
            form.listview_enable_checkboxes("$G_DBLLIST");
            form.listview_set_column_width("$G_DBLLIST", 0, 188); // 53126
            for folder in duplicate_mods {
                let row = form.listview_count("$G_DBLLIST");
                form.listview_add_row("$G_DBLLIST", std::slice::from_ref(folder));
                // `GUICtrlSetBkColor($NEWITEM, $COL_SHADE)` (53129).
                form.listview_set_row_color("$G_DBLLIST", row, COL_SHADE);
                form.listview_set_checked("$G_DBLLIST", row, true); // 53130
            }
        }
        Ok(form)
    }

    /// Preflight plan computed at dialog open.
    pub fn plan(&self) -> &ExportPlan {
        &self.plan
    }

    /// Duplicate folders currently listed in `$G_DBLLIST`.
    pub fn duplicate_mods(&self) -> &[String] {
        &self.duplicate_mods
    }

    /// Folders deleted through `$BTDELETEDBL` in this session.
    pub fn removed_duplicates(&self) -> &[String] {
        &self.removed_duplicates
    }

    /// Current validation error of the mod name, if any.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Notices produced by the dialog (drain with [`Self::take_notices`]).
    pub fn notices(&self) -> &[CreateModNotice] {
        &self.notices
    }

    /// Remove and return all pending notices.
    pub fn take_notices(&mut self) -> Vec<CreateModNotice> {
        std::mem::take(&mut self.notices)
    }

    fn push_notice(&mut self, level: NoticeLevel, text: impl Into<String>) {
        self.notices.push(CreateModNotice {
            level,
            text: text.into(),
        });
    }

    /// Overwrite confirmation callback (`ASKOVERWRITE`, 61276–61289). Without
    /// a callback an existing folder is never overwritten (safe default: the
    /// dialog closes with no result, like answering "No").
    pub fn set_overwrite_confirm<F>(&mut self, confirm: F)
    where
        F: FnMut(&str, Lang) -> bool + 'static,
    {
        self.overwrite_confirm = Some(Box::new(confirm));
    }

    /// How `FIXMODEL` asks for the size of a model that does not say it.
    pub fn set_size_question<F>(&mut self, question: F)
    where
        F: FnMut() -> Option<ModelDimensions> + 'static,
    {
        self.size_question = Some(Box::new(question));
    }

    /// The cleaned mod name of `$IMODNAME_SAVE`.
    pub fn validate_current(&self) -> Result<String, String> {
        let raw = self.form.text("$IMODNAME_SAVE");
        validate_mod_name_input(&raw, self.request.export.layout.sorter())
            .map_err(|error| format!("{}: {error}", translate(self.lang, "Illegal name")))
    }

    /// "Save" needs a usable name. Returns whether it is enabled.
    pub fn refresh_save_enabled(&mut self) -> bool {
        let result = self.validate_current();
        let valid = result.is_ok();
        self.last_error = result.err();
        self.form.set_enabled_var("$BTSAVE_SAVE", valid);
        valid
    }

    /// Model checkbox rule (53224–53228): enabled iff Install is checked and
    /// the editor is Farm/Factory/Vehicle/Public.
    fn refresh_model_enabled(&self) {
        let checked = self.form.is_checked("$CBSAVE_SAVEINSTALL");
        let enabled = checked && editor_supports_model_install(self.request.export.editor);
        self.form
            .set_enabled_var("$CBSAVE_SAVEINSTALLMODELS", enabled);
    }

    fn cancel(&mut self) {
        self.hide_info_overlay();
        self.cancelled = true;
        self.done = true;
        self.result = None;
    }

    /// Live native F17 `SHOWINFOMSG` overlay, when open.
    pub fn info_overlay(&self) -> Option<&InfoMsg> {
        self.info_overlay.as_ref()
    }

    /// Mutable access to the live overlay (e.g. [`InfoMsg::tick_at`] /
    /// [`InfoMsg::handle_event`] from a non-blocking message loop).
    pub fn info_overlay_mut(&mut self) -> Option<&mut InfoMsg> {
        self.info_overlay.as_mut()
    }

    /// Take ownership of the live overlay (dropping it destroys the window).
    pub fn take_info_overlay(&mut self) -> Option<InfoMsg> {
        self.info_overlay.take()
    }

    /// `HIDEINFOMSG` (55398–55404): close and destroy the current overlay.
    pub fn hide_info_overlay(&mut self) {
        if let Some(mut overlay) = self.info_overlay.take() {
            overlay.close();
        }
    }

    /// `SHOWINFOMSG` calls attempted by this dialog, in order (test/evidence
    /// seam; includes the `"Saving..."` toast that is replaced/hidden before
    /// a save finishes).
    pub fn overlay_history(&self) -> &[InfoOverlayRecord] {
        &self.overlay_history
    }

    /// `SHOWINFOMSG($HEADER = "", $TEXT, $CLOSE, $COLOR, $FORGET)` (55416–55522)
    /// through [`crate::infomsg_ui::show_info_msg`]: replaces the previous
    /// overlay (`55417`), translates `text_key` for the current language and
    /// stores the live F17 window.
    fn show_info_overlay(&mut self, text_key: &str, close_ms: u32, color: u32, forget: bool) {
        self.hide_info_overlay();
        let text = translate(self.lang, text_key);
        let parent = live_window(self.parent).or_else(|| live_window(self.form.hwnd));
        let options = InfoMsgOptions {
            text: text.clone(),
            close_ms,
            color,
            forget,
            parent,
            ..InfoMsgOptions::default()
        };
        let result = crate::infomsg_ui::show_info_msg(&options, &self.resources);
        let mut record = InfoOverlayRecord {
            text,
            close_ms,
            color,
            forget,
            shown: false,
            hwnd: None,
        };
        match result {
            Ok(overlay) => {
                record.shown = overlay.is_some();
                record.hwnd = overlay.as_ref().map(InfoMsg::hwnd);
                self.info_overlay = overlay;
            }
            Err(error) => {
                self.push_notice(
                    NoticeLevel::Warning,
                    format!("SHOWINFOMSG {text_key:?} overlay failed: {error}"),
                );
            }
        }
        self.overlay_history.push(record);
    }

    fn handle_key(&mut self, vk: u32) -> bool {
        match vk {
            // 53210-53213: Enter leaves the window like Esc.
            VK_ESCAPE | VK_RETURN => {
                self.cancel();
                true
            }
            _ => false,
        }
    }

    fn handle_command(&mut self, id: u32, code: u16) -> bool {
        let Some(var) = self.form.var_by_control_id(id) else {
            return false;
        };
        match var {
            "$BTSAVE_SAVE" if code == BN_CLICKED => self.try_save(),
            "$BTCANCEL_SAVE" if code == BN_CLICKED => {
                self.cancel();
                true
            }
            "$BTHELPSAVE" if code == BN_CLICKED => {
                self.open_help();
                false
            }
            "$BTDELETEDBL" if code == BN_CLICKED => {
                self.delete_checked_duplicates();
                false
            }
            "$CBSAVE_SAVEINSTALL" if code == BN_CLICKED => {
                self.refresh_model_enabled();
                false
            }
            "$IMODNAME_SAVE" if code == EN_CHANGE || code == BN_CLICKED => {
                self.refresh_save_enabled();
                false
            }
            _ => false,
        }
    }

    /// Feed one native event to the dialog. Returns `true` when the dialog is
    /// finished (`done`; inspect `result` and `cancelled`).
    ///
    /// Events belonging to the native F49 help panel (`#savemod`) are routed
    /// through [`crate::html_ui::dispatch_info_box`] first, so Home / Content /
    /// Back / Forward / topics / Hide/Close (`$IDBUTTON_EXIT`, window close),
    /// Website and Esc-while-visible work; an open F17 `SHOWINFOMSG` overlay
    /// receives its own close/OK/Esc/right-click events next.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if let Some(overlay) = self.info_overlay.as_mut() {
            let closed = overlay.handle_event(event);
            if closed {
                self.info_overlay = None;
            }
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == hwnd => {
                if !self.done {
                    self.cancel();
                }
                true
            }
            UiEvent::Key { vk, .. } => self.handle_key(vk),
            UiEvent::Command { window, id, code } if window == hwnd => {
                self.handle_command(id, code)
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                // $G_DBLLIST item changes do not change any state in F14;
                // `$BTDELETEDBL` stays enabled like the source.
                let _ = (id, code);
                false
            }
            _ => false,
        }
    }

    /// Save handler (`$BTSAVE_SAVE`, 53229–53244 + 53247–53282).
    fn try_save(&mut self) -> bool {
        let cleaned = match self.validate_current() {
            Ok(name) => name,
            Err(error) => {
                self.last_error = Some(error.clone());
                self.refresh_save_enabled();
                self.push_notice(NoticeLevel::Error, error);
                return false;
            }
        };
        let install_checked = self.form.is_checked("$CBSAVE_SAVEINSTALL");
        let model_checked = self.form.is_checked("$CBSAVE_SAVEINSTALLMODELS");
        let install_flag = if install_checked {
            if model_checked { 2 } else { 1 }
        } else {
            0
        };
        let mut export = self.request.export.clone();
        export.mod_name = Some(cleaned.clone());
        if matches!(export.editor, LegacyEditor::Product | LegacyEditor::Item) {
            // 53277: FIXMODEL is skipped for Product and Item.
            export.model = None;
        } else if let Some(model) = export.model.as_mut() {
            // $GINSTALLFLAG = 2 copies the model graphics folder (53300).
            model.copy_graphics_folder = install_flag == 2;
        }
        let install_target = if install_checked {
            self.request.install.mods_dir.clone()
        } else {
            None
        };
        export.install = InstallOptions {
            target: install_target,
            backup_existing: self.request.install.backup_existing,
            dry_run: false,
        };
        export.overwrite = OverwritePolicy::Fail;
        let plan = match plan_export(&export) {
            Ok(plan) => plan,
            Err(error) => {
                let message = format!("Export MOD failed: {error}");
                self.last_error = Some(message.clone());
                self.refresh_save_enabled();
                self.push_notice(NoticeLevel::Error, message);
                return false;
            }
        };
        // 53241: the window goes away before the questions.
        self.form.hide();
        let overwrite = if plan.exists {
            let accepted = match self.overwrite_confirm.as_mut() {
                Some(confirm) => confirm(&plan.folder_name, self.lang),
                None => false,
            };
            if !accepted {
                // ASKOVERWRITE "No": CREATEMOD returns "" (53254–53257).
                self.cancel();
                return true;
            }
            true
        } else {
            false
        };
        export.overwrite = if overwrite {
            OverwritePolicy::Replace
        } else {
            OverwritePolicy::Fail
        };
        // 53258–53260: "Saving..." (headerless, COL_BLUE, $FORGET = 1) stays up
        // while the mod is written and through AUTOINSTALL; the result overlay
        // replaces it (54400/54404) or HIDEINFOMSG closes it (no install).
        // 53258: also shown for a new mod.
        status(&translate(self.lang, "Cleaning..."), 0);
        if let Some(model) = export.model.as_mut()
            && export.editor != LegacyEditor::Vehicle
            && model_needs_size(&export.layout, &model.model_path)
        {
            // FIXMODEL: the model does not say how big it is.
            if let Some(size) = self.size_question.as_mut().and_then(|ask| ask()) {
                model.dimensions = size;
            }
        }
        self.show_info_overlay("Saving...", 0, COL_BLUE, true);
        status(&translate(self.lang, "Saving..."), 0);
        match perform_export(
            &self.request,
            &export,
            &cleaned,
            install_checked,
            model_checked,
            install_flag,
        ) {
            Ok(result) => {
                if install_checked {
                    if result.install_error.is_none() && result.installed.is_some() {
                        // AUTOINSTALL 54398–54401.
                        status(&translate(self.lang, "MOD installed."), 2000);
                        self.show_info_overlay("MOD installed.", 1000, COL_BLUE, false);
                    } else {
                        // AUTOINSTALL 54402–54404.
                        status(&translate(self.lang, "MOD NOT installed."), 2000);
                        self.show_info_overlay("Error installing MOD!", 1600, COL_RED, false);
                    }
                } else {
                    // GINSTALLFLAG = 0: AUTOINSTALL does nothing, caller calls
                    // HIDEINFOMSG (53727 / 54361 / ...).
                    self.hide_info_overlay();
                }
                self.result = Some(result);
                self.cancelled = false;
                self.done = true;
                self.last_error = None;
                true
            }
            Err(error) => {
                // CREATEMOD returns "" and the caller hides the overlay
                // (53702 / 54338 / ...); the port keeps the dialog open.
                self.hide_info_overlay();
                self.form.show();
                status(&translate(self.lang, "Error!"), 2000);
                let message = format!("Export MOD failed: {error}");
                self.last_error = Some(message.clone());
                self.refresh_save_enabled();
                self.push_notice(NoticeLevel::Error, message);
                false
            }
        }
    }

    /// `$BTHELPSAVE` (53216–53217): `INFOBOX("#savemod")` opens the bundled
    /// HTML help in the in-process native F49 `HtmlPanel`; missing help
    /// produces an honest notice (no external browser is launched).
    fn open_help(&mut self) {
        crate::help::show("#savemod", self.lang, &self.resources);
    }

    /// `$BTDELETEDBL` (53187–53208): delete the ticked mods from `new_mods`,
    /// the game's mods and `EditorFiles`.
    fn delete_checked_duplicates(&mut self) {
        let count = self.form.listview_count("$G_DBLLIST");
        let mut checked: Vec<(usize, String)> = Vec::new();
        for row in 0..count {
            if self.form.listview_is_checked("$G_DBLLIST", row) {
                let name = self.form.listview_cell("$G_DBLLIST", row, 0);
                if !name.is_empty() {
                    checked.push((row, name));
                }
            }
        }
        if checked.is_empty() {
            return;
        }
        for (row, _) in checked.iter().rev() {
            self.form.listview_delete_row("$G_DBLLIST", *row);
        }
        let target_root = self.request.export.layout.new_mods_dir.clone();
        let editor_files = self.request.export.layout.editor_files();
        for (_, name) in &checked {
            let Ok(safe_name) = sanitize_mod_folder_name(name) else {
                self.push_notice(
                    NoticeLevel::Warning,
                    format!("Skipped unsafe affected mod name {name:?}"),
                );
                continue;
            };
            let folder = target_root.join(&safe_name);
            let assets = folder.join(ASSETS_XML_RELATIVE_PATH);
            if let Ok(text) = fs::read_to_string(&assets)
                && let Ok(document) = ModOpsDocument::parse(&text)
            {
                for guid in document.standard_guids() {
                    if guid.is_mod_guid() {
                        let _ = mod_delete(&editor_files, None, &guid.to_string(), false);
                    }
                }
            }
            // 53199-53200: the mod and its installed copy.
            let installed = self
                .request
                .install
                .mods_dir
                .as_ref()
                .map(|mods| mods.join(&safe_name));
            for folder in [Some(folder), installed]
                .into_iter()
                .flatten()
                .filter(|folder| folder.is_dir())
            {
                if let Err(error) = fs::remove_dir_all(&folder) {
                    self.push_notice(NoticeLevel::Error, format!("{}: {error}", folder.display()));
                }
            }
            self.duplicate_mods.retain(|existing| existing != name);
            self.removed_duplicates.push(safe_name);
        }
        paint_duplicate_list_rows(&self.form);
    }

    // ---- test / evidence helpers -------------------------------------

    /// Test helper: write `text` into `$IMODNAME_SAVE` and run the same
    /// `EN_CHANGE` commit path as a real edit.
    pub fn test_edit_mod_name(&mut self, text: &str) {
        self.form.set_text("$IMODNAME_SAVE", text);
        if let Some(id) = self.form.control_id_for_var("$IMODNAME_SAVE") {
            let hwnd = self.form.hwnd as isize;
            self.handle_event(UiEvent::Command {
                window: hwnd,
                id,
                code: EN_CHANGE,
            });
        }
    }

    /// Test helper: run the `BN_CLICKED` handler of `var` without changing a
    /// checkbox state (click checkboxes with [`Self::test_toggle`]).
    pub fn test_click(&mut self, var: &str) -> bool {
        let Some(id) = self.form.control_id_for_var(var) else {
            return false;
        };
        let hwnd = self.form.hwnd as isize;
        self.handle_event(UiEvent::Command {
            window: hwnd,
            id,
            code: BN_CLICKED,
        })
    }

    /// Test helper: flip a checkbox/radio and run its `BN_CLICKED` handler.
    pub fn test_toggle(&mut self, var: &str) -> bool {
        let checked = !self.form.is_checked(var);
        self.form.set_checked(var, checked);
        self.test_click(var)
    }

    /// Test helper: run the keyboard handler for `vk`.
    pub fn test_key(&mut self, vk: u32) -> bool {
        let hwnd = self.form.hwnd as isize;
        self.handle_event(UiEvent::Key {
            vk,
            ctrl: false,
            window: hwnd,
        })
    }

    /// Test helper: invoke `$BTDELETEDBL` without a click.
    pub fn test_delete_selected(&mut self) {
        self.delete_checked_duplicates();
    }
}

// ---------------------------------------------------------------------------
// Packaging pipeline
// ---------------------------------------------------------------------------

/// Remove the `EditorFiles` entries of the mod that is replaced (`ASKOVERWRITE`
/// 61283, `MODDELETE` 44687): its GUID and how many files went.
fn forget_replaced_mod(
    editor_files: &Path,
    mod_dir: &Path,
    warnings: &mut Vec<String>,
) -> (Option<String>, usize) {
    let guid = mod_get_guid(mod_dir)
        .ok()
        .and_then(|guids| guids.into_iter().next());
    let Some(guid) = guid else {
        return (None, 0);
    };
    let removed = match mod_delete(editor_files, None, &guid, false) {
        Ok(report) => report.deleted_editor_files.len(),
        Err(error) => {
            warnings.push(format!("MODDELETE {guid}: {error}"));
            0
        }
    };
    (Some(guid), removed)
}

fn perform_export(
    request: &CreateModRequest,
    export: &ExportRequest,
    cleaned: &str,
    install_checked: bool,
    model_checked: bool,
    install_flag: u8,
) -> Result<CreateModResult, String> {
    let mut warnings = Vec::new();
    let mod_dir = target_mod_dir(&export.layout, cleaned);
    let (overwritten_guid, removed_wrappers) =
        if export.overwrite == OverwritePolicy::Replace && mod_dir.exists() {
            forget_replaced_mod(&export.layout.editor_files(), &mod_dir, &mut warnings)
        } else {
            (None, 0)
        };
    let result = build_mod(export).map_err(|error| error.to_string())?;
    warnings.extend(result.warnings);
    let mut install_error = result.install_error;
    if install_checked && export.install.target.is_none() {
        let message = "the folder of the game is not known; mod was not installed".to_owned();
        warnings.push(message.clone());
        install_error = Some(message);
    }
    Ok(CreateModResult {
        mod_name: result.mod_name,
        folder_name: result.folder_name,
        mod_dir: result.mod_dir,
        files: result.files,
        tag_type: result.plan.tag_type,
        icon_name: result.plan.icon_name,
        icon_copied: result.icon.as_ref().is_some_and(|icon| icon.copied),
        icon_mirrored: result.icon.as_ref().is_some_and(|icon| icon.mirrored),
        texts_entries: result.languages.entries_per_file,
        texts_files: result.languages.files.len(),
        install_flag,
        auto_install_models: if install_checked {
            model_checked
        } else {
            request.install.initial_model_checked()
        },
        installed: result.install,
        install_error,
        replaced_existing: result.replaced_existing,
        overwritten_guid,
        removed_wrappers,
        leftover_paths: result.leftover_paths,
        allocated_guids: result
            .rendered
            .allocated_guids
            .iter()
            .map(|guid| guid.to_string())
            .collect(),
        duplicate_guids: result.duplicate_guids,
        model: result.model,
        warnings,
    })
}

/// Pump the non-blocking `SHOWINFOMSG` overlay (`"MOD installed."`,
/// 1000 ms / `"Error installing MOD!"`, 1600 ms; AUTOINSTALL 54398–54404)
/// until its `$CLOSE` auto-hide or an explicit close event — the source
/// `Sleep($CLOSE)` inside `SHOWINFOMSG` (55496–55497). A `$FORGET` toast
/// without `$CLOSE` (`"Saving..."`) is never awaited; it is dropped like the
/// caller's `HIDEINFOMSG`. The live overlay is destroyed at the end.
fn pump_info_overlay(dialog: &mut CreateModDialog) {
    while let Some(overlay) = dialog.info_overlay_mut() {
        if overlay.close_ms.is_none() {
            // $FORGET toast (55498–55500): HIDEINFOMSG closes it, not a timer.
            break;
        }
        if overlay.tick() || overlay.is_closed() {
            break;
        }
        if !pump_messages(10) {
            break;
        }
        let events = drain_events();
        let mut closed_by_event = false;
        if let Some(overlay) = dialog.info_overlay_mut() {
            for event in events {
                if overlay.handle_event(event) {
                    closed_by_event = true;
                    break;
                }
            }
            closed_by_event = closed_by_event || overlay.is_closed();
        }
        if closed_by_event {
            break;
        }
    }
    dialog.hide_info_overlay();
}

// ---------------------------------------------------------------------------
// Blocking modal helper
// ---------------------------------------------------------------------------

/// Blocking modal `CREATEMOD` helper for editors.
///
/// Creates and shows the native F14 dialog owned by `parent`, pumps messages
/// until the dialog closes, shows every [`CreateModNotice`] with a native
/// `MessageBoxW`, asks `Mod exists. Overwrite?` with `MB_YESNO` when needed,
/// pumps the `SHOWINFOMSG` result overlay until its auto-hide
/// ([`pump_info_overlay`]) and shows a success box with notes/warnings.
/// Returns `None` on Cancel/Esc/Close/overwrite declined.
pub fn open_create_mod(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    request: &CreateModRequest,
) -> Option<CreateModResult> {
    let mut dialog = match CreateModDialog::open(parent, lang, resources, request) {
        Ok(dialog) => dialog,
        Err(error) => {
            message_box(
                parent,
                &format!("Could not open the Create MOD dialog: {error}"),
                APP_TITLE,
                MB_ICONERROR,
            );
            return None;
        }
    };
    dialog.set_overwrite_confirm(move |_folder, dialog_lang| {
        let text = translate(dialog_lang, "Mod exists. Overwrite?");
        message_box(parent, &text, APP_TITLE, MB_YES_NO_QUESTION) == IDYES
    });
    let texts = resources.clone();
    dialog.set_size_question(move || {
        let options = crate::dialogs::Get2ValOptions::default();
        let (width, height) = crate::dialogs::get2val(parent, lang, &texts, &options)?;
        let number = |text: String| text.trim().replace(',', ".").parse::<f64>().ok();
        Some(ModelDimensions {
            width: number(width)?,
            height: number(height)?,
        })
    });
    let desaturation = ModalDesaturation::on(parent, resources);
    loop {
        if !pump_messages(15) {
            dialog.cancel();
            break;
        }
        for event in drain_events() {
            if dialog.handle_event(event) {
                break;
            }
        }
        for notice in dialog.take_notices() {
            message_box(
                parent,
                &notice.text,
                APP_TITLE,
                notice.level.message_box_flags(),
            );
        }
        if dialog.done {
            break;
        }
    }
    for notice in dialog.take_notices() {
        message_box(
            parent,
            &notice.text,
            APP_TITLE,
            notice.level.message_box_flags(),
        );
    }
    pump_info_overlay(&mut dialog);
    drop(desaturation);
    if let Some(result) = &dialog.result {
        for warning in &result.warnings {
            eprintln!("warning: {warning}");
        }
    }
    let result = dialog.result.take();
    drop(dialog);
    result
}
