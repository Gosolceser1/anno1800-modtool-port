//! Shared helpers for the editor `QUICKLOAD` / `QUICKCHOICE` / `QUICKDICT`
//! picker call sites.
//!
//! Many AutoIt pickers open `QUICKLOAD` with a list-cache filter such as
//! `"#_pProducts"`, `"_lWorkforce"`, `"#_lModels"`, `"_tFarmsAll;_tFactoriesAll"`
//! or `"#_lEffects"` (AutoIt `QUICKLOAD` / `QLGETFILEFILTER` 45828–45846) and
//! return the chosen asset GUID. The shipped `EditorFiles` tree holds those
//! lists as `<folder>/xml.list` files (or loose `<GUID> [Name].xml` files when
//! `xml.list` is absent, matching `_FILELISTTOARRAY`).
//!
//! This module provides:
//! * [`list_cache_entries_in`] / [`list_cache_entries`] — read one list cache
//!   folder into [`PickerEntry`] rows (GUID + display name).
//! * [`filter_folders`] — expand a QuickLoad filter string (`"#prefix"` or
//!   explicit `;`-separated folder names) into the matching `EditorFiles`
//!   folders, mirroring `QuickLoad::expand_filter` in `quickload.rs`.
//! * [`list_filter_entries`] — gather and de-duplicate every entry of a
//!   filter.
//! * [`pick_entries`] / [`pick_from_filter`] / [`pick_guids`] — blocking
//!   modal pickers built on the ported `QUICKFROMDICT` (F07) dialog
//!   (`pickers::quick_from_dict`), which displays `TEXTFORID` names + the GUID
//!   column and returns the selected entry value (the GUID).
//!
//! These helpers are deliberately read-only: they only read the shipped
//! `EditorFiles` caches (or caller-supplied list files) and write nothing.

use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;

use modtool_features::editors_objects::{ObjectPercent, ObjectReplace};

use crate::form::Lang;
use crate::pickers::{
    ObjectPercentOptions, ObjectPickerFn, ObjectReplaceOptions, QuickFromDictOptions,
    get_object_percent, get_object_replace, quick_from_dict,
};
use crate::product::parse_list_file_name;
use crate::resources::Resources;
use crate::texts::GameTexts;

/// One row offered by a picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerEntry {
    /// Asset GUID (or dictionary key) returned when selected.
    pub guid: String,
    /// Display name (`TEXTFORID($guid)` when available, else the fallback).
    pub name: String,
    /// Name embedded in the cache file (`GUID [Name].xml`), or the GUID.
    pub fallback: String,
}

impl PickerEntry {
    /// Build an entry from a raw choice string (GUID or key).
    pub fn from_guid(guid: impl Into<String>) -> Self {
        let guid = guid.into();
        Self {
            name: guid.clone(),
            fallback: guid.clone(),
            guid,
        }
    }
}

/// Resolve `folder` inside `editor_files` case-insensitively (Windows is
/// usually case-insensitive, but shipped folders mix `_tFarmFieldsAll` /
/// `_tFarmfieldsAll` spellings).
pub fn resolve_folder(editor_files: &Path, folder: &str) -> Option<PathBuf> {
    let direct = editor_files.join(folder);
    if direct.is_dir() {
        return Some(direct);
    }
    let entries = fs::read_dir(editor_files).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.eq_ignore_ascii_case(folder) {
            return Some(path);
        }
    }
    None
}

