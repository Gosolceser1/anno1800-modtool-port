//! `modinfo.json` (`MAKEJSON` 68480).

use super::*;

/// Localized string map used by `modinfo.json`: the eleven language keys in
/// the exact order written by `MAKEJSON` (68492–68530).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModInfoLanguageMap<T> {
    /// `Chinese`
    #[serde(rename = "Chinese", default)]
    pub chinese: T,
    /// `English`
    #[serde(rename = "English", default)]
    pub english: T,
    /// `French`
    #[serde(rename = "French", default)]
    pub french: T,
    /// `German`
    #[serde(rename = "German", default)]
    pub german: T,
    /// `Italian`
    #[serde(rename = "Italian", default)]
    pub italian: T,
    /// `Japanese`
    #[serde(rename = "Japanese", default)]
    pub japanese: T,
    /// `Korean`
    #[serde(rename = "Korean", default)]
    pub korean: T,
    /// `Polish`
    #[serde(rename = "Polish", default)]
    pub polish: T,
    /// `Russian`
    #[serde(rename = "Russian", default)]
    pub russian: T,
    /// `Spanish`
    #[serde(rename = "Spanish", default)]
    pub spanish: T,
    /// `Taiwanese`
    #[serde(rename = "Taiwanese", default)]
    pub taiwanese: T,
}

impl<T: Clone> ModInfoLanguageMap<T> {
    /// The same value for all eleven languages (the original wrote the same
    /// `$CATEGORY`/`$MODNAME`/`$DESCRIPTION` value into every language key).
    pub fn uniform(value: T) -> Self {
        Self {
            chinese: value.clone(),
            english: value.clone(),
            french: value.clone(),
            german: value.clone(),
            italian: value.clone(),
            japanese: value.clone(),
            korean: value.clone(),
            polish: value.clone(),
            russian: value.clone(),
            spanish: value.clone(),
            taiwanese: value,
        }
    }

    /// All eleven `(language, value)` pairs in file order.
    pub fn entries(&self) -> [(&'static str, &T); 11] {
        [
            ("Chinese", &self.chinese),
            ("English", &self.english),
            ("French", &self.french),
            ("German", &self.german),
            ("Italian", &self.italian),
            ("Japanese", &self.japanese),
            ("Korean", &self.korean),
            ("Polish", &self.polish),
            ("Russian", &self.russian),
            ("Spanish", &self.spanish),
            ("Taiwanese", &self.taiwanese),
        ]
    }
}

/// `modinfo.json` document written by `MAKEJSON` (68444–68538).
///
/// The field order, the eleven-language maps and the null defaults match the
/// original.  Serialization goes through `serde_json`, which fixes the
/// original string concatenation bugs (unescaped quotes/backslashes/control
/// characters) while keeping the intended JSON values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModInfo {
    /// `Version` (string `"1"` in the original).
    #[serde(rename = "Version", default)]
    pub version: String,
    /// `ModID`: `modtool` plus the cleaned mod name and one `_<guid>` per
    /// localized GUID.
    #[serde(rename = "ModID", default)]
    pub mod_id: String,
    /// `IncompatibleIds`: the original always wrote `[null]`.
    #[serde(rename = "IncompatibleIds", default)]
    pub incompatible_ids: Vec<Option<String>>,
    /// `ModDependencies`: always `null` in the original.
    #[serde(rename = "ModDependencies", default)]
    pub mod_dependencies: Option<serde_json::Value>,
    /// `LoadAfterIds`: mods that must load before this one.
    #[serde(
        rename = "LoadAfterIds",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub load_after_ids: Vec<String>,
    /// `Category`: comma-joined `<Template>` values of every asset, or `null`
    /// when the document has no template.
    #[serde(rename = "Category", default)]
    pub category: ModInfoLanguageMap<Option<String>>,
    /// `ModName`: the cleaned mod name in all eleven languages.
    #[serde(rename = "ModName", default)]
    pub mod_name: ModInfoLanguageMap<String>,
    /// `Description`: comma-joined localized texts of the localized GUIDs, or
    /// `null` when no GUID has a dictionary text.
    #[serde(rename = "Description", default)]
    pub description: ModInfoLanguageMap<Option<String>>,
    /// `KnownIssues`: always `null` in the original.
    #[serde(rename = "KnownIssues", default)]
    pub known_issues: Option<serde_json::Value>,
    /// `DLCDependencies`: always `null` in the original.
    #[serde(rename = "DLCDependencies", default)]
    pub dlc_dependencies: Option<serde_json::Value>,
    /// `CreatorName`: `$G_MOD_AUTHOR`.
    #[serde(rename = "CreatorName", default)]
    pub creator_name: String,
    /// `CreatorContact`: always `null` in the original.
    #[serde(rename = "CreatorContact", default)]
    pub creator_contact: Option<String>,
    /// `Image`: always `null` in the original.
    #[serde(rename = "Image", default)]
    pub image: Option<String>,
}

