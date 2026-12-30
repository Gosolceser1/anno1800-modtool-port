//! What kind of mod a folder is.

use super::*;

/// `$ODICTCOMPAT`: GUIDs listed in `res\unsupported.guid` are incompatible.
///
/// `MODCHECKCOMPATIBILITY($MODGUID, $VERBOSE = 1)` returns `0` and shows
/// `GUI_TRANSLATE("Unsupported")` when the GUID exists in the dictionary,
/// otherwise `1`. [`CompatibilityList::is_compatible`] is the
/// `$VERBOSE = 0` query; [`CompatibilityList::reason`] supplies the message
/// for a verbose GUI notice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompatibilityList {
    unsupported: BTreeSet<String>,
}

impl CompatibilityList {
    /// Empty list (no unsupported GUIDs).
    pub fn new() -> Self {
        Self::default()
    }

    /// Build from GUID strings (trimmed/normalized, duplicates collapsed).
    pub fn from_guids<I, S>(guids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut unsupported = BTreeSet::new();
        for guid in guids {
            let key = normalize_guid_key(guid.as_ref());
            if !key.is_empty() {
                unsupported.insert(key);
            }
        }
        Self { unsupported }
    }

    /// Load `res\unsupported.guid` (one GUID per line; blank lines skipped).
    pub fn load(path: &Path) -> Result<Self, ModManagerError> {
        let bytes = fs::read(path).map_err(|error| io_error(path, error))?;
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        if text.starts_with('\u{feff}') {
            text.remove(0);
        }
        let mut list = Self::new();
        for line in text.lines() {
            let key = normalize_guid_key(line);
            if !key.is_empty() {
                list.unsupported.insert(key);
            }
        }
        Ok(list)
    }

    /// Number of unsupported GUIDs.
    pub fn len(&self) -> usize {
        self.unsupported.len()
    }

    /// True when the list is empty.
    pub fn is_empty(&self) -> bool {
        self.unsupported.is_empty()
    }

    /// Normalized unsupported GUIDs in sorted order.
    pub fn guids(&self) -> impl Iterator<Item = &str> {
        self.unsupported.iter().map(String::as_str)
    }

    /// `MODCHECKCOMPATIBILITY($MODGUID, 0)`: `true` when supported.
    pub fn is_compatible(&self, guid: &str) -> bool {
        !self.unsupported.contains(&normalize_guid_key(guid))
    }

    /// GUI text for `MODCHECKCOMPATIBILITY($MODGUID, 1)`:
    /// `Some("Unsupported")` when the GUID is blocked.
    pub fn reason(&self, guid: &str) -> Option<&'static str> {
        if self.is_compatible(guid) {
            None
        } else {
            Some(UNSUPPORTED_REASON)
        }
    }
}

/// Parsed `modtool.tag`: line 1 (`[ModTool]`, `Bonus-Mod`,
/// `Created with ModTool`, …), line 2 (content type) and the number of lines
/// as `FileReadToArray` returns them (`UBound($DATAARR)`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModTag {
    /// First line of `modtool.tag`.
    pub first_line: String,
    /// Second line (the content type, e.g. `Product`, `MOD package`,
    /// `BuildMenu`). Empty when the file has a single line.
    pub content_type: String,
    /// Number of lines in the file (`UBound($DATAARR)` in `GETMODTYPE`).
    pub line_count: usize,
}

/// Parse a `modtool.tag` file from bytes (UTF-8 lossy, BOM stripped).
pub(super) fn parse_mod_tag(bytes: &[u8]) -> ModTag {
    let text = String::from_utf8_lossy(bytes);
    let mut text = text.into_owned();
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    let lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    // A trailing newline does not create an extra `FileReadLine` result.
    let effective = if lines.len() > 1 && lines.last().is_some_and(|line| line.is_empty()) {
        &lines[..lines.len() - 1]
    } else {
        &lines[..]
    };
    ModTag {
        first_line: effective.first().copied().unwrap_or("").to_owned(),
        content_type: effective.get(1).copied().unwrap_or("").to_owned(),
        line_count: if effective.len() == 1 && effective[0].is_empty() {
            0
        } else {
            effective.len()
        },
    }
}

fn read_tag_file(path: &Path) -> Option<ModTag> {
    let bytes = fs::read(path).ok()?;
    Some(parse_mod_tag(&bytes))
}

