//! The quick files (`DEFSAVE` 72056, `DEFLOAD` 72073): how an editor was left
//! comes back when it is opened again.
//!
//! A file holds the icon in its first line and then one line per control,
//! `CLASS_INSTANCE|text|state|tip`. The rows of a list are in a file of their
//! own next to it.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::autoit::{autoit_int, read_text};
use modtool_core::files::atomic_write;
use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

use crate::program::app::{EditorKind, LaunchOptions};
use crate::program::resources::Resources;
use crate::ui::form::{ControlSpec, Kind};
use crate::ui::native::NativeForm;

const LVM_GETHEADER: u32 = 0x101F;
const HDM_GETITEMCOUNT: u32 = 0x1200;

/// `$APPTEMP`, or the `Temp` of a test's folder.
pub(crate) fn temp_folder(resources: &Resources, test_folder: Option<&Path>) -> PathBuf {
    test_folder
        .map(Path::to_path_buf)
        .unwrap_or_else(|| crate::program::paths::home(resources))
        .join("Temp")
}

/// Runs that only write a report or an export leave the files alone.
pub(crate) fn enabled(opts: &LaunchOptions, test_folder: Option<&Path>) -> bool {
    test_folder.is_some()
        || (opts.auto_close_ms.is_none()
            && !opts.exit_after_bind
            && opts.dump_report.is_none()
            && opts.auto_save.is_none()
            && !opts.no_load)
}

/// The name of an editor's files (72059); three editors have none.
fn stem(editor: EditorKind) -> Option<&'static str> {
    Some(match editor {
        EditorKind::Product => "products",
        EditorKind::Farm => "farms",
        EditorKind::Factory => "factories",
        EditorKind::Item => "items",
        EditorKind::Vehicle => "vehicles",
        EditorKind::Public => "public",
        EditorKind::Docklands | EditorKind::Research | EditorKind::WorldMap => return None,
    })
}

/// `DEFSAVE` (72056)
pub(crate) fn save(form: &NativeForm, temp: &Path, editor: EditorKind, icon: Option<&str>) {
    let Some(stem) = stem(editor) else { return };
    clear(temp, Some(editor));
    let mut lines = vec![icon.unwrap_or_default().replace('/', "\\")];
    let mut files = Vec::new();
    for control in live_controls(form) {
        let var = control.spec.instance;
        let state = match control.class {
            "ComboBox" => position(form.combo_selected(var)),
            "ComboBoxEx32" => position(form.comboex_selected(var)),
            "Button" if form.check_state(var) == 1 => "1".to_owned(),
            "SysListView32" => {
                let columns = columns(form, var);
                let rows = form.listview_count(var);
                let mut text = format!("{rows}\r\n");
                for row in 0..rows {
                    text.push_str(&form.listview_cells(var, row, columns).join("|"));
                    text.push_str("\r\n");
                }
                files.push((list_file(temp, stem, control.instance), text));
                "4".to_owned()
            }
            _ => "4".to_owned(),
        };
        // `_GUITOOLTIP_GETTEXT` asks the window instead of the tips, so the
        // last field stays empty.
        lines.push(format!("{}|{}|{state}|", control.key(), form.text(var)));
    }
    // 75151: a text with a line break or a "|" makes the original give up
    // while loading. Then nothing is worth saving.
    if lines[1..]
        .iter()
        .any(|line| line.matches('|').count() != 3 || line.contains(['\r', '\n']))
    {
        return;
    }
    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    files.push((temp.join(format!("{stem}.quick")), text));
    for (file, text) in files {
        let written = fs::create_dir_all(temp).and_then(|()| atomic_write(&file, text.as_bytes()));
        if let Err(error) = written {
            eprintln!("warning: {}: {error}", file.display());
        }
    }
}

