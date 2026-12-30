//! Regions and needs of an object.

use super::*;

/// `$ODICTREGIONS` (44356–44365, 44826–44832, 56310–56315): asset GUID →
/// `;`-joined region string (`AssociatedRegions` / `AssociatedRegion`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RegionDictionary {
    entries: BTreeMap<String, String>,
}

impl RegionDictionary {
    /// Empty dictionary.
    pub fn new() -> Self {
        Self::default()
    }

    /// `regions.cache` loader (44356–44365): `GUID->REGIONS` lines.
    ///
    /// First entry for a key wins: the legacy `Dictionary.Add` errors on a
    /// duplicate key and the loop ignores the error. Lines without `->` are
    /// skipped; keys/values are trimmed.
    pub fn from_cache_text(text: &str) -> Self {
        let mut dictionary = Self::new();
        for line in text.lines() {
            let Some((key, value)) = line.split_once("->") else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            if key.is_empty() {
                continue;
            }
            dictionary
                .entries
                .entry(key.to_owned())
                .or_insert_with(|| value.to_owned());
        }
        dictionary
    }

    /// `DICTREPLACE($ODICTREGIONS, $ID, $REGIONS)` (44826–44832) and
    /// `UPDATEREGIONSDICT` (56310–56315): when `Int(id) > 0`, insert/replace
    /// the region string and return `true`; otherwise remove any existing
    /// entry (and never add a `0`/non-numeric key), returning `false`.
    pub fn set(&mut self, id: &str, regions: &str) -> bool {
        let key = id.trim();
        if key.is_empty() {
            return false;
        }
        if autoit_int(key) > 0 {
            self.entries
                .insert(key.to_owned(), regions.trim().to_owned());
            true
        } else {
            self.entries.remove(key);
            false
        }
    }

    /// Remove an entry (`$ODICTREGIONS.Remove`); returns the old value.
    pub fn remove(&mut self, id: &str) -> Option<String> {
        self.entries.remove(id.trim())
    }

    /// Raw dictionary value for `id` (`$ODICTREGIONS.Item`).
    pub fn get(&self, id: &str) -> Option<&str> {
        self.entries.get(id.trim()).map(String::as_str)
    }

    /// `$ODICTREGIONS.Exists($ID)`.
    pub fn contains(&self, id: &str) -> bool {
        self.entries.contains_key(id.trim())
    }

    /// Number of region entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no region entries exist.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entries in sorted key order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// `GETREGION_INTERNAL($ID, $TRANSLATE = 1)` (47290–47305): raw value,
    /// or `;`-split parts translated with `GUI_TRANSLATE` and joined with
    /// `", "` when `translate` is true. Unknown ids return `""`.
    pub fn get_region_internal(
        &self,
        id: &str,
        translate: bool,
        gui: Option<&GuiTranslations>,
    ) -> String {
        let Some(raw) = self.get(id) else {
            return String::new();
        };
        if !translate {
            return raw.to_owned();
        }
        raw.split(';')
            .map(|part| gui_translate(gui, part))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Free-function form of [`RegionDictionary::get_region_internal`]
/// (`GETREGION_INTERNAL`, 47290–47305).
pub fn get_region_internal(
    regions: &RegionDictionary,
    id: &str,
    translate: bool,
    gui: Option<&GuiTranslations>,
) -> String {
    regions.get_region_internal(id, translate, gui)
}

fn wildcard_matches(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(prefix))
        })
        .collect();
    paths.sort();
    paths
}

fn choose_non_mod_wrapper(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    if let Some(original) = candidates.iter().find(|path| {
        path.file_name()
            .is_some_and(|name| !name.to_string_lossy().contains("_MOD].xml"))
    }) {
        return Some(original.clone());
    }
    candidates.into_iter().next()
}

