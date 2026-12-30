//! Mod-folder packaging shared by the editors (`CREATEMOD`, `SAVELANGUAGES` /
//! `SAVELANGUAGE`, `SAVEMODTOOLDATA`, updated Anno Mod Loader `modinfo.json`).
//!
//! Source mapping (`_research/autoit/AssetEditor.decoded.au3`):
//!
//! * `SAVELANGUAGES` 53899–53907 + `SAVELANGUAGE` 53908–53958: for every file
//!   in `$G_LANGUAGE_TEXTFILES` (`38954`) writes
//!   `data/config/gui/texts_<lang>.xml` as a ModOps document adding `<Text>`
//!   entries (`GUID` + `Text`) to `/TextExport/Texts`; only GUIDs in the mod
//!   range (`$G_BASEGUIDLOWEST` = `1400000000`) are written.
//! * `CREATEMODTAG` 69447–69461: `modtool.tag` (`[ModTool]`, content type,
//!   `GUIDs used:` + one GUID per line); `CREATEMOD` writes the mod folder
//!   with `data/config/export/main/asset/assets.xml` and `modtool.desc`.
//! * Updated Anno Mod Loader (<https://jakobharder.github.io/anno-mod-loader/>):
//!   `modinfo.json` (Anno 1800) placed at the mod root alongside the legacy
//!   metadata, validated before writing.
//!
//! The interactive `CREATEMOD` dialog (F14) is ported in `createmod_ui.rs`
//! (`CreateModDialog` / `open_create_mod`) and calls [`package_mod`] with the
//! already-produced ModOps XML, metadata and language entries; the same
//! function is used by `effectlist_ui.rs`, `research_app.rs` and tests.
//! Nothing here starts processes or touches files outside the chosen target
//! root / single mod folder.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_mods::{
    CompatSeverity, MODINFO_FILE, ModInfo, ModMetadata, ModOpsDocument, check_anno_1800,
};

/// `$G_ASSETXML` — compiled/generated asset patches path inside a mod.
pub const ASSETS_XML_RELATIVE_PATH: &str = "data/config/export/main/asset/assets.xml";
/// `data/config/gui/` — localization files (Anno 1800 mod loader path).
pub const TEXTS_RELATIVE_DIR: &str = "data/config/gui";
/// Legacy ModTool tag sidecar.
pub const MODTOOL_TAG_FILE: &str = "modtool.tag";
/// Legacy ModTool description sidecar.
pub const MODTOOL_DESC_FILE: &str = "modtool.desc";
/// `$G_BASEGUIDLOWEST` (38958).
pub const MOD_GUID_BASE: u32 = 1_400_000_000;

/// `$G_LANGUAGE_TEXTFILES` (38954): every language file written by
/// `SAVELANGUAGES`.
pub const LANGUAGE_TEXT_FILES: [&str; 11] = [
    "texts_english.xml",
    "texts_german.xml",
    "texts_french.xml",
    "texts_italian.xml",
    "texts_chinese.xml",
    "texts_japanese.xml",
    "texts_korean.xml",
    "texts_polish.xml",
    "texts_russian.xml",
    "texts_spanish.xml",
    "texts_taiwanese.xml",
];

/// One `<Text>` entry of `SAVELANGUAGE` (new name / description GUID text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEntry {
    pub guid: String,
    pub text: String,
}

impl TextEntry {
    pub fn new(guid: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            guid: guid.into(),
            text: text.into(),
        }
    }
}

fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Entries actually written by `SAVELANGUAGE`: GUIDs in the mod range
/// (`>= 1400000000`) and non-empty text.
pub fn mod_text_entries(entries: &[TextEntry]) -> Vec<&TextEntry> {
    entries
        .iter()
        .filter(|entry| {
            !entry.text.is_empty()
                && entry
                    .guid
                    .trim()
                    .parse::<u64>()
                    .is_ok_and(|guid| guid >= u64::from(MOD_GUID_BASE))
        })
        .collect()
}