/// Read `<mod_folder>/modtool.tag` when it exists. Returns `None` when the
/// file cannot be read.
pub fn read_mod_tag(mod_folder: &Path) -> Option<ModTag> {
    let path = find_child_ci(mod_folder, MODTOOL_TAG_FILE).filter(|path| path.is_file())?;
    read_tag_file(&path)
}

/// `MODREADTAG($MODFOLDER)` (67849–67853): `FileReadLine(modtool.tag, 2)` or
/// `""` when the file/line does not exist.
pub fn mod_read_tag(mod_folder: &Path) -> String {
    read_mod_tag(mod_folder)
        .map(|tag| tag.content_type)
        .unwrap_or_default()
}

/// `ISSEPMOD($MODFOLDER)` (63590–63613): separate-mod prefix classification.
///
/// Strips leading `_` and returns the display type for the known prefixes, or
/// `None` (AutoIt returned `""`). Prefixes are ASCII case-insensitive.
pub fn is_sep_mod(folder_name: &str) -> Option<&'static str> {
    let stripped = strip_leading(folder_name, '_');
    let table = [
        ("yard_", "Ship yard"),
        ("0fert_", "Fertility"),
        ("trade_", "Trade route"),
        ("lst_", "Effect list"),
        ("pub_", "Global"),
        ("dock_", "Docklands, Trade"),
        ("res_", "Research"),
        ("0pop_", "Population"),
        ("field_", "Farm Field"),
    ];
    table
        .iter()
        .find(|(prefix, _)| starts_with_ci(stripped, prefix))
        .map(|(_, label)| *label)
}

/// `$RESARR[0]`: origin classification of a mod folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModOrigin {
    /// `modtool.tag` exists (or the folder was declared a `Bonus-Mod`).
    ModTool,
    /// No `modtool.tag` (Anno Mod Loader mods, manual mods, packages).
    Alien,
}

impl ModOrigin {
    /// Label shown in the mod-manager `Origin` column.
    pub const fn as_str(self) -> &'static str {
        match self {
            ModOrigin::ModTool => "ModTool",
            ModOrigin::Alien => "Alien",
        }
    }
}

/// Lenient summary of `modinfo.json` / `modinfo.Json` (Anno Mod Loader).
///
/// The shipped legacy ModTool files contain `"Version": "1"` and `null`
/// arrays, which the strict [`modtool_mods::ModInfo`] model rejects; this
/// summary only needs the fields the mod manager can display. `strict_valid`
/// records whether the file satisfies `modtool_mods::ModInfo` deserialization
/// plus validation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModInfoSummary {
    /// `ModID`.
    pub mod_id: Option<String>,
    /// `Version`.
    pub version: Option<String>,
    /// `ModName.English` (fallback: `German`, then first non-empty value).
    pub name: Option<String>,
    /// `Category.English` (fallback like `name`).
    pub category: Option<String>,
    /// `CreatorName`.
    pub creator: Option<String>,
    /// `Anno` (7 = Anno 1800).
    pub anno: Option<u32>,
    /// Passes `modtool_mods::ModInfo::from_json_str` + `validate`.
    pub strict_valid: bool,
}