impl ModInfo {
    /// The text `MAKEJSON` writes (68480-68536).
    pub fn to_json(&self) -> Result<String, ExportError> {
        fn map<T: Clone + Serialize>(
            name: &str,
            values: &ModInfoLanguageMap<T>,
        ) -> Result<String, ExportError> {
            let mut lines = Vec::new();
            for (language, value) in values.entries() {
                lines.push(format!(
                    "\t\"{language}\": {}",
                    serde_json::to_string(value)?
                ));
            }
            Ok(format!("\t\"{name}\": {{\n{}\n\t}}", lines.join(",\n")))
        }
        let ids: Vec<String> = self
            .incompatible_ids
            .iter()
            .map(serde_json::to_string)
            .collect::<Result<_, _>>()?;
        let field = |name: &str, value: String| format!("\t\"{name}\": {value}");
        let mut fields = vec![
            // Anno 1800, for the mod loader and the tools around it.
            field("Anno", "7".to_owned()),
            field("Version", serde_json::to_string(&self.version)?),
            field("ModID", serde_json::to_string(&self.mod_id)?),
            // The original wrote `[null]`, a list with an entry that is no
            // mod; a list without entries says what was meant.
            if ids.is_empty() {
                field("IncompatibleIds", "[]".to_owned())
            } else {
                format!("\t\"IncompatibleIds\": [\n  {}]", ids.join(","))
            },
            field(
                "ModDependencies",
                serde_json::to_string(&self.mod_dependencies)?,
            ),
        ];
        if !self.load_after_ids.is_empty() {
            fields.push(field(
                "LoadAfterIds",
                serde_json::to_string(&self.load_after_ids)?,
            ));
        }
        fields.extend([
            map("Category", &self.category)?,
            map("ModName", &self.mod_name)?,
            map("Description", &self.description)?,
            field("KnownIssues", serde_json::to_string(&self.known_issues)?),
            field(
                "DLCDependencies",
                serde_json::to_string(&self.dlc_dependencies)?,
            ),
            field("CreatorName", serde_json::to_string(&self.creator_name)?),
            field(
                "CreatorContact",
                serde_json::to_string(&self.creator_contact)?,
            ),
            field("Image", serde_json::to_string(&self.image)?),
        ]);
        Ok(format!("{{\n{}\n}}\n", fields.join(",\n")).replace('\n', "\r\n"))
    }

    /// Parse a `modinfo.json` document (used by tests and by the mod manager).
    pub fn from_json(json: &str) -> Result<Self, ExportError> {
        Ok(serde_json::from_str(json)?)
    }
}

/// Report of a written `modinfo.json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModInfoReport {
    /// Path of the written file (normally `<mod>/modinfo.json`).
    pub path: PathBuf,
    /// The serialized metadata.
    pub info: ModInfo,
    /// Number of bytes written.
    pub bytes: usize,
}