/// `SAVELANGUAGE` ModOps body (53913–53955): `<ModOps>` with one
/// `Type="add" Path="/TextExport/Texts"` operation containing the new
/// `<Text>` entries. Returns `None` when no mod-range entry exists (the
/// original still writes an empty operation; callers skip empty files).
pub fn texts_modops_xml(entries: &[TextEntry]) -> Option<String> {
    let selected = mod_text_entries(entries);
    if selected.is_empty() {
        return None;
    }
    let mut xml = String::new();
    xml.push_str("<ModOps>\n");
    xml.push_str("  <ModOp Type=\"add\" Path=\"/TextExport/Texts\">\n");
    for entry in selected {
        xml.push_str("\t\t<Text>\n");
        xml.push_str(&format!(
            "\t\t\t<GUID>{}</GUID>\n",
            escape_xml(entry.guid.trim())
        ));
        xml.push_str(&format!("\t\t\t<Text>{}</Text>\n", escape_xml(&entry.text)));
        xml.push_str("\t\t</Text>\n");
    }
    xml.push_str("\t</ModOp>\n");
    xml.push_str("</ModOps>\n");
    Some(xml)
}

/// Validate a mod folder name (`$MODNAME` used as a single directory under the
/// mods target). Mirrors the safety rules of the mod store / extension.
pub fn sanitize_mod_folder_name(name: &str) -> Result<String, String> {
    if name.trim().is_empty() {
        return Err("mod folder name must not be empty".to_owned());
    }
    if name != name.trim() {
        return Err(format!(
            "mod folder name {name:?} must not start or end with whitespace"
        ));
    }
    let trimmed = name;
    if trimmed == "." || trimmed == ".." {
        return Err(format!(
            "mod folder name {name:?} is not a valid directory name"
        ));
    }
    let invalid = |ch: char| {
        ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
    };
    if trimmed.chars().any(invalid) {
        return Err(format!(
            "mod folder name {name:?} contains path or reserved characters"
        ));
    }
    if trimmed.starts_with('.') || trimmed.starts_with('-') {
        return Err(format!(
            "mod folder name {name:?} must not start with '.' or '-'"
        ));
    }
    if trimmed.ends_with('.') || trimmed.ends_with(' ') {
        return Err(format!(
            "mod folder name {name:?} must not end with '.' or space"
        ));
    }
    let stem = trimmed
        .split('.')
        .next()
        .unwrap_or(trimmed)
        .to_ascii_uppercase();
    let reserved = stem == "CON"
        || stem == "PRN"
        || stem == "AUX"
        || stem == "NUL"
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        return Err(format!(
            "mod folder name {name:?} is a reserved Windows name"
        ));
    }
    Ok(trimmed.to_owned())
}

/// Validate an editor-exported ModOps document before writing it to disk.
/// Parse/ModOps errors are fatal; Anno 1800 compatibility findings are
/// returned as notes for the export confirmation.
pub fn validate_export_modops(xml: &str) -> Result<Vec<String>, String> {
    let document = ModOpsDocument::parse(xml)
        .map_err(|error| format!("generated ModOps XML is invalid: {error}"))?;
    if document.has_errors() {
        let issues: Vec<_> = document.errors().cloned().collect();
        return Err(format!(
            "generated ModOps XML has errors: {}",
            modtool_mods::summarize_issues(&issues)
        ));
    }
    Ok(check_anno_1800(&document)
        .into_iter()
        .map(|finding| {
            let level = match finding.severity {
                CompatSeverity::Error => "error",
                CompatSeverity::Warning => "warning",
            };
            format!(
                "Anno 1800 ModOps lint {level} [{}]: {}: {}",
                finding.code, finding.location, finding.message
            )
        })
        .collect())
}

/// Inputs for [`package_mod`].
pub struct ModPackageRequest<'a> {
    /// Target directory that receives the mod folder (`$GGTARGET`, usually
    /// `new_mods`).
    pub target_root: &'a Path,
    /// Single folder name under `target_root`.
    pub folder_name: &'a str,
    /// `modtool.tag` content type (e.g. `Product`, `Vehicle`, `Item`).
    pub content_type: &'a str,
    /// Optional `modtool.desc` body.
    pub description: Option<&'a str>,
    /// Complete `<ModOps>` document for `assets.xml`.
    pub assets_xml: &'a str,
    /// `SAVELANGUAGES` entries (new name/description GUID texts).
    pub texts: &'a [TextEntry],
    /// Updated Anno Mod Loader metadata (`modinfo.json`) when supplied.
    pub modinfo: Option<&'a ModInfo>,
    /// Replace an existing folder of the same name inside `target_root`.
    pub overwrite: bool,
}

/// What [`package_mod`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackagedMod {
    pub folder: PathBuf,
    /// Mod-relative paths written (sorted).
    pub files: Vec<String>,
    /// Non-fatal notes (compat lint findings, skipped texts, missing modinfo).
    pub notes: Vec<String>,
}

