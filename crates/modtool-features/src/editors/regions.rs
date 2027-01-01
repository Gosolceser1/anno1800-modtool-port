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

/// `FILENAMEWILD($FNAME)` (48414).
pub fn filename_wild(file: &str, t_all_dir: &Path, prefer_mods: bool) -> Option<PathBuf> {
    let path = Path::new(file.trim());
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty());
    let name = path.file_name()?.to_string_lossy();
    crate::object_files::find_by_start(
        folder.unwrap_or(Path::new(".")),
        &name,
        t_all_dir,
        prefer_mods,
    )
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
    let resolved = if raw.bytes().all(|byte| byte.is_ascii_digit()) {
        // A number is the whole number: the original looks for `<number>*` (47268) and so
        // took the file of a longer number that begins with the same figures.
        crate::object_files::find_by_id(t_all_dir, raw, prefer_mods)
    } else if numeric {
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
/// empty slots of the 32-element AutoIt array omitted), and the artistas, whom
/// the original does not know.
pub const RESIDENT_POPULATION_FILES: [&str; 14] = [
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
    ARTISTA_HOUSE_FILE,
];

pub const ARTISTA_HOUSE_FILE: &str = "5405 [Artista-Wohnung].xml";

/// The file of the artistas' house in the form of the shipped ones, which
/// ModTool does not bring along.
pub fn artista_house() -> String {
    format!(
        "<ModOps>\n  <ModOp GUID=\"5405\" Type=\"{}\" Path=\"//Residence7/ResidentMax\">\n    <ResidentMax>40</ResidentMax>\n  </ModOp>\n</ModOps>\n",
        modtool_core::modop_type::REPLACE
    )
}

/// The hacienda house of the artistas in the form of the shipped ones,
/// which ModTool does not bring along.
pub const HACIENDA_ARTISTA_HOUSE_FILE: &str = "6086 [Hacienda-Artista].xml";

pub fn hacienda_artista_house() -> String {
    format!(
        "<ModOps>\n  <ModOp GUID=\"6086\" Type=\"{}\" Path=\"//Residence7/ResidentMax\">\n    <ResidentMax>30</ResidentMax>\n  </ModOp>\n</ModOps>\n",
        modtool_core::modop_type::REPLACE
    )
}

fn first_resident_max(doc: &Document, modop: NodeId) -> Option<String> {
    doc.child(modop, "ResidentMax")
        .and_then(|node| doc.text_content(node))
        .map(|text| text.trim().to_owned())
}

/// Why `GETMAXRES` could not read a population file: an unreadable file
/// (`SHOWINFOMSG("File error", $WFILE)`, 73077) or a file that is not XML /
/// has no `ResidentMax` (`SHOWINFOMSG("XML File error", $WFILE)`, 73083).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaxResError {
    /// The file could not be read.
    File {
        /// The file that was tried.
        path: PathBuf,
        /// OS error or rejected name.
        reason: String,
    },
    /// The document is not XML or has no `ResidentMax` element.
    Xml {
        /// The file that was tried.
        path: PathBuf,
        /// Parse error or missing element.
        reason: String,
    },
}

impl MaxResError {
    /// Headline of the original message (73077 or 73083).
    pub fn headline(&self) -> &'static str {
        match self {
            Self::File { .. } => "File error",
            Self::Xml { .. } => "XML File error",
        }
    }

    /// The file named in the message.
    pub fn path(&self) -> &Path {
        match self {
            Self::File { path, .. } | Self::Xml { path, .. } => path,
        }
    }

    /// What went wrong with the file, shown after the path.
    pub fn reason(&self) -> &str {
        match self {
            Self::File { reason, .. } | Self::Xml { reason, .. } => reason,
        }
    }

    /// Text of one notice: the original headline, the file and the reason.
    pub fn notice(&self) -> String {
        format!(
            "{}\n{}: {}",
            self.headline(),
            self.path().display(),
            self.reason()
        )
    }
}

fn max_res_xml_text(xml: &str) -> Result<Option<String>, XmlError> {
    let document = Document::parse(xml)?;
    let root = document.root();
    if document.name(root) == Some("ModOp")
        && let Some(text) = first_resident_max(&document, root)
    {
        return Ok(Some(text));
    }
    for modop in document.descendants_named(root, "ModOp") {
        if let Some(text) = first_resident_max(&document, modop) {
            return Ok(Some(text));
        }
    }
    Ok(None)
}

/// `GETMAXRES($POPNUM)` XML part (62962–62970): text of the first
/// `//ModOp/ResidentMax` element parsed with AutoIt `Int()` semantics
/// (`0` when the document is invalid, the node is absent or the text is not
/// numeric — the legacy returned `0` when `_XMLGETVALUEFILE` did not return an
/// array, otherwise the raw string).
pub fn get_max_res_xml(xml: &str) -> i64 {
    max_res_xml_text(xml)
        .ok()
        .flatten()
        .map_or(0, |text| autoit_int(&text))
}

/// `GETMAXRES($POPNUM)` file part (62962–62970) with the failure kept:
/// `File` when the file cannot be read (73077), `Xml` when it is not XML or
/// has no `ResidentMax` (73083). Names that are not one portable path
/// component (traversal rejected) are a `File` error. Read-only.
pub fn try_get_max_res(population_dir: &Path, population_file: &str) -> Result<i64, MaxResError> {
    let file = population_file.trim();
    let path = population_dir.join(file);
    if file.is_empty() {
        return Err(MaxResError::File {
            path,
            reason: "empty file name".to_owned(),
        });
    }
    let Ok(relative) = SafeRelativePath::parse(file) else {
        return Err(MaxResError::File {
            path,
            reason: "not a safe relative path".to_owned(),
        });
    };
    if relative.components().len() != 1 {
        return Err(MaxResError::File {
            path,
            reason: "must be a single file name".to_owned(),
        });
    }
    let bytes = fs::read(&path).map_err(|error| MaxResError::File {
        path: path.clone(),
        reason: error.to_string(),
    })?;
    let xml = String::from_utf8_lossy(&bytes);
    let text = max_res_xml_text(&xml)
        .map_err(|error| MaxResError::Xml {
            path: path.clone(),
            reason: format!("not well-formed XML: {error}"),
        })?
        .ok_or_else(|| MaxResError::Xml {
            path: path.clone(),
            reason: "no ResidentMax element".to_owned(),
        })?;
    Ok(autoit_int(&text))
}

/// `GETMAXRES($POPNUM)` file part (62962–62970): reads
/// `<population_dir>/<population_file>` (normally `<Temp>/Population/<file>`,
/// `$APPTEMP & "Population\" & $FRESIDENTS[$POPNUM]`) and returns
/// [`get_max_res_xml`]. Missing files, unreadable files and names that are
/// not one portable path component (traversal rejected) return `0`; use
/// [`try_get_max_res`] to tell those cases apart. Read-only.
pub fn get_max_res(population_dir: &Path, population_file: &str) -> i64 {
    try_get_max_res(population_dir, population_file).unwrap_or(0)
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