/// Options of the `MAKEJSON` step inside [`build_mod`].
#[derive(Debug, Clone)]
pub struct ModInfoRequest {
    /// `$MOD`: defaults to the cleaned mod name of the export (without the
    /// sorter prefix), like `$MODNAME` in `SAVEPUBLIC`.
    pub mod_name: Option<String>,
    /// `$G_MOD_AUTHOR`: defaults to [`ExportLayout::author`].
    pub author: Option<String>,
    /// `ModID` override; defaults to the unique generated ID.
    pub mod_id: Option<String>,
    /// `Version` field; defaults to [`MODINFO_VERSION`].
    pub version: Option<String>,
    /// Output file name; defaults to [`MODINFO_FILE_NAME`] (`modinfo.json`).
    pub file_name: Option<String>,
    /// Text dictionary used for the localized GUID scan; defaults to the
    /// dictionary of the [`LanguagesRequest`] (after `OBJTOLANGDICT`), or a
    /// dictionary containing only the object name/description of the export.
    pub dictionary: Option<GameTextDictionary>,
    /// Extra `(GUID, text)` dictionary entries applied before the scan (e.g.
    /// texts added by `ADDGUITEXT` or `SAVETRIGGERS`).
    pub extra_texts: Vec<(String, String)>,
    /// Explicit `LoadAfterIds` entries merged with the inferred ones.
    pub load_after_ids: Vec<String>,
    /// Explicit `ModDependencies` entries merged with the inferred ones.
    pub mod_dependencies: Vec<String>,
    /// Infer `LoadAfterIds`/`ModDependencies` from other mods (default true).
    pub detect_dependencies: bool,
}

impl Default for ModInfoRequest {
    fn default() -> Self {
        Self {
            mod_name: None,
            author: None,
            mod_id: None,
            version: None,
            file_name: None,
            dictionary: None,
            extra_texts: Vec::new(),
            load_after_ids: Vec::new(),
            mod_dependencies: Vec::new(),
            detect_dependencies: true,
        }
    }
}

/// Default `Version` string of `MAKEJSON` (68448).
/// The original wrote `"1"`; the port writes three numbers
/// (`MAJOR.Minor.patch`). Reading accepts two numbers as well, as many real
/// mods have them.
pub const MODINFO_VERSION: &str = "1.0.0";

