//! Anno Mod Loader `modinfo.json` support (Anno 1800).
//!
//! The built-in Anno 1800 mod loader documents its mod metadata, loading order
//! and XML patch syntax at <https://jakobharder.github.io/anno-mod-loader/>
//! (2026 revision, audited 2026-12-29; see `_research/validation/modinfo_guidranges.md`).
//!
//! Relevant facts for the ModTool port (Anno 1800):
//!
//! * Manually installed Anno 1800 mods can load without `modinfo.json`
//!   (legacy ModTool folders keep working), but `modinfo.json`/`modinfo.jsonc`
//!   is required for mod.io mods, collection sub-folders and the `annomod`
//!   CLI checks. The file must be UTF-8 without comments for the game loader;
//!   `annomod check` reports non-UTF-8 metadata as a warning and skips the
//!   metadata-dependent checks.
//! * Mandatory for 1800: `ModID`, `Version` (three numbers `MAJOR.Minor.patch`;
//!   reading accepts two as well, as many real mods have them),
//!   `Category` and `ModName`, both localized objects containing `English`.
//!   `Anno: 7` is optional but recommended for tool support.
//! * Loading order: mods load in two phases. `LoadAfterIds` lists ModIDs
//!   that must load before this mod. `"*"` in `LoadAfterIds` marks a
//!   late-phase mod (only late-phase mods can depend on other late-phase
//!   mods). Requiring a mod via `ModDependencies` does not set loading order.
//! * `DeprecateIds` and `IncompatibleIds` are informational warnings; DLC
//!   requirements use `DLCDependencies` with `Dependant` values `required`,
//!   `partly` or `atLeastOneRequired`. `DLCDependencies` does not set loading
//!   order. Invalid DLC declarations (unknown DLC identifier, invalid
//!   `Dependant`, broken shape) are *warnings* in `annomod check`, not fatal
//!   metadata errors.
//! * Localized objects use the 1800 language keys `English`, `French`,
//!   `German`, `Italian`, `Japanese`, `Korean`, `Polish`, `Russian`,
//!   `Spanish`, `Chinese` (Simplified) and `Taiwanese` (Traditional).
//!   `ChineseSimplified`, `ChineseTraditional` and `Brazilian` are Anno 117
//!   keys and are rejected for Anno 1800.
//! * Optional metadata: `Description`, `CreatorName`, `CreatorContact`,
//!   `KnownIssues`, `ModioResourceId`, `GuidRanges` and the deprecated
//!   `Image`. `CreatorName` is required by `annomod check` when adding assets
//!   (an `<Asset>` definition with `GUID` and `Template`/`BaseAssetGUID`).
//! * Authoring settings for VS Code and `annomod build` live in
//!   `Development`: `{ "Dependencies": [], "DeployPath": "${annoMods}/${modName}",
//!   "Bundle": [] }`. The deprecated top-level aliases `OptionalDependencies`,
//!   `out` and `bundle` are accepted on input and merged into
//!   [`Development`] (current fields win); serialization always emits the
//!   canonical `Development` object and never the deprecated aliases.
//!   `${modName}` expands to `[Category] ModName` using the English metadata;
//!   `${annoMods}` is the configured mods/output folder
//!   ([`Development::expand_deploy_path`]).
//! * Unknown properties in `modinfo.json` (top-level, `Development`,
//!   `DLCDependencies` entries) are warnings; see [`ModInfo::unknown_fields`].
//! * New assets need GUIDs from the creator's registered range (GUID range
//!   registry). `2001000000–2001009999` is the personal-use range for local
//!   experiments and fails `annomod` publication checks. The legacy ModTool
//!   allocator base `1400000000` is not a registered range.
//!
//! The existing legacy `modtool.tag` / `modtool.desc` generation in
//! [`crate::metadata`] is kept for ModTool 5.5 parity; [`ModInfo`] adds the
//! modern loader metadata alongside it.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

mod check;
mod development;
mod dlc;
mod ranges;
mod text;

