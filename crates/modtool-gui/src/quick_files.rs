//! The quick files (`DEFSAVE` 72056, `DEFLOAD` 72073): how an editor was left
//! comes back when it is opened again.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::app::EditorKind;
use crate::form::Kind;
use crate::native::NativeForm;
use crate::quicksave::{
    self, ApplyQuickReport, QuickSave, QuickSaveKind, QuickSaveReport, QuickSaveWorkspace,
};
use crate::resources::Resources;

/// Writable quicksave workspace root (`<settings_app_root>/quicksave`, where
/// `QuickSaveWorkspace` writes `Temp/<editor>.quick`). Never the shipped tree.
pub(crate) fn quick_workspace(
    resources: &Resources,
    root_override: Option<&Path>,
) -> QuickSaveWorkspace {
    QuickSaveWorkspace::new(
        root_override
            .map(Path::to_path_buf)
            .unwrap_or_else(|| crate::paths::home(resources)),
    )
}

/// Map a main editor kind to its `DEFSAVE`/`DEFLOAD` quick-save family.
pub(crate) fn quick_kind_for_editor(kind: EditorKind) -> Option<QuickSaveKind> {
    match kind {
        EditorKind::Product => Some(QuickSaveKind::Product),
        EditorKind::Farm => Some(QuickSaveKind::Farm),
        EditorKind::Factory => Some(QuickSaveKind::Factory),
        EditorKind::Item => Some(QuickSaveKind::Item),
        EditorKind::Vehicle => Some(QuickSaveKind::Vehicle),
        EditorKind::Public => Some(QuickSaveKind::Public),
        EditorKind::Docklands | EditorKind::Research | EditorKind::WorldMap => None,
    }
}