fn json_text(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> Option<String> {
    match object.get(key)? {
        serde_json::Value::String(value) if !value.is_empty() => Some(value.clone()),
        serde_json::Value::Number(value) => Some(value.to_string()),
        _ => None,
    }
}

fn json_localized(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Option<String> {
    let localized = object.get(key)?.as_object()?;
    for language in ["English", "German"] {
        if let Some(serde_json::Value::String(value)) = localized.get(language)
            && !value.is_empty()
        {
            return Some(value.clone());
        }
    }
    localized.values().find_map(|value| match value {
        serde_json::Value::String(text) if !text.is_empty() => Some(text.clone()),
        _ => None,
    })
}

impl ModInfoSummary {
    /// Parse JSON text; `None` when it is not a JSON object.
    pub fn from_json_str(json: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(json).ok()?;
        let object = value.as_object()?;
        let strict_valid = modtool_mods::ModInfo::from_json_str(json)
            .map(|info| info.validate().is_ok())
            .unwrap_or(false);
        Some(Self {
            mod_id: json_text(object, "ModID"),
            version: json_text(object, "Version"),
            name: json_localized(object, "ModName"),
            category: json_localized(object, "Category"),
            creator: json_text(object, "CreatorName"),
            anno: object
                .get("Anno")
                .and_then(|value| value.as_u64())
                .and_then(|value| u32::try_from(value).ok()),
            strict_valid,
        })
    }

    /// Load `modinfo.json` (or legacy `modinfo.Json`) from a mod folder.
    pub fn load_from_folder(mod_folder: &Path) -> Option<Self> {
        let path = find_child_ci(mod_folder, MODINFO_FILE).filter(|path| path.is_file())?;
        let bytes = fs::read(path).ok()?;
        let text = String::from_utf8(bytes).ok()?;
        Self::from_json_str(&text)
    }
}

/// `GETMODTYPE($BASEDIR, $MODNAME, ByRef $RESARR)` result (47871–47920).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModTypeInfo {
    /// `$RESARR[0]`: `"ModTool"` or `"Alien"`.
    pub origin: ModOrigin,
    /// `$RESARR[1]`: content type shown in the mod-manager `Type` column.
    pub content_type: String,
    /// Parsed `modtool.tag`, when the tag exists and is readable.
    pub tag: Option<ModTag>,
    /// Parsed `modinfo.json` / `modinfo.Json`, when present and a JSON object.
    pub modinfo: Option<ModInfoSummary>,
    /// `<mod>/data/config/export/main/asset/assets.xml` exists.
    pub has_assets_xml: bool,
}

/// Mod-manager list icon selected by `LVSETIMAGE` (64171–64185).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModListIcon {
    /// `lv_package.bmp`: content type is `MOD package`.
    Package,
    /// `lv_package_old.bmp`: `Old MOD Package` (old spelling without
    /// `package_dir.txt`).
    OldPackage,
    /// `lv_mod_Bonus.bmp`: `Bonus-Mod`.
    Bonus,
    /// `lv_mod_ALIEN.bmp`: origin is not `ModTool`.
    Alien,
    /// `lv_mod.bmp`: ordinary ModTool mod.
    ModTool,
}

impl ModListIcon {
    /// Bitmap file name under `res/` used by `LVSETIMAGE`.
    pub const fn bitmap(self) -> &'static str {
        match self {
            ModListIcon::Package => "lv_package.bmp",
            ModListIcon::OldPackage => "lv_package_old.bmp",
            ModListIcon::Bonus => "lv_mod_Bonus.bmp",
            ModListIcon::Alien => "lv_mod_ALIEN.bmp",
            ModListIcon::ModTool => "lv_mod.bmp",
        }
    }
}

/// `LVSETIMAGE($NEWITEM, $TYPE)` (64171–64185) data classification.
///
/// AutoIt `=` comparisons are case-insensitive, so `Old MOD Package` from
/// `GETMODTYPE` matches the `Old MOD package` branch.
pub fn list_icon(info: &ModTypeInfo) -> ModListIcon {
    if info.content_type.eq_ignore_ascii_case("MOD package") {
        ModListIcon::Package
    } else if info.content_type.eq_ignore_ascii_case("Old MOD package") {
        ModListIcon::OldPackage
    } else if info.content_type.eq_ignore_ascii_case("Bonus-Mod") {
        ModListIcon::Bonus
    } else if info.origin != ModOrigin::ModTool {
        ModListIcon::Alien
    } else {
        ModListIcon::ModTool
    }
}

fn assets_template(assets_path: &Path) -> String {
    let Ok(Some(doc)) = read_xml_document(assets_path) else {
        return String::new();
    };
    for asset in elements_including_root(&doc, "Asset") {
        if let Some(template) = doc.child(asset, "Template") {
            return trimmed_text(&doc, template);
        }
    }
    String::new()
}

fn assets_has_fertility(assets_path: &Path) -> bool {
    let Ok(Some(doc)) = read_xml_document(assets_path) else {
        return false;
    };
    for allowed in elements_including_root(&doc, "AllowedFertilities") {
        for item in doc.children_named(allowed, "Item") {
            if let Some(fertility) = doc.child(item, "Fertility") {
                return !trimmed_text(&doc, fertility).is_empty();
            }
        }
    }
    false
}