/// Decode a shipped cache/list file. The recovered `EditorFiles/*/xml.list`
/// files are legacy code-page text: for example `_lPopulation/xml.list`
/// contains a CP1252 `Ä` (`Älteste`), which strict UTF-8 rejects. UTF-16
/// BOMs (LE/BE) and UTF-8 are decoded directly; otherwise fall back to
/// CP1252 so the display-name fallback stays readable and the GUID lines are
/// never lost.
fn decode_cache_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.trim_start_matches('\u{feff}').to_owned();
    }
    bytes
        .iter()
        .map(|&byte| match byte {
            0x80 => '\u{20AC}',
            0x82 => '\u{201A}',
            0x83 => '\u{0192}',
            0x84 => '\u{201E}',
            0x85 => '\u{2026}',
            0x86 => '\u{2020}',
            0x87 => '\u{2021}',
            0x88 => '\u{02C6}',
            0x89 => '\u{2030}',
            0x8A => '\u{0160}',
            0x8B => '\u{2039}',
            0x8C => '\u{0152}',
            0x8E => '\u{017D}',
            0x91 => '\u{2018}',
            0x92 => '\u{2019}',
            0x93 => '\u{201C}',
            0x94 => '\u{201D}',
            0x95 => '\u{2022}',
            0x96 => '\u{2013}',
            0x97 => '\u{2014}',
            0x98 => '\u{02DC}',
            0x99 => '\u{2122}',
            0x9A => '\u{0161}',
            0x9B => '\u{203A}',
            0x9C => '\u{0153}',
            0x9E => '\u{017E}',
            0x9F => '\u{0178}',
            other => other as char,
        })
        .collect()
}

/// Parse one list-cache folder (`xml.list`, falling back to a directory
/// listing of `*.xml` files) into entries in file order, de-duplicated by
/// GUID.
pub fn list_cache_entries_in(editor_files: &Path, folder: &str) -> Vec<PickerEntry> {
    let Some(dir) = resolve_folder(editor_files, folder) else {
        return Vec::new();
    };
    let mut lines: Vec<String> = Vec::new();
    let list_path = dir.join("xml.list");
    if let Ok(bytes) = fs::read(&list_path) {
        let contents = decode_cache_bytes(&bytes);
        for line in contents.lines() {
            let line = line.trim().trim_start_matches('\u{feff}').trim();
            if !line.is_empty() {
                lines.push(line.to_owned());
            }
        }
    }
    if lines.is_empty() {
        // `_FILELISTTOARRAY($folder, "*.xml")` fallback.
        if let Ok(entries) = fs::read_dir(&dir) {
            let mut names: Vec<String> = entries
                .flatten()
                .filter_map(|entry| {
                    let path = entry.path();
                    if path.is_file() {
                        entry.file_name().to_str().map(str::to_owned)
                    } else {
                        None
                    }
                })
                .filter(|name| name.to_ascii_lowercase().ends_with(".xml"))
                .collect();
            names.sort();
            lines.extend(names);
        }
    }
    let mut out: Vec<PickerEntry> = Vec::new();
    for line in lines {
        let Some((guid, fallback)) = parse_list_file_name(&line) else {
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

/// [`list_cache_entries_in`] using the resources' discovered `EditorFiles`
/// directory.
pub fn list_cache_entries(resources: &Resources, folder: &str) -> Vec<PickerEntry> {
    let Some(editor_files) = resources.editor_files.as_deref() else {
        return Vec::new();
    };
    list_cache_entries_in(editor_files, folder)
}

/// Expand a QuickLoad filter string into `EditorFiles` folder names.
///
/// Mirrors `QuickLoad::expand_filter`: `#prefix` selects every folder whose
/// name starts with `prefix` (case-insensitive) and does not end in `All`
/// (sorted); bare names are used verbatim. Empty input or missing
/// `EditorFiles` yields no folders.
pub fn filter_folders(resources: &Resources, filter: &str) -> Vec<String> {
    let Some(editor_files) = resources.editor_files.as_deref() else {
        return Vec::new();
    };
    let mut folders: Vec<String> = Vec::new();
    for part in filter.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some(prefix) = part.strip_prefix('#') {
            let mut dirs: Vec<String> = fs::read_dir(editor_files)
                .map(|entries| {
                    entries
                        .flatten()
                        .filter(|entry| entry.path().is_dir())
                        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
                        .filter(|name| {
                            name.to_ascii_lowercase()
                                .starts_with(&prefix.to_ascii_lowercase())
                                && !name.to_ascii_lowercase().ends_with("all")
                        })
                        .collect()
                })
                .unwrap_or_default();
            dirs.sort();
            folders.extend(dirs);
        } else {
            folders.push(part.to_owned());
        }
    }
    let mut seen: Vec<String> = Vec::new();
    folders.retain(|folder| {
        let key = folder.to_ascii_lowercase();
        if seen.contains(&key) {
            false
        } else {
            seen.push(key);
            true
        }
    });
    folders
}

/// The workforce of all population groups (`FOLDERTOARRAY` 57722).
pub(crate) fn workforce(resources: &Resources) -> Vec<String> {
    list_cache_entries(resources, "_lWorkforce")
        .into_iter()
        .map(|entry| entry.guid)
        .collect()
}

/// Gather every entry matched by a QuickLoad filter (e.g. `"#_pProducts"`,
/// `"_lWorkforce"`, `"_tFarmsAll;_tFactoriesAll"`), de-duplicated by GUID in
/// first-seen order.
pub fn list_filter_entries(resources: &Resources, filter: &str) -> Vec<PickerEntry> {
    let mut out: Vec<PickerEntry> = Vec::new();
    for folder in filter_folders(resources, filter) {
        for entry in list_cache_entries(resources, &folder) {
            if !out.iter().any(|existing| existing.guid == entry.guid) {
                out.push(entry);
            }
        }
    }
    out
}

/// Fill each entry's display name from `TEXTFORID` (`texts.text_for_id`),
/// keeping the cache-file name as fallback.
pub fn apply_texts(entries: &mut [PickerEntry], texts: &GameTexts) {
    for entry in entries {
        if texts.contains(&entry.guid) {
            let name = texts.text_for_id(&entry.guid);
            if !name.trim().is_empty() && name != entry.guid {
                entry.name = name;
                continue;
            }
        }
        entry.name = entry.fallback.clone();
    }
}

/// Build the `QUICKFROMDICT` options used by the pickers here.
pub fn quick_options<'a>(
    texts: &'a GameTexts,
    title0: &'a str,
    title1: &'a str,
    choices: &'a [String],
    width: i32,
    height: i32,
    sort: bool,
) -> QuickFromDictOptions<'a> {
    let mut options = QuickFromDictOptions::new(texts);
    options.title0 = title0;
    options.title1 = title1;
    options.choices = choices;
    options.numsel = 1;
    options.checkboxes = 0;
    options.width = width;
    options.height = height;
    options.sort = sort;
    options.show_regions = 0;
    options.single = 0;
    options
}