pub use development::*;
pub use dlc::*;
pub use ranges::*;
pub use text::*;

/// Top-level metadata file name (Anno 117/1800/2070).
pub const MODINFO_FILE: &str = "modinfo.json";

/// `Anno` value for Anno 1800 (`7`). `8` is Anno 117 and `5` is Anno 2070.
pub const ANNO_1800: u32 = 7;

/// `LoadAfterIds` entry that moves a mod into the late loading phase.
pub const LATE_PHASE_LOAD_AFTER: &str = "*";

/// Anno 1800 localized metadata language keys (2026 docs: `Chinese` is
/// Simplified Chinese, `Taiwanese` is Traditional Chinese; `ChineseSimplified`,
/// `ChineseTraditional` and `Brazilian` are Anno 117-only keys).
pub const ANNO_1800_LANGUAGE_KEYS: [&str; 11] = [
    "English",
    "French",
    "German",
    "Italian",
    "Japanese",
    "Korean",
    "Polish",
    "Russian",
    "Spanish",
    "Chinese",
    "Taiwanese",
];

/// Top-level keys documented for Anno 1800 `modinfo.json` files.
/// `OptionalDependencies`, `out`, `bundle` and `Image` are deprecated but
/// accepted (they are schema properties, so they are not unknown properties).
pub const KNOWN_TOP_LEVEL_FIELDS: [&str; 21] = [
    "Anno",
    "Version",
    "ModID",
    "Category",
    "ModName",
    "Description",
    "CreatorName",
    "CreatorContact",
    "ModDependencies",
    "LoadAfterIds",
    "DeprecateIds",
    "IncompatibleIds",
    "DLCDependencies",
    "KnownIssues",
    "ModioResourceId",
    "GuidRanges",
    "Development",
    "OptionalDependencies",
    "out",
    "bundle",
    "Image",
];

/// Properties documented inside `Development`.
pub const DEVELOPMENT_FIELDS: [&str; 3] = ["Dependencies", "DeployPath", "Bundle"];

/// Properties documented inside a `DLCDependencies` entry.
pub const DLC_DEPENDENCY_FIELDS: [&str; 2] = ["DLC", "Dependant"];

impl DlcDependency {
    pub fn new(dlc: impl Into<String>, dependant: DlcDependant) -> Self {
        Self {
            dlc: dlc.into(),
            dependant,
            raw_dependant: None,
        }
    }
}