/// `GETMODTYPE($BASEDIR, $MODNAME, ByRef $RESARR)` (47871–47920).
///
/// Reproduces the original decision order:
/// 1. origin is `ModTool` when `modtool.tag` exists, else `Alien`;
/// 2. the tag's line 2 is the content type; a missing/one-line tag returns
///    early with an empty content type (template fallback is only reached
///    when the tag has a second, empty line);
/// 3. `MOD package` without `package_dir.txt` becomes `Old MOD Package`;
/// 4. line 1 `Bonus-Mod` forces origin `ModTool` and content `Bonus-Mod`;
/// 5. `yard_`, `0fert_`, `trade_`, `lst_`, `pub_`,
///    `0pop_`, `field_` prefixes (after `SORTER()`) override the content type;
/// 6. an empty content type falls back to the first `<Asset><Template>`
///    value of `assets.xml`, then to `Fertility` when
///    `AllowedFertilities/Item/Fertility` is non-empty.
///
/// `modtool_first` selects `SORTER()` (`"_"` or `""`) for step 5.
pub fn get_mod_type(
    base_dir: &Path,
    mod_name: &str,
    modtool_first: bool,
) -> Result<ModTypeInfo, ModManagerError> {
    validate_mod_folder_name(mod_name)?;
    let folder = base_dir.join(mod_name);
    let tag_path = find_child_ci(&folder, MODTOOL_TAG_FILE).filter(|path| path.is_file());
    let tag = tag_path.as_ref().and_then(|path| read_tag_file(path));
    let mut origin = if tag_path.is_some() {
        ModOrigin::ModTool
    } else {
        ModOrigin::Alien
    };
    let mut info = ModTypeInfo {
        origin,
        content_type: String::new(),
        tag: tag.clone(),
        modinfo: ModInfoSummary::load_from_folder(&folder),
        has_assets_xml: assets_xml_in(&folder).is_file(),
    };
    let Some(tag) = tag else {
        return Ok(info);
    };
    if tag.line_count <= 1 {
        return Ok(info);
    }

    let mut content_type = tag.content_type.clone();
    if content_type.eq_ignore_ascii_case("MOD package")
        && !find_child_ci(&folder, PACKAGE_DIR_FILE).is_some_and(|path| path.exists())
    {
        content_type = "Old MOD Package".to_owned();
    }

    let prefix = |suffix: &str| format!("{}{}", sorter(modtool_first), suffix);
    if tag.first_line.eq_ignore_ascii_case("Bonus-Mod") {
        content_type = "Bonus-Mod".to_owned();
        origin = ModOrigin::ModTool;
    } else if starts_with_ci(mod_name, &prefix("yard_")) {
        content_type = "Shipyard".to_owned();
    } else if starts_with_ci(mod_name, &prefix("0fert_")) {
        content_type = "Fertility".to_owned();
    } else if starts_with_ci(mod_name, &prefix("trade_")) {
        // The original repeated `yard_` here, making this branch
        // unreachable; `ISSEPMOD`/`COMPOSERFILLLIST` use `trade_`.
        content_type = "Trade Route".to_owned();
    } else if starts_with_ci(mod_name, &prefix("lst_")) {
        content_type = "Effect List".to_owned();
    } else if starts_with_ci(mod_name, &prefix("pub_")) {
        content_type = "Public".to_owned();
    } else if starts_with_ci(mod_name, &prefix("0pop_")) {
        content_type = "Population".to_owned();
    } else if starts_with_ci(mod_name, &prefix("field_")) {
        content_type = "Farm Field".to_owned();
    } else if content_type.is_empty() {
        let assets_path = assets_xml_in(&folder);
        content_type = assets_template(&assets_path);
        if content_type.is_empty() && assets_has_fertility(&assets_path) {
            content_type = "Fertility".to_owned();
        }
    }

    info.origin = origin;
    info.content_type = content_type;
    Ok(info)
}

/// Type column of the MOD Composer (`COMPOSERFILLLIST` 63551–63581).
pub fn composer_type(mod_folder: &Path) -> String {
    let name = mod_folder.file_name().unwrap_or_default();
    if let Some(kind) = is_sep_mod(&name.to_string_lossy()) {
        return kind.to_owned();
    }
    let assets = assets_xml_in(mod_folder);
    let template = assets_template(&assets);
    if template.is_empty() && assets_has_fertility(&assets) {
        return "Fertility".to_owned();
    }
    template
}