fn map_chosen_guid(chosen: String, entries: &[PickerEntry]) -> String {
    if let Some(entry) = entries.iter().find(|entry| entry.guid == chosen) {
        return entry.guid.clone();
    }
    if let Some(entry) = entries.iter().find(|entry| entry.name == chosen) {
        return entry.guid.clone();
    }
    chosen
}

/// Show the native `QUICKFROMDICT` picker over `entries` and return the
/// selected GUID (or `None` when the list is empty or the dialog is
/// cancelled).
#[allow(clippy::too_many_arguments)]
pub fn pick_entries(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    title0: &str,
    title1: &str,
    entries: &[PickerEntry],
    width: i32,
    height: i32,
    sort: bool,
) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let choices: Vec<String> = entries.iter().map(|entry| entry.guid.clone()).collect();
    let options = quick_options(texts, title0, title1, &choices, width, height, sort);
    let chosen = quick_from_dict(parent, lang, resources, &options)?;
    Some(map_chosen_guid(chosen, entries))
}

/// Show the native picker over all entries matching a QuickLoad filter string
/// (e.g. `"#_pProducts"`).
#[allow(clippy::too_many_arguments)]
pub fn pick_from_filter(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    title0: &str,
    title1: &str,
    filter: &str,
    width: i32,
    height: i32,
) -> Option<String> {
    let mut entries = list_filter_entries(resources, filter);
    apply_texts(&mut entries, texts);
    pick_entries(
        parent, lang, resources, texts, title0, title1, &entries, width, height, true,
    )
}

/// Resolve the shipped `res/` directory: explicit `res_dir`, else
/// `<modtool_dir>/res`.
fn res_root(resources: &Resources) -> Option<PathBuf> {
    resources
        .res_dir
        .clone()
        .or_else(|| resources.modtool_dir.as_ref().map(|dir| dir.join("res")))
}