/// Package a complete mod folder under `target_root/<folder_name>`.
pub fn package_mod(request: &ModPackageRequest<'_>) -> Result<PackagedMod, String> {
    let folder_name = sanitize_mod_folder_name(request.folder_name)?;
    let metadata = ModMetadata::new(request.content_type.to_owned());
    if let Some(description) = request.description {
        let _ = description;
    }
    let metadata = if let Some(description) = request.description {
        metadata.with_description(description.to_owned())
    } else {
        metadata
    };
    metadata.validate().map_err(|error| error.to_string())?;
    if let Some(modinfo) = request.modinfo {
        modinfo.validate().map_err(|error| error.to_string())?;
    }

    // Validate assets.xml (ModOps parse + errors) before touching disk.
    let document = ModOpsDocument::parse(request.assets_xml)
        .map_err(|error| format!("assets.xml is not valid ModOps XML: {error}"))?;
    if document.has_errors() {
        return Err(format!(
            "assets.xml has ModOps errors: {}",
            modtool_mods::summarize_issues(
                document.errors().cloned().collect::<Vec<_>>().as_slice()
            )
        ));
    }
    let mut notes = Vec::new();
    for finding in check_anno_1800(&document) {
        let level = match finding.severity {
            CompatSeverity::Error => "error",
            CompatSeverity::Warning => "warning",
        };
        notes.push(format!(
            "Anno 1800 ModOps {level} [{}]: {}: {}",
            finding.code, finding.location, finding.message
        ));
    }

    let root = request.target_root;
    fs::create_dir_all(root)
        .map_err(|error| format!("cannot create {}: {error}", root.display()))?;
    let folder = root.join(&folder_name);
    if folder.exists() {
        if !request.overwrite {
            return Err(format!(
                "mod folder already exists: {} (use overwrite to replace it)",
                folder.display()
            ));
        }
        if folder.is_dir() {
            fs::remove_dir_all(&folder)
                .map_err(|error| format!("cannot replace {}: {error}", folder.display()))?;
        } else {
            fs::remove_file(&folder)
                .map_err(|error| format!("cannot replace {}: {error}", folder.display()))?;
        }
    }

    let mut files: Vec<String> = Vec::new();
    let write = |relative: &str, bytes: &[u8], files: &mut Vec<String>| -> Result<(), String> {
        let destination = folder.join(relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
        fs::write(&destination, bytes)
            .map_err(|error| format!("cannot write {}: {error}", destination.display()))?;
        files.push(relative.to_owned());
        Ok(())
    };

    // 1. assets.xml (ModOps patches).
    write(
        ASSETS_XML_RELATIVE_PATH,
        request.assets_xml.as_bytes(),
        &mut files,
    )?;
    // 2. legacy modtool.tag / modtool.desc (CREATEMODTAG / CREATEMOD).
    let mut guids = document.standard_guids().to_vec();
    guids.sort_by_key(|guid| u32::from(*guid));
    guids.dedup();
    write(
        MODTOOL_TAG_FILE,
        metadata.tag_contents(&guids).as_bytes(),
        &mut files,
    )?;
    if let Some(description) = metadata.desc_contents() {
        write(MODTOOL_DESC_FILE, description.as_bytes(), &mut files)?;
    }
    // 3. updated Anno Mod Loader metadata.
    if let Some(modinfo) = request.modinfo {
        let json = modinfo
            .to_json_string()
            .map_err(|error| error.to_string())?;
        write(MODINFO_FILE, json.as_bytes(), &mut files)?;
    } else {
        notes.push(
            "modinfo.json not written (legacy ModTool folder; optional for manually installed Anno 1800 mods, required for mod.io/collection folders)"
                .to_owned(),
        );
    }
    // 4. language files (SAVELANGUAGES).
    match texts_modops_xml(request.texts) {
        Some(texts_xml) => {
            for file in LANGUAGE_TEXT_FILES {
                let relative = format!("{TEXTS_RELATIVE_DIR}/{file}");
                write(&relative, texts_xml.as_bytes(), &mut files)?;
            }
        }
        None => {
            if !request.texts.is_empty() {
                notes.push(
                    "no texts_<lang>.xml written: SAVELANGUAGE only writes GUIDs in the mod range (>= 1400000000) with non-empty text"
                        .to_owned(),
                );
            }
        }
    }
    files.sort();
    Ok(PackagedMod {
        folder,
        files,
        notes,
    })
}