/// Whether `version` is a valid modinfo version: three numbers
/// (`MAJOR.Minor.patch`); two numbers are accepted as well, as many real mods
/// have them.
pub(super) fn valid_modinfo_version(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    (parts.len() == 2 || parts.len() == 3)
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn clean_mod_id_part(text: &str) -> String {
    let mut out = String::new();
    for letter in text.chars() {
        if letter.is_ascii_alphanumeric() || letter == '-' {
            out.push(letter.to_ascii_lowercase());
        } else if letter == '_' || letter.is_whitespace() {
            if !out.ends_with('_') && !out.is_empty() {
                out.push('_');
            }
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    out.trim_matches('_').to_owned()
}

fn fnv1a32(bytes: &[u8]) -> u32 {
    let mut hash = 0x811c_9dc5u32;
    for &byte in bytes {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// Build the `modinfo.json` model from an `assets.xml` document (`MAKEJSON`,
/// 68444–68538).
///
/// The original read `//Standard/GUID` (every `Standard/GUID` descendant, in
/// document order) and `//Asset/Template`, resolved each GUID with `TEXTFORID`,
/// appended the localized texts of all GUIDs whose text differs from the GUID
/// to `$DESCRIPTION`, and appended `_<guid>` to `$MODID` for the same GUIDs.
/// `$CATEGORY` is the comma-joined list of asset templates in document order.
///
/// Fixes: GUIDs are de-duplicated (a repeated GUID no longer adds its text and
/// suffix twice), empty templates are skipped, and a document without any
/// `Standard/GUID` is a structured error instead of silently skipping the
/// file.  Duplicate templates are preserved because the original (and the
/// shipped `zzzTrigger/modinfo.Json`, `"TownhallItem,Trigger,Trigger"`) lists
/// one entry per asset.
pub fn build_modinfo(
    assets_xml: &str,
    mod_name: &str,
    author: &str,
    dictionary: &GameTextDictionary,
    version: &str,
) -> Result<ModInfo, ExportError> {
    let document = Document::parse(assets_xml)?;
    build_modinfo_from_document(&document, mod_name, author, dictionary, version, None)
}

pub(super) fn build_modinfo_from_document(
    document: &Document,
    mod_name: &str,
    author: &str,
    dictionary: &GameTextDictionary,
    version: &str,
    mod_id_override: Option<&str>,
) -> Result<ModInfo, ExportError> {
    if document.root_element().is_none() {
        return Err(ExportError::InvalidInput(
            "assets.xml has no root element".to_owned(),
        ));
    }
    let mut templates: Vec<String> = Vec::new();
    for asset in document.descendants_named(document.root(), "Asset") {
        if let Some(template) = child_text(document, asset, "Template")
            && !template.is_empty()
        {
            templates.push(template);
        }
    }
    let category = if templates.is_empty() {
        None
    } else {
        Some(templates.join(","))
    };

    let mut guids: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for raw in standard_guids_in_document(document) {
        let key = normalize_guid_text(&raw);
        if key.is_empty() {
            continue;
        }
        if seen.insert(key) {
            guids.push(raw);
        }
    }
    if guids.is_empty() {
        return Err(ExportError::InvalidInput(
            "assets.xml has no Standard/GUID elements for MAKEJSON".to_owned(),
        ));
    }

    let overridden = mod_id_override
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned);
    let mut mod_id = overridden.clone().unwrap_or_else(|| {
        let mut id = String::from("modtool");
        let clean = clean_mod_id_part(mod_name);
        if !clean.is_empty() {
            id.push('_');
            id.push_str(&clean);
        } else {
            id.push_str(&format!("_x{:08x}", fnv1a32(mod_name.as_bytes())));
        }
        id
    });
    let mut description_parts: Vec<String> = Vec::new();
    for guid in &guids {
        let text = dictionary.text_for_id(guid);
        if text != *guid {
            if overridden.is_none() {
                mod_id.push('_');
                mod_id.push_str(guid);
            }
            description_parts.push(text);
        }
    }
    let description = if description_parts.is_empty() {
        None
    } else {
        Some(description_parts.join(","))
    };

    Ok(ModInfo {
        version: version.to_owned(),
        mod_id,
        incompatible_ids: Vec::new(),
        mod_dependencies: None,
        load_after_ids: Vec::new(),
        category: ModInfoLanguageMap::uniform(category),
        mod_name: ModInfoLanguageMap::uniform(mod_name.to_owned()),
        description: ModInfoLanguageMap::uniform(description),
        known_issues: None,
        dlc_dependencies: None,
        creator_name: author.to_owned(),
        creator_contact: None,
        image: None,
    })
}

/// Write a `modinfo.json` into `mod_dir`; the file name must be a single safe
/// path component (the original concatenated `modinfo.json` directly).
pub fn write_modinfo_file(
    mod_dir: &Path,
    info: &ModInfo,
    file_name: &str,
) -> Result<ModInfoReport, ExportError> {
    let name = if file_name.trim().is_empty() {
        MODINFO_FILE_NAME
    } else {
        file_name.trim()
    };
    let safe = safe_relative(name, name)?;
    if safe.components().len() != 1 {
        return Err(ExportError::UnsafePath {
            path: name.to_owned(),
            reason: "modinfo file name must be a single path component".to_owned(),
        });
    }
    let path = mod_dir.join(safe.as_path());
    let json = info.to_json()?;
    write_atomic(&path, json.as_bytes())?;
    Ok(ModInfoReport {
        path,
        info: info.clone(),
        bytes: json.len(),
    })
}