/// `DEFSAVE` with the `quicksave` `QuickControl` tip validation: AutoIt
/// tooltips may contain line breaks (e.g. Public build-menu button tips
/// `name\r\ntemplate\r\nguid`, Item resident-bonus tips), while
/// `QuickControl::validate` rejects CR/LF in the serialized tip field. Save
/// with those tips temporarily flattened to single lines, then restore the
/// live tooltip text (`_WINCONTROLS_LOAD` ignores saved tips anyway).
pub(crate) fn save_form_quick_compat(
    form: &NativeForm,
    workspace: &QuickSaveWorkspace,
    kind: QuickSaveKind,
    current_icon: impl Into<String>,
) -> Result<QuickSaveReport, String> {
    let mut restored: Vec<(&'static str, String)> = Vec::new();
    for spec in form.specs {
        if spec.var.is_empty() {
            continue;
        }
        let Some(tip) = form.tip_text(spec.var) else {
            continue;
        };
        if tip.contains('\r') || tip.contains('\n') {
            let one_line = tip.replace("\r\n", " ").replace(['\r', '\n'], " ");
            form.update_tip(spec.var, &one_line);
            restored.push((spec.var, tip));
        }
    }
    let result = quicksave::save_form_quick(form, workspace, kind, current_icon);
    for (var, tip) in restored {
        form.update_tip(var, &tip);
    }
    result
}

/// `FileDelete($APPTEMP & "<editor>*.quick")` (`LOADOBJECT`, 72113–72163):
/// delete the main quick file and ListView sidecars of one editor family.
pub(crate) fn clear_quick_kind(
    workspace: &QuickSaveWorkspace,
    kind: QuickSaveKind,
) -> Result<usize, String> {
    let temp_dir = workspace.temp_dir();
    let metadata = match fs::symlink_metadata(&temp_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(format!("cannot read {}: {error}", temp_dir.display())),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Ok(0);
    }
    let stem = kind.file_stem().to_ascii_lowercase();
    let mut entries: Vec<PathBuf> = fs::read_dir(&temp_dir)
        .map_err(|error| format!("cannot list {}: {error}", temp_dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    let mut removed = 0usize;
    for path in entries {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if !lower.starts_with(&stem) || !lower.ends_with(".quick") {
            continue;
        }
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            continue;
        }
        fs::remove_file(&path)
            .map_err(|error| format!("cannot remove {}: {error}", path.display()))?;
        removed += 1;
    }
    Ok(removed)
}

/// `DEFLOAD` (72073): put the window back the way it was left. Used by the
/// editors that read the window into their model afterwards. `LOADOBJECT`
/// (72113) deletes the file before another object is opened.
pub(crate) fn restore_quick(
    form: &NativeForm,
    workspace: &QuickSaveWorkspace,
    kind: QuickSaveKind,
) -> Option<ApplyQuickReport> {
    match quicksave::consume_quick(workspace, kind) {
        Ok(save) => save.map(|save| quicksave::apply_quick_state(form, &save)),
        Err(error) => {
            eprintln!("warning: DEFLOAD: {error}");
            None
        }
    }
}

/// Startup `DEFLOAD()` (72073–72089) into a freshly bound editor form:
/// consume `Temp/<editor>.quick` and apply it with `apply_quick_state`.
/// A quick file whose saved `$IGUID` belongs to another object is consumed and
/// discarded (same effect as `LOADOBJECT` clearing stale quick files). Missing
/// quick files return `Ok(None)`.
pub(crate) fn load_startup_quick(
    form: &NativeForm,
    workspace: &QuickSaveWorkspace,
    kind: QuickSaveKind,
) -> Result<Option<ApplyQuickReport>, String> {
    let Some(save) = quicksave::consume_quick(workspace, kind)? else {
        return Ok(None);
    };
    if let Some((saved_guid, live_guid)) = quick_saved_guid(form, &save)
        && !saved_guid.is_empty()
        && !live_guid.is_empty()
        && saved_guid != live_guid
        // A clone that is not saved yet goes on with its source object.
        && !(matches!(kind, QuickSaveKind::Vehicle | QuickSaveKind::Item)
            && crate::vehicle::is_mod_guid(&saved_guid))
    {
        return Ok(None);
    }
    Ok(Some(quicksave::apply_quick_state(form, &save)))
}

/// The `$IGUID` value saved in a quick-save file, matched through the live
/// form's `$IGUID` control key.
fn quick_saved_guid(form: &NativeForm, save: &QuickSave) -> Option<(String, String)> {
    let (class_name, instance, address) = quick_key_for_var(form, "$IGUID")?;
    let saved = save
        .controls
        .iter()
        .find(|control| control.class_name == class_name && control.instance == instance)?
        .text
        .trim()
        .to_owned();
    let live = form.text(address).trim().to_owned();
    Some((saved, live))
}

/// `(class_name, 1-based class instance, spec instance address)` of `var` in
/// the live form's quick-save enumeration order. Inputs/statics are preferred
/// when a variable names both a hidden input and a button (`$IGUID`).
fn quick_key_for_var(form: &NativeForm, var: &str) -> Option<(&'static str, u32, &'static str)> {
    let mut counts: HashMap<&'static str, u32> = HashMap::new();
    let mut fallback = None;
    for (index, spec) in form.specs.iter().enumerate() {
        if form.controls.get(index).copied().flatten().is_none() {
            continue;
        }
        let class_name = quick_class_for_kind(spec.kind);
        if class_name.is_empty() {
            continue;
        }
        let count = counts.entry(class_name).or_insert(0);
        *count += 1;
        if spec.var == var {
            let key = (class_name, *count, spec.instance);
            if matches!(spec.kind, Kind::Input | Kind::Edit | Kind::Label) {
                return Some(key);
            }
            if fallback.is_none() {
                fallback = Some(key);
            }
        }
    }
    fallback
}

/// Quick-save control class name (`_WINCONTROLS_COMMON` adapter order).
fn quick_class_for_kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Label | Kind::Pic => "Static",
        Kind::Button | Kind::Checkbox | Kind::Radio | Kind::Group => "Button",
        Kind::Input | Kind::Edit => "Edit",
        Kind::Combo => "ComboBox",
        Kind::ComboBoxEx => "ComboBoxEx32",
        Kind::ListView => "SysListView32",
        Kind::Tab => "SysTabControl32",
        Kind::Updown => "msctls_updown32",
        Kind::TabItem | Kind::Dummy => "",
    }
}