/// `FILENAMEWILD($FNAME)` subset (48414–48444) used by [`get_region`]:
///
/// 1. search the input path's own directory for names starting with the input
///    file name (`$FNAME & "*"`), preferring a non-`_MOD].xml` wrapper;
/// 2. if none matches, repeat in `t_all_dir` with the input's file stem
///    (`@ScriptDir & "\EditorFiles\_tAll\" & $FILE & "*"`);
/// 3. when the selected file is missing or zero bytes, fall back to
///    `<t_all_dir>/<same file name>`;
/// 4. when `prefer_mods` is true (`$G_PREFER_MODS > 0`), prefer the
///    `…_MOD].xml` sibling when it exists.
///
/// Deviations: directory order is sorted (AutoIt used `FileFindFirstFile`
/// order); symlinks are listed as plain files (read-only resolution).
pub fn filename_wild(file: &str, t_all_dir: &Path, prefer_mods: bool) -> Option<PathBuf> {
    let raw = file.trim();
    if raw.is_empty() {
        return None;
    }
    let path = Path::new(raw);
    let raw_name = path.file_name()?.to_string_lossy().into_owned();
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let mut selected = choose_non_mod_wrapper(wildcard_matches(&parent, &raw_name));
    if selected.is_none() {
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| raw_name.clone());
        selected = choose_non_mod_wrapper(wildcard_matches(t_all_dir, &stem));
    }
    let mut result = selected?;
    let usable = fs::metadata(&result)
        .map(|metadata| metadata.is_file() && metadata.len() > 0)
        .unwrap_or(false);
    if !usable && let Some(name) = result.file_name() {
        let fallback = t_all_dir.join(name);
        if fallback.is_file() {
            result = fallback;
        }
    }
    if prefer_mods
        && let Some(name) = result.file_name().and_then(|name| name.to_str())
        && let Some(mod_name) = name
            .strip_suffix("].xml")
            .map(|stem| format!("{stem}_MOD].xml"))
    {
        let candidate = result.with_file_name(mod_name);
        if candidate.is_file() {
            result = candidate;
        }
    }
    Some(result)
}

/// `GETREGION($FILE, $TRANSLATE = 0)` (47265–47273) with the fixed lookup.
///
/// The numeric branch (`Int($FILE) > 0`) resolves `<t_all_dir>/<FILE>` via
/// [`filename_wild`]; any other value resolves `$FILE` itself. The legacy
/// passed the resolved wrapper path to `GETREGION_INTERNAL` even though
/// `$ODICTREGIONS` is keyed by asset GUID, so the lookup always missed. The
/// port tries the resolved path, the GUID parsed from the wrapper file name
/// (`<GUID> […]`), the leading integer of `$FILE` (numeric branch), and
/// `$FILE` itself; the first dictionary hit is formatted like
/// `GETREGION_INTERNAL` (`translate` = `$TRANSLATE`, default `0` in the
/// source; callers such as 72294 pass `1`).
pub fn get_region(
    regions: &RegionDictionary,
    file: &str,
    translate: bool,
    gui: Option<&GuiTranslations>,
    t_all_dir: &Path,
    prefer_mods: bool,
) -> String {
    let raw = file.trim();
    if raw.is_empty() {
        return String::new();
    }
    let numeric = autoit_int(raw) > 0;
    let resolved = if numeric {
        let pattern = t_all_dir.join(raw);
        filename_wild(&pattern.to_string_lossy(), t_all_dir, prefer_mods)
    } else {
        filename_wild(raw, t_all_dir, prefer_mods)
    };
    let mut candidates: Vec<String> = Vec::new();
    let mut push_unique = |value: String| {
        if !value.is_empty() && !candidates.iter().any(|existing| existing == &value) {
            candidates.push(value);
        }
    };
    if let Some(path) = &resolved {
        push_unique(path.to_string_lossy().into_owned());
        if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
            let guid: String = name.chars().take_while(char::is_ascii_digit).collect();
            push_unique(guid);
        }
    }
    if numeric {
        let digits: String = raw
            .trim_start()
            .trim_start_matches(['+', '-'])
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        push_unique(digits);
    }
    push_unique(raw.to_owned());
    for key in candidates {
        if regions.contains(&key) {
            return regions.get_region_internal(&key, translate, gui);
        }
    }
    String::new()
}

/// `GETREGIONNUM()` (48245–48263): highest checked region index — `1`
/// Moderate, `2` Colony01, `3` Arctic, `4` Africa, `0` none.
///
/// The legacy assigned `$REGION = 1..4` (overwriting earlier values) after
/// dead `If StringLen($REGION) Then $REGION &= ";"` lines (mixing a numeric
/// and string value), so it never returned a `;`-joined list; the port keeps
/// only the observable highest-index result and drops the dead appends.
pub const fn get_region_num(regions: RegionSet) -> u8 {
    if regions.africa {
        4
    } else if regions.arctic {
        3
    } else if regions.colony01 {
        2
    } else if regions.moderate {
        1
    } else {
        0
    }
}