/// `DEFLOAD` (72073): put the window back the way it was left and delete the
/// files. Gives the saved icon (`Some("")` without one), `None` when there was
/// nothing to load.
pub(crate) fn restore(form: &NativeForm, temp: &Path, editor: EditorKind) -> Option<String> {
    let stem = stem(editor)?;
    let text = read_text(&temp.join(format!("{stem}.quick"))).ok()?;
    let mut lines = text.lines();
    let icon = lines.next().unwrap_or_default().trim().to_owned();
    let mut saved = HashMap::new();
    for line in lines {
        let fields: Vec<&str> = line.split('|').collect();
        let [key, text, state, _tip] = fields[..] else {
            return None;
        };
        saved.insert(key, (text, state));
    }
    for control in live_controls(form) {
        let key = control.key();
        let Some((text, state)) = saved.get(key.as_str()) else {
            continue;
        };
        let var = control.spec.instance;
        match control.class {
            "Button" => {
                form.set_text(var, text);
                form.set_check_state(var, u8::from(*state == "1"));
            }
            "Edit" | "Static" => form.set_text(var, text),
            "SysListView32" => {
                form.listview_clear(var);
                let file = read_text(&list_file(temp, stem, control.instance)).unwrap_or_default();
                let mut lines = file.lines();
                let rows = lines.next().map_or(0, autoit_int).max(0) as usize;
                for line in lines.take(rows) {
                    let line = line.replace("].xml", "");
                    let cells: Vec<String> = line.split('|').map(str::to_owned).collect();
                    form.listview_add_row(var, &cells);
                }
            }
            "ComboBox" => match state.parse() {
                Ok(index) => form.combo_select(var, index),
                Err(_) => form.combo_clear_selection(var),
            },
            "ComboBoxEx32" => match state.parse() {
                Ok(index) => form.comboex_select(var, index),
                Err(_) => form.comboex_clear_selection(var),
            },
            _ => {}
        }
    }
    clear(temp, Some(editor));
    Some(icon)
}

/// Delete the files of one editor (`LOADOBJECT` 72113), or all of them
/// (`$BTRELOAD` 72197).
pub(crate) fn clear(temp: &Path, editor: Option<EditorKind>) {
    let stem = match editor.map(stem) {
        Some(None) => return,
        Some(Some(stem)) => stem,
        None => "",
    };
    delete_files(temp, |name| {
        name.starts_with(stem) && name.ends_with(".quick")
    });
}

/// `CLEANUP` (43318) at the start: the copies of the mods, the quick files and
/// the cache.
pub(crate) fn clean_up(home: &Path) {
    let mut folders = vec![home.join("EditorFiles")];
    while let Some(folder) = folders.pop() {
        delete_files(&folder, |name| name.ends_with("_mod].xml"));
        // A linked folder has no file type "directory" here: not followed.
        folders.extend(
            entries(&folder)
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                .map(|entry| entry.path()),
        );
    }
    delete_files(&home.join("Temp"), |name| {
        name.ends_with(".quick") || name.ends_with(".cache")
    });
}

fn entries(folder: &Path) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(folder).into_iter().flatten().flatten()
}

/// Delete the files in `folder` whose small-letter name fits.
fn delete_files(folder: &Path, fits: impl Fn(&str) -> bool) {
    for entry in entries(folder) {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if fits(&name)
            && entry.file_type().is_ok_and(|kind| kind.is_file())
            && let Err(error) = fs::remove_file(entry.path())
        {
            eprintln!("warning: {}: {error}", entry.path().display());
        }
    }
}

fn position(selected: Option<usize>) -> String {
    selected.map_or_else(|| "-1".to_owned(), |index| index.to_string())
}

/// 75117: the rows of the list with this number.
fn list_file(temp: &Path, stem: &str, instance: u32) -> PathBuf {
    temp.join(format!("{stem}_SysListView32_{instance}.quick"))
}

/// `_GUICtrlListView_GetColumnCount`
fn columns(form: &NativeForm, var: &str) -> usize {
    let Some(list) = form.hwnd_by_var(var) else {
        return 1;
    };
    // SAFETY: plain questions to a control of this window.
    let count = unsafe {
        let header = SendMessageW(list, LVM_GETHEADER, 0, 0);
        SendMessageW(header as _, HDM_GETITEMCOUNT, 0, 0)
    };
    count.max(1) as usize
}

/// A control with its class and its number within the class.
struct LiveControl {
    spec: ControlSpec,
    class: &'static str,
    instance: u32,
}

impl LiveControl {
    fn key(&self) -> String {
        format!("{}_{}", self.class, self.instance)
    }
}