/// Read one of the shipped `res/cache/*.cache` pick lists (e.g.
/// `"product_ids.cache"`, `"farm_ids.cache"`, `"item_ids.cache"`,
/// `"ship_ids.cache"`, `"public_ids.cache"`, `"freeAreaTypes.cache"`).
///
/// The AutoIt caches start with a `-` placeholder row; it is skipped here so
/// the picker only offers real entries. Read-only.
pub fn read_id_cache(resources: &Resources, file: &str) -> Vec<String> {
    let Some(root) = res_root(resources) else {
        return Vec::new();
    };
    let Ok(bytes) = fs::read(root.join("cache").join(file)) else {
        return Vec::new();
    };
    let text = decode_cache_bytes(&bytes);
    text.lines()
        .map(|line| line.trim().trim_start_matches('\u{feff}').trim())
        .filter(|line| !line.is_empty() && *line != "-")
        .map(str::to_owned)
        .collect()
}

/// Show the native picker over one `res/cache/*.cache` list (object-id
/// choosers such as `$BTOBJID` in Product/Farm/Factory).
#[allow(clippy::too_many_arguments)]
pub fn pick_from_id_cache(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    title0: &str,
    title1: &str,
    file: &str,
    width: i32,
    height: i32,
) -> Option<String> {
    let entries: Vec<PickerEntry> = read_id_cache(resources, file)
        .into_iter()
        .map(PickerEntry::from_guid)
        .collect();
    pick_entries(
        parent, lang, resources, texts, title0, title1, &entries, width, height, true,
    )
}

/// Show the native picker over an explicit list of candidate GUIDs (e.g.
/// computed population levels, effect-list targets or object ids).
#[allow(clippy::too_many_arguments)]
pub fn pick_guids(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    title0: &str,
    title1: &str,
    guids: &[String],
    width: i32,
    height: i32,
    sort: bool,
) -> Option<String> {
    let mut entries: Vec<PickerEntry> = guids
        .iter()
        .map(|guid| PickerEntry::from_guid(guid.trim()))
        .filter(|entry| !entry.guid.is_empty())
        .collect();
    let mut seen: Vec<String> = Vec::new();
    entries.retain(|entry| {
        if seen.contains(&entry.guid) {
            false
        } else {
            seen.push(entry.guid.clone());
            true
        }
    });
    apply_texts(&mut entries, texts);
    pick_entries(
        parent, lang, resources, texts, title0, title1, &entries, width, height, sort,
    )
}

/// Native blocking `GETOBJECTPERCENT` (F19) whose object picker callback
/// (`QUICKLOAD("", filter, 1, 0, parent)`) is the ported `QUICKFROMDICT`
/// picker over the list-cache entries matching `filter` (e.g.
/// `"#_pProducts"`).
#[allow(clippy::too_many_arguments)]
pub fn pick_object_percent(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    filter: &str,
    object: &str,
    percent: &str,
    show_percent: bool,
) -> Option<ObjectPercent> {
    let picker = |_current: &str| {
        pick_from_filter(
            parent, lang, resources, texts, "", "Choose", filter, 400, 300,
        )
    };
    let object_picker: ObjectPickerFn<'_> = &picker;
    let options = ObjectPercentOptions {
        filter,
        object,
        percent,
        show_percent,
        texts,
        object_picker: Some(object_picker),
    };
    get_object_percent(parent, lang, resources, &options)
}

/// Native blocking `GETOBJECTREPLACE` (F20) whose object picker callback is
/// the ported `QUICKFROMDICT` picker over the list-cache entries matching
/// `filter` (e.g. `"#_pProducts"`).
#[allow(clippy::too_many_arguments)]
pub fn pick_object_replace(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    filter: &str,
    source: &str,
    target: &str,
) -> Option<ObjectReplace> {
    let picker = |_current: &str| {
        pick_from_filter(
            parent, lang, resources, texts, "", "Choose", filter, 400, 300,
        )
    };
    let object_picker: ObjectPickerFn<'_> = &picker;
    let options = ObjectReplaceOptions {
        filter,
        source,
        target,
        texts,
        object_picker: Some(object_picker),
    };
    get_object_replace(parent, lang, resources, &options)
}