impl Development {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Anno 1800 `modinfo.json`.
///
/// Field order follows the documentation; optional empty collections and
/// absent optional strings are omitted from the generated JSON. Deleting the
/// deprecated `OptionalDependencies` / `out` / `bundle` keys is intentional:
/// they are accepted on parse and normalized into [`ModInfo::development`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModInfo {
    /// `Anno`: `7` for Anno 1800. Optional for 1800 but recommended for tools.
    #[serde(rename = "Anno", skip_serializing_if = "Option::is_none")]
    pub anno: Option<u32>,
    /// `Version`: `MAJOR.Minor.patch` (three numbers); reading accepts two
    /// numbers as well, as many real mods have them.
    #[serde(rename = "Version")]
    pub version: String,
    /// `ModID`: unique identifier (e.g. `modname-creatorname`).
    #[serde(rename = "ModID")]
    pub mod_id: String,
    /// `Category`: localized object, mandatory (with `English`).
    #[serde(rename = "Category")]
    pub category: LocalizedText,
    /// `ModName`: localized object, mandatory (with `English`).
    #[serde(rename = "ModName")]
    pub mod_name: LocalizedText,
    /// `Description`: optional localized object.
    #[serde(rename = "Description", skip_serializing_if = "Option::is_none")]
    pub description: Option<LocalizedText>,
    /// `CreatorName`: creator name used for the GUID range registry.
    #[serde(rename = "CreatorName", skip_serializing_if = "Option::is_none")]
    pub creator_name: Option<String>,
    /// `CreatorContact`: contact link, e.g. repository URL.
    #[serde(rename = "CreatorContact", skip_serializing_if = "Option::is_none")]
    pub creator_contact: Option<String>,
    /// `ModDependencies`: required mods and DLCs (does not set load order).
    #[serde(rename = "ModDependencies", skip_serializing_if = "Vec::is_empty")]
    pub mod_dependencies: Vec<String>,
    /// `LoadAfterIds`: ModIDs loaded before this mod; `"*"` = late phase.
    #[serde(rename = "LoadAfterIds", skip_serializing_if = "Vec::is_empty")]
    pub load_after_ids: Vec<String>,
    /// `DeprecateIds`: mods replaced by this mod.
    #[serde(rename = "DeprecateIds", skip_serializing_if = "Vec::is_empty")]
    pub deprecate_ids: Vec<String>,
    /// `IncompatibleIds`: incompatible mods.
    #[serde(rename = "IncompatibleIds", skip_serializing_if = "Vec::is_empty")]
    pub incompatible_ids: Vec<String>,
    /// `DLCDependencies`: DLC requirements (metadata only, not load order).
    #[serde(rename = "DLCDependencies", skip_serializing_if = "Vec::is_empty")]
    pub dlc_dependencies: Vec<DlcDependency>,
    /// `KnownIssues`: localized known-issue texts.
    #[serde(rename = "KnownIssues", skip_serializing_if = "Vec::is_empty")]
    pub known_issues: Vec<LocalizedText>,
    /// `ModioResourceId`: numeric mod.io resource ID.
    #[serde(rename = "ModioResourceId", skip_serializing_if = "Option::is_none")]
    pub modio_resource_id: Option<u64>,
    /// `GuidRanges`: additional authorized reservations for publication checks.
    #[serde(rename = "GuidRanges", skip_serializing_if = "Vec::is_empty")]
    pub guid_ranges: Vec<GuidRangeDeclaration>,
    /// `Development`: VS Code / `annomod build` authoring settings.
    #[serde(rename = "Development", skip_serializing_if = "Option::is_none")]
    pub development: Option<Development>,
    /// `Image`: deprecated base64 image string (preserved for round-trips;
    /// not emitted by the generators).
    #[serde(rename = "Image", skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}

/// Deserialization wire form: adds the deprecated top-level `Development`
/// aliases (`OptionalDependencies`, `out`, `bundle`) which are folded into
/// [`ModInfo::development`].
#[derive(Deserialize)]
struct ModInfoWire {
    #[serde(rename = "Anno", default)]
    anno: Option<u32>,
    #[serde(rename = "Version")]
    version: String,
    #[serde(rename = "ModID")]
    mod_id: String,
    #[serde(rename = "Category")]
    category: LocalizedText,
    #[serde(rename = "ModName")]
    mod_name: LocalizedText,
    #[serde(rename = "Description", default)]
    description: Option<LocalizedText>,
    #[serde(rename = "CreatorName", default)]
    creator_name: Option<String>,
    #[serde(rename = "CreatorContact", default)]
    creator_contact: Option<String>,
    #[serde(
        rename = "ModDependencies",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    mod_dependencies: Vec<String>,
    #[serde(
        rename = "LoadAfterIds",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    load_after_ids: Vec<String>,
    #[serde(
        rename = "DeprecateIds",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    deprecate_ids: Vec<String>,
    #[serde(
        rename = "IncompatibleIds",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    incompatible_ids: Vec<String>,
    #[serde(
        rename = "DLCDependencies",
        default,
        deserialize_with = "deserialize_dlc_dependencies"
    )]
    dlc_dependencies: Vec<DlcDependency>,
    #[serde(
        rename = "KnownIssues",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    known_issues: Vec<LocalizedText>,
    #[serde(rename = "ModioResourceId", default)]
    modio_resource_id: Option<u64>,
    #[serde(rename = "GuidRanges", default)]
    guid_ranges: Vec<GuidRangeDeclaration>,
    #[serde(rename = "Development", default)]
    development: Option<Development>,
    #[serde(rename = "OptionalDependencies", default)]
    optional_dependencies: Option<Vec<String>>,
    #[serde(rename = "out", default)]
    out: Option<String>,
    #[serde(rename = "bundle", default)]
    bundle: Option<Vec<String>>,
    #[serde(rename = "Image", default)]
    image: Option<String>,
}