/// `_WINCONTROLS_COMMON` (75076): the controls of the window by class, the
/// classes in the order they first appear.
fn live_controls(form: &NativeForm) -> Vec<LiveControl> {
    let mut classes: Vec<(&'static str, Vec<ControlSpec>)> = Vec::new();
    for (spec, window) in form.specs.iter().zip(&form.controls) {
        let class = class_name(spec.kind);
        if window.is_none() || class.is_empty() {
            continue;
        }
        match classes.iter_mut().find(|(name, _)| *name == class) {
            Some((_, specs)) => specs.push(*spec),
            None => classes.push((class, vec![*spec])),
        }
    }
    classes
        .into_iter()
        .flat_map(|(class, specs)| {
            (1..).zip(specs).map(move |(instance, spec)| LiveControl {
                spec,
                class,
                instance,
            })
        })
        .collect()
}

fn class_name(kind: Kind) -> &'static str {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::product::{PRODUCT_CONTROLS, PRODUCT_WINDOW};
    use crate::ui::form::Lang;
    use crate::ui::native::CreateOptions;

    const LIST: &str = "$LPRODUCTLISTS";

    fn window() -> NativeForm {
        let resources = Resources::discover(None, None, None, None, None);
        let options = CreateOptions {
            hidden: true,
            ..CreateOptions::default()
        };
        NativeForm::create(
            &PRODUCT_WINDOW,
            PRODUCT_CONTROLS,
            &[],
            &resources,
            Lang::English,
            options,
        )
        .expect("window")
    }

    fn files(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = entries(folder)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_window_comes_back_the_way_it_was_left() {
        let folder = tempfile::tempdir().unwrap();
        let form = window();
        form.set_text("$INAME", "Käse");
        form.set_check_state("$CMODERATE", 1);
        let row = ["Food", "120035", "3"].map(str::to_owned);
        form.listview_add_row(LIST, &row);
        save(&form, folder.path(), EditorKind::Product, Some("a/b.png"));
        assert_eq!(
            files(folder.path()),
            [
                "products.quick",
                "products_SysListView32_1.quick",
                "products_SysListView32_2.quick"
            ]
        );

        let other = window();
        other.listview_add_row(LIST, &["Old", "1", ""].map(str::to_owned));
        // Another editor has its own files.
        assert_eq!(restore(&other, folder.path(), EditorKind::Farm), None);
        let icon = restore(&other, folder.path(), EditorKind::Product);
        assert_eq!(icon.as_deref(), Some("a\\b.png"));
        assert_eq!(other.text("$INAME"), "Käse");
        assert!(other.is_checked("$CMODERATE"));
        assert_eq!(other.listview_count(LIST), 1);
        assert_eq!(other.listview_cells(LIST, 0, 3), row);
        assert!(files(folder.path()).is_empty());
        assert_eq!(restore(&other, folder.path(), EditorKind::Product), None);
    }

    /// 75151: such a file is not loaded.
    #[test]
    fn a_text_with_a_separator_is_not_kept() {
        let folder = tempfile::tempdir().unwrap();
        let form = window();
        form.set_text("$INAME", "a|b");
        save(&form, folder.path(), EditorKind::Product, None);
        assert!(files(folder.path()).is_empty());
    }

    #[test]
    fn the_start_deletes_mod_copies_and_cache_only() {
        let home = tempfile::tempdir().unwrap();
        let path = |name: &str| home.path().join(name);
        for folder in ["EditorFiles/_tFarmsAll/deep", "Temp/export"] {
            fs::create_dir_all(path(folder)).unwrap();
        }
        let kept = [
            "EditorFiles/_tFarmsAll/[1].xml",
            "Temp/export/a.cache",
            "Temp/x.ini",
        ];
        let gone = [
            "EditorFiles/[2_MOD].xml",
            "EditorFiles/_tFarmsAll/deep/[3_mod].XML",
            "Temp/farms.quick",
            "Temp/guids.cache",
        ];
        for name in kept.iter().chain(&gone) {
            fs::write(path(name), "").unwrap();
        }
        clean_up(home.path());
        assert!(kept.iter().all(|name| path(name).exists()));
        assert!(!gone.iter().any(|name| path(name).exists()));
    }

    #[test]
    fn one_editor_or_all_are_cleared() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["items.quick", "items_SysListView32_2.quick", "farms.quick"] {
            fs::write(folder.path().join(name), "").unwrap();
        }
        clear(folder.path(), Some(EditorKind::Research));
        clear(folder.path(), Some(EditorKind::Item));
        assert_eq!(files(folder.path()), ["farms.quick"]);
        clear(folder.path(), None);
        assert!(files(folder.path()).is_empty());
    }
}