/// `$FRESIDENTS` (39102): population file names below `<Temp>/Population/`
/// used by `GETMAXRES($POPNUM)`; index 0 = Farmer … 12 = Grand Hotel (trailing
/// empty slots of the 32-element AutoIt array omitted).
pub const RESIDENT_POPULATION_FILES: [&str; 13] = [
    "1010343 [Bauernhaus].xml",
    "1010344 [Arbeiterhaus].xml",
    "1010345 [Handwerkerhaus].xml",
    "1010346 [Ingenieurshaus].xml",
    "1010347 [Investorenhaus].xml",
    "114445 [Gelehrtenhaus].xml",
    "101254 [Jornalero-Haus].xml",
    "101255 [Obrero-Haus].xml",
    "112091 [Entdecker-Behausung].xml",
    "112652 [Techniker-Behausung].xml",
    "114436 [Hirtenhaus].xml",
    "114437 [Aeltestenhaus].xml",
    "601445 [Grand Hotel].xml",
];

fn first_resident_max(doc: &Document, modop: NodeId) -> Option<String> {
    doc.child(modop, "ResidentMax")
        .and_then(|node| doc.text_content(node))
        .map(|text| text.trim().to_owned())
}

/// `GETMAXRES($POPNUM)` XML part (62962–62970): text of the first
/// `//ModOp/ResidentMax` element parsed with AutoIt `Int()` semantics
/// (`0` when the document is invalid, the node is absent or the text is not
/// numeric — the legacy returned `0` when `_XMLGETVALUEFILE` did not return an
/// array, otherwise the raw string).
pub fn get_max_res_xml(xml: &str) -> i64 {
    let Ok(document) = Document::parse(xml) else {
        return 0;
    };
    let root = document.root();
    if document.name(root) == Some("ModOp")
        && let Some(text) = first_resident_max(&document, root)
    {
        return autoit_int(&text);
    }
    for modop in document.descendants_named(root, "ModOp") {
        if let Some(text) = first_resident_max(&document, modop) {
            return autoit_int(&text);
        }
    }
    0
}

/// `GETMAXRES($POPNUM)` file part (62962–62970): reads
/// `<population_dir>/<population_file>` (normally `<Temp>/Population/<file>`,
/// `$APPTEMP & "Population\" & $FRESIDENTS[$POPNUM]`) and returns
/// [`get_max_res_xml`]. Missing files, unreadable files and names that are
/// not one portable path component (traversal rejected) return `0`. Read-only.
pub fn get_max_res(population_dir: &Path, population_file: &str) -> i64 {
    let file = population_file.trim();
    if file.is_empty() {
        return 0;
    }
    let Ok(relative) = SafeRelativePath::parse(file) else {
        return 0;
    };
    if relative.components().len() != 1 {
        return 0;
    }
    let path = population_dir.join(file);
    let Ok(bytes) = fs::read(&path) else {
        return 0;
    };
    get_max_res_xml(&String::from_utf8_lossy(&bytes))
}

/// `GETMAXRES($POPNUM)` (62962–62970) with `$FRESIDENTS[$POPNUM]` (39102);
/// out-of-range indices return `0`.
pub fn get_max_res_for_population(population_dir: &Path, population_index: usize) -> i64 {
    RESIDENT_POPULATION_FILES
        .get(population_index)
        .map_or(0, |file| get_max_res(population_dir, file))
}

/// `REFRESHTABRESIDENTS` (53034–53042).
///
/// `$SUPPLY = GUICtrlRead($ISUPPLYAMOUNT)`, `$MAX = GUICtrlRead($IBASE)`,
/// `$GOODS = list-view item count`. When both parsed values are `> 0`, the
/// result list is `Round(100 * (GOODS * SUPPLY) / MAX)`; otherwise the
/// original leaves the control untouched (`None` here). The division is
/// guarded (no NaN/infinite/zero-division); `f64::round` rounds half away
/// from zero (deviation 15).
pub fn refresh_tab_residents(goods: i64, supply_amount: &str, base: &str) -> Option<i64> {
    let supply = autoit_int(supply_amount);
    let max = autoit_int(base);
    if supply > 0 && max > 0 {
        let percentage = (100.0 * (goods as f64) * (supply as f64) / (max as f64)).round();
        Some(percentage as i64)
    } else {
        None
    }
}