impl<'de> Deserialize<'de> for ModInfo {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = ModInfoWire::deserialize(deserializer)?;
        let mut development = wire.development;
        if wire.optional_dependencies.is_some() || wire.out.is_some() || wire.bundle.is_some() {
            let dev = development.get_or_insert_with(Development::default);
            // Current `Development` fields take precedence; deprecated
            // aliases fill fields the current object leaves empty/absent.
            if dev.dependencies.is_empty()
                && let Some(dependencies) = wire.optional_dependencies
            {
                dev.dependencies = dependencies;
            }
            if dev.deploy_path.is_none() {
                dev.deploy_path = wire.out;
            }
            if dev.bundle.is_empty()
                && let Some(bundle) = wire.bundle
            {
                dev.bundle = bundle;
            }
        }
        Ok(ModInfo {
            anno: wire.anno,
            version: wire.version,
            mod_id: wire.mod_id,
            category: wire.category,
            mod_name: wire.mod_name,
            description: wire.description,
            creator_name: wire.creator_name,
            creator_contact: wire.creator_contact,
            mod_dependencies: wire.mod_dependencies,
            load_after_ids: wire.load_after_ids,
            deprecate_ids: wire.deprecate_ids,
            incompatible_ids: wire.incompatible_ids,
            dlc_dependencies: wire.dlc_dependencies,
            known_issues: wire.known_issues,
            modio_resource_id: wire.modio_resource_id,
            guid_ranges: wire.guid_ranges,
            development,
            image: wire.image,
        })
    }
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

impl ModInfo {
    /// New Anno 1800 metadata with `Anno: 7`, the mandatory fields and no
    /// optional fields.
    pub fn new(
        mod_id: impl Into<String>,
        version: impl Into<String>,
        category_english: impl Into<String>,
        mod_name_english: impl Into<String>,
    ) -> Self {
        Self {
            anno: Some(ANNO_1800),
            version: version.into(),
            mod_id: mod_id.into(),
            category: LocalizedText::english(category_english),
            mod_name: LocalizedText::english(mod_name_english),
            description: None,
            creator_name: None,
            creator_contact: None,
            mod_dependencies: Vec::new(),
            load_after_ids: Vec::new(),
            deprecate_ids: Vec::new(),
            incompatible_ids: Vec::new(),
            dlc_dependencies: Vec::new(),
            known_issues: Vec::new(),
            modio_resource_id: None,
            guid_ranges: Vec::new(),
            development: None,
            image: None,
        }
    }

    pub fn with_anno(mut self, anno: u32) -> Self {
        self.anno = Some(anno);
        self
    }

    pub fn with_description_english(mut self, text: impl Into<String>) -> Self {
        self.description = Some(LocalizedText::english(text));
        self
    }

    pub fn with_category_translation(mut self, language: &str, text: impl Into<String>) -> Self {
        self.category = self.category.with(language, text);
        self
    }

    pub fn with_mod_name_translation(mut self, language: &str, text: impl Into<String>) -> Self {
        self.mod_name = self.mod_name.with(language, text);
        self
    }

    pub fn with_creator(mut self, creator: impl Into<String>) -> Self {
        self.creator_name = Some(creator.into());
        self
    }

    pub fn with_creator_contact(mut self, contact: impl Into<String>) -> Self {
        self.creator_contact = Some(contact.into());
        self
    }

    pub fn with_mod_dependencies<I, S>(mut self, ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.mod_dependencies = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_load_after_ids<I, S>(mut self, ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.load_after_ids = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_deprecate_ids<I, S>(mut self, ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.deprecate_ids = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_incompatible_ids<I, S>(mut self, ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.incompatible_ids = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_dlc_dependency(mut self, dlc: impl Into<String>, dependant: DlcDependant) -> Self {
        self.dlc_dependencies
            .push(DlcDependency::new(dlc, dependant));
        self
    }

    pub fn with_known_issue_english(mut self, text: impl Into<String>) -> Self {
        self.known_issues.push(LocalizedText::english(text));
        self
    }

    pub fn with_modio_resource_id(mut self, id: u64) -> Self {
        self.modio_resource_id = Some(id);
        self
    }

    pub fn with_guid_ranges(mut self, declarations: Vec<GuidRangeDeclaration>) -> Self {
        self.guid_ranges = declarations;
        self
    }

    pub fn with_development(mut self, development: Development) -> Self {
        self.development = Some(development);
        self
    }

    /// `"*"` in `LoadAfterIds` moves the mod to the late loading phase.
    pub fn is_late_phase(&self) -> bool {
        self.load_after_ids
            .iter()
            .any(|id| id.trim() == LATE_PHASE_LOAD_AFTER)
    }

    /// Serialize as pretty-printed JSON with a trailing newline.
    pub fn to_json_string(&self) -> Result<String, ModInfoError> {
        let mut json = serde_json::to_string_pretty(self)
            .map_err(|error| ModInfoError::Json(error.to_string()))?;
        json.push('\n');
        Ok(json)
    }

    /// Parse `modinfo.json` / `modinfo.jsonc` text (a leading UTF-8 BOM is
    /// ignored and JSONC `//` / `/* */` comments outside strings are stripped).
    /// The caller still has to call [`Self::validate`].
    ///
    /// `DLCDependencies` entries are parsed leniently so invalid DLC
    /// declarations can be reported as warnings by `annomod`-style checks
    /// instead of rejecting the whole file.
    pub fn from_json_str(json: &str) -> Result<Self, ModInfoError> {
        let json = without_jsonc_comments(strip_bom(json));
        serde_json::from_str(&json).map_err(|error| ModInfoError::Json(error.to_string()))
    }

    /// Read and parse a `modinfo.json` file.
    pub fn load(path: &Path) -> Result<Self, ModInfoError> {
        let bytes = std::fs::read(path).map_err(|error| ModInfoError::Io(error.to_string()))?;
        let text = String::from_utf8(bytes).map_err(|_| ModInfoError::NonUtf8)?;
        Self::from_json_str(&text)
    }
}

/// Errors from `modinfo.json` validation or (de)serialization.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ModInfoError {
    #[error("modinfo.json JSON error: {0}")]
    Json(String),
    #[error("modinfo.json I/O error: {0}")]
    Io(String),
    #[error("modinfo.json is not valid UTF-8")]
    NonUtf8,
    #[error("Anno must be {ANNO_1800} for Anno 1800 mods (got {0})")]
    UnsupportedAnno(u32),
    #[error("ModID must not be empty")]
    EmptyModId,
    #[error(
        "Version must have three numbers MAJOR.Minor.patch (two numbers are accepted as well, as many real mods have them) (got {0:?})"
    )]
    InvalidVersion(String),
    #[error("{field} must contain an English entry")]
    MissingEnglish { field: &'static str },
    #[error("{field} has unknown Anno 1800 language key {key:?}")]
    UnknownLanguage { field: &'static str, key: String },
    #[error("{field} contains an empty entry ({key})")]
    EmptyEntry { field: &'static str, key: String },
    #[error("DLCDependencies contains an empty DLC name")]
    EmptyDlc,
    #[error("DLCDependencies contains duplicate DLC {0:?}")]
    DuplicateDlc(String),
    #[error(
        "DLCDependencies entry {dlc:?} has invalid Dependant {value:?}; expected required, partly or atLeastOneRequired"
    )]
    InvalidDlcDependant { dlc: String, value: String },
    #[error("invalid GuidRanges declaration: {0}")]
    InvalidGuidRange(String),
}
