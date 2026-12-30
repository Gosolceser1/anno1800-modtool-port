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
//! * Mandatory for 1800: `ModID`, `Version` (three numeric parts),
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

/// Top-level metadata file name (Anno 117/1800/2070).
pub const MODINFO_FILE: &str = "modinfo.json";

/// `Anno` value for Anno 1800 (`7`). `8` is Anno 117 and `5` is Anno 2070.
pub const ANNO_1800: u32 = 7;

/// Personal-use GUID range for local experiments; these GUIDs fail
/// `annomod` publication checks and must be replaced by the creator's
/// registered range before publishing.
pub const PERSONAL_GUID_RANGE: std::ops::RangeInclusive<u32> = 2_001_000_000..=2_001_009_999;

/// Legacy ModTool 5.5 allocator base (`$G_BASEGUID`, source line 38957).
/// Kept for legacy parity; it is not a registered creator range under the
/// Anno Mod Loader GUID registry.
pub const LEGACY_MODTOOL_GUID_BASE: u32 = 1_400_000_000;

/// `LoadAfterIds` entry that moves a mod into the late loading phase.
pub const LATE_PHASE_LOAD_AFTER: &str = "*";

/// Default `Development.DeployPath` / `out` value documented by the loader.
pub const DEFAULT_DEVELOPMENT_DEPLOY_PATH: &str = "${annoMods}/${modName}";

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

/// Documented Anno 1800 `DLCDependencies[].DLC` identifiers (24 DLCs).
/// Anno 117 identifiers (`PropheciesOfAsh`, `TheHippodrome`, `DawnOfTheDelta`)
/// are intentionally not accepted for Anno 1800.
pub const ANNO_1800_DLC_IDS: [&str; 24] = [
    "SunkenTreasures",
    "Botanica",
    "ThePassage",
    "Anarchist",
    "Christmas",
    "SeatOfPower",
    "BrightHarvest",
    "LandOfLions",
    "AmusementPark",
    "CityLife",
    "Docklands",
    "Tourism",
    "Highlife",
    "VehicleSkins",
    "PedestrianZone",
    "VibrantCity",
    "SeedsOfChange",
    "EmpireOfTheSkies",
    "NewWorldRising",
    "SeasonalDecorations",
    "IndustryOrnaments",
    "OldTown",
    "DragonGarden",
    "Fiesta",
];

/// Whether `id` is one of the documented Anno 1800 DLC identifiers.
pub fn is_anno_1800_dlc(id: &str) -> bool {
    ANNO_1800_DLC_IDS.contains(&id.trim())
}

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

/// A language-keyed object (`Category`, `ModName`, `Description`,
/// `KnownIssues` entries). Serializes as `{ "English": "…", "German": "…" }`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LocalizedText(pub BTreeMap<String, String>);

impl LocalizedText {
    /// An object with only `English` (mandatory language for every localized
    /// object).
    pub fn english(text: impl Into<String>) -> Self {
        let mut map = BTreeMap::new();
        map.insert("English".to_owned(), text.into());
        Self(map)
    }

    /// Add or replace one language entry.
    pub fn with(mut self, language: &str, text: impl Into<String>) -> Self {
        self.0.insert(language.to_owned(), text.into());
        self
    }

    /// English text, when present.
    pub fn english_text(&self) -> Option<&str> {
        self.0.get("English").map(String::as_str)
    }

    pub fn get(&self, language: &str) -> Option<&str> {
        self.0.get(language).map(String::as_str)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<&str> for LocalizedText {
    fn from(value: &str) -> Self {
        Self::english(value)
    }
}

impl From<String> for LocalizedText {
    fn from(value: String) -> Self {
        Self::english(value)
    }
}

/// `DLCDependencies[].Dependant` (Anno 1800).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DlcDependant {
    /// The listed DLC is required.
    #[serde(rename = "required")]
    Required,
    /// The mod includes content for this DLC but can run without it.
    #[serde(rename = "partly")]
    Partly,
    /// At least one DLC marked this way is required.
    #[serde(rename = "atLeastOneRequired")]
    AtLeastOneRequired,
    /// A value not documented for Anno 1800, kept leniently so
    /// `annomod check` can report an invalid DLC declaration as a warning.
    #[serde(rename = "invalid")]
    Invalid,
}

impl DlcDependant {
    pub const fn as_str(self) -> &'static str {
        match self {
            DlcDependant::Required => "required",
            DlcDependant::Partly => "partly",
            DlcDependant::AtLeastOneRequired => "atLeastOneRequired",
            DlcDependant::Invalid => "invalid",
        }
    }

    /// Whether this is one of the documented `Dependant` values.
    pub const fn is_valid(self) -> bool {
        !matches!(self, DlcDependant::Invalid)
    }
}

impl fmt::Display for DlcDependant {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for DlcDependant {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim() {
            "required" => Ok(DlcDependant::Required),
            "partly" => Ok(DlcDependant::Partly),
            "atLeastOneRequired" => Ok(DlcDependant::AtLeastOneRequired),
            other => Err(format!(
                "unknown DLC Dependant {other:?}; expected required, partly or atLeastOneRequired"
            )),
        }
    }
}

/// One `GuidRanges` entry (Anno 117 & 1800).
///
/// The documented JSON forms are a reservation name string (`"Your Name"`) or
/// a single-entry object mapping a GUID or inclusive range to its reservation
/// name (`{ "1500000000": "Collaborator" }`,
/// `{ "1500000100-1500000199": "Collaborator" }`). Declaration syntax errors
/// are fatal metadata errors (`annomod check`: "Invalid GuidRanges
/// declaration" → Error).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuidRangeDeclaration {
    /// A reservation name looked up in the GUID range registry.
    Name(String),
    /// A single GUID (`start == end`) or inclusive range mapped to a
    /// reservation name.
    Range { start: u32, end: u32, owner: String },
}

impl GuidRangeDeclaration {
    /// Reservation name (`Name` itself, or the mapped owner).
    pub fn owner(&self) -> &str {
        match self {
            GuidRangeDeclaration::Name(name) => name,
            GuidRangeDeclaration::Range { owner, .. } => owner,
        }
    }
}

impl Serialize for GuidRangeDeclaration {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        match self {
            GuidRangeDeclaration::Name(name) => serializer.serialize_str(name),
            GuidRangeDeclaration::Range { start, end, owner } => {
                let key = if start == end {
                    start.to_string()
                } else {
                    format!("{start}-{end}")
                };
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry(&key, owner)?;
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for GuidRangeDeclaration {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct DeclarationVisitor;
        impl<'de> serde::de::Visitor<'de> for DeclarationVisitor {
            type Value = GuidRangeDeclaration;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(
                    "a reservation name string or an object mapping a GUID/range to a reservation name",
                )
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                if value.trim().is_empty() {
                    Err(E::custom("GuidRanges reservation name must not be empty"))
                } else {
                    Ok(GuidRangeDeclaration::Name(value.to_owned()))
                }
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let Some(key) = map.next_key::<String>()? else {
                    return Err(<A::Error as serde::de::Error>::custom(
                        "GuidRanges object must not be empty",
                    ));
                };
                let owner = map.next_value::<String>()?;
                if map.next_key::<serde::de::IgnoredAny>()?.is_some() {
                    return Err(<A::Error as serde::de::Error>::custom(
                        "GuidRanges object entries must contain exactly one GUID/range key",
                    ));
                }
                let owner = owner.trim().to_owned();
                if owner.is_empty() {
                    return Err(<A::Error as serde::de::Error>::custom(
                        "GuidRanges reservation name must not be empty",
                    ));
                }
                let key = key.trim();
                let (start, end) = match key.split_once('-') {
                    Some((left, right)) => (
                        parse_declared_guid(left).ok_or_else(|| {
                            <A::Error as serde::de::Error>::custom(format!(
                                "invalid GuidRanges start GUID {left:?}"
                            ))
                        })?,
                        parse_declared_guid(right).ok_or_else(|| {
                            <A::Error as serde::de::Error>::custom(format!(
                                "invalid GuidRanges end GUID {right:?}"
                            ))
                        })?,
                    ),
                    None => {
                        let guid = parse_declared_guid(key).ok_or_else(|| {
                            <A::Error as serde::de::Error>::custom(format!(
                                "invalid GuidRanges GUID/range key {key:?}"
                            ))
                        })?;
                        (guid, guid)
                    }
                };
                if start > end {
                    return Err(<A::Error as serde::de::Error>::custom(format!(
                        "GuidRanges range start {start} is greater than end {end}"
                    )));
                }
                Ok(GuidRangeDeclaration::Range { start, end, owner })
            }
        }
        deserializer.deserialize_any(DeclarationVisitor)
    }
}

fn parse_declared_guid(value: &str) -> Option<u32> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse::<u32>().ok()
}

/// `DLCDependencies` entry.
///
/// Deserialization is lenient (see [`deserialize_dlc_dependencies`]): an
/// invalid `Dependant` becomes [`DlcDependant::Invalid`] while the raw text is
/// preserved in [`DlcDependency::raw_dependant`] so `annomod check` can report
/// the invalid DLC declaration as a warning instead of failing to parse the
/// whole `modinfo.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DlcDependency {
    /// DLC identifier, e.g. `ThePassage`.
    pub dlc: String,
    /// Whether the DLC is required, partly used, or one of a set.
    pub dependant: DlcDependant,
    /// Raw `Dependant` text when it was not a documented value (lenient parse).
    raw_dependant: Option<String>,
}

impl DlcDependency {
    pub fn new(dlc: impl Into<String>, dependant: DlcDependant) -> Self {
        Self {
            dlc: dlc.into(),
            dependant,
            raw_dependant: None,
        }
    }

    /// Raw `Dependant` value from the file when it was invalid.
    pub fn raw_dependant(&self) -> Option<&str> {
        self.raw_dependant.as_deref()
    }

    /// Whether the DLC identifier is one of the documented Anno 1800 DLCs.
    pub fn is_known_dlc(&self) -> bool {
        is_anno_1800_dlc(&self.dlc)
    }

    fn invalid_entry() -> Self {
        Self {
            dlc: String::new(),
            dependant: DlcDependant::Invalid,
            raw_dependant: Some("<invalid entry>".to_owned()),
        }
    }
}

impl Serialize for DlcDependency {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(2))?;
        map.serialize_entry("DLC", &self.dlc)?;
        let dependant = self
            .raw_dependant
            .as_deref()
            .unwrap_or_else(|| self.dependant.as_str());
        map.serialize_entry("Dependant", dependant)?;
        map.end()
    }
}

impl<'de> Deserialize<'de> for DlcDependency {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(dlc_dependency_from_value(&value))
    }
}

fn dlc_dependency_from_value(value: &serde_json::Value) -> DlcDependency {
    let Some(object) = value.as_object() else {
        return DlcDependency::invalid_entry();
    };
    let dlc = object
        .get("DLC")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let raw = object.get("Dependant").and_then(serde_json::Value::as_str);
    let (dependant, raw_dependant) = match raw {
        Some(text) => match text.parse::<DlcDependant>() {
            Ok(dependant) => (dependant, None),
            Err(_) => (DlcDependant::Invalid, Some(text.to_owned())),
        },
        None => (DlcDependant::Invalid, None),
    };
    DlcDependency {
        dlc,
        dependant,
        raw_dependant,
    }
}

fn deserialize_dlc_dependencies<'de, D>(deserializer: D) -> Result<Vec<DlcDependency>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    let Some(serde_json::Value::Array(items)) = value else {
        // `null` and non-array values are tolerated here; the raw JSON scan
        // (`ModInfo::dlc_declaration_warnings`) reports the invalid shape.
        return Ok(Vec::new());
    };
    Ok(items
        .iter()
        .map(dlc_dependency_from_value)
        .collect::<Vec<_>>())
}

/// `Development` authoring settings (Anno 117 & 1800; used by VS Code and
/// `annomod build`, not by the game loader).
///
/// Current form:
/// `{ "Dependencies": [], "DeployPath": "${annoMods}/${modName}", "Bundle": [] }`.
/// Deprecated aliases `OptionalDependencies`, `out` and `bundle` are merged
/// into this object on parse; serialization emits only the current names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Development {
    /// Mods used for patch analysis and GUID references.
    #[serde(
        rename = "Dependencies",
        default,
        deserialize_with = "deserialize_null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub dependencies: Vec<String>,
    /// Deployment path; default `${annoMods}/${modName}`.
    #[serde(
        rename = "DeployPath",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub deploy_path: Option<String>,
    /// Mod folders or ZIP URLs included as sub-mods during builds.
    #[serde(
        rename = "Bundle",
        default,
        deserialize_with = "deserialize_null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub bundle: Vec<String>,
}

impl Development {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_dependencies<I, S>(mut self, ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.dependencies = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_deploy_path(mut self, path: impl Into<String>) -> Self {
        self.deploy_path = Some(path.into());
        self
    }

    pub fn with_bundle<I, S>(mut self, entries: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.bundle = entries.into_iter().map(Into::into).collect();
        self
    }

    /// Effective deployment path (`${annoMods}/${modName}` when unset).
    pub fn deploy_path_or_default(&self) -> &str {
        self.deploy_path
            .as_deref()
            .unwrap_or(DEFAULT_DEVELOPMENT_DEPLOY_PATH)
    }

    /// Expand `DeployPath` for a build: `${annoMods}` becomes `anno_mods`
    /// (VS Code configured mods folder or `annomod --output`) and `${modName}`
    /// becomes `[Category] ModName` using the English metadata.
    pub fn expand_deploy_path(
        &self,
        anno_mods: &str,
        category_english: &str,
        mod_name_english: &str,
    ) -> String {
        let mod_name = format!("[{category_english}] {mod_name_english}");
        self.deploy_path_or_default()
            .replace("${annoMods}", anno_mods)
            .replace("${modName}", &mod_name)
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
    /// `Version`: `MAJOR.Minor.patch` (three numeric parts).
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

fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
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

    /// Validate the documented Anno 1800 `modinfo.json` rules.
    ///
    /// Returns the first problem found. `Anno`, when present, must be
    /// [`ANNO_1800`]; `Version` needs three numeric parts; localized objects
    /// must include a non-empty `English` entry and only use the Anno 1800
    /// language keys; lists and DLC names must not be empty; DLC names must
    /// not repeat; `Dependant` must be one of the three documented values;
    /// `Development` lists must not contain empty entries; `GuidRanges`
    /// declarations must have a non-empty reservation name and an ordered
    /// range. Unknown DLC identifiers are *not* rejected here: the 2026
    /// `annomod check` contract reports invalid DLC declarations as warnings
    /// (see [`Self::dlc_declaration_warnings`]).
    pub fn validate(&self) -> Result<(), ModInfoError> {
        self.validate_impl(true)
    }

    /// Validate everything except DLC declaration errors (used by
    /// `modtool mods check`, where invalid DLC declarations are warnings).
    pub(crate) fn validate_without_dlc_errors(&self) -> Result<(), ModInfoError> {
        self.validate_impl(false)
    }

    fn validate_impl(&self, include_dlc_errors: bool) -> Result<(), ModInfoError> {
        if let Some(anno) = self.anno
            && anno != ANNO_1800
        {
            return Err(ModInfoError::UnsupportedAnno(anno));
        }
        if self.mod_id.trim().is_empty() {
            return Err(ModInfoError::EmptyModId);
        }
        validate_version(&self.version)?;
        validate_localized("Category", &self.category)?;
        validate_localized("ModName", &self.mod_name)?;
        if let Some(description) = &self.description {
            validate_localized("Description", description)?;
        }
        for issue in &self.known_issues {
            validate_localized("KnownIssues", issue)?;
        }
        validate_id_list("ModDependencies", &self.mod_dependencies)?;
        validate_id_list("LoadAfterIds", &self.load_after_ids)?;
        validate_id_list("DeprecateIds", &self.deprecate_ids)?;
        validate_id_list("IncompatibleIds", &self.incompatible_ids)?;
        if include_dlc_errors {
            let mut seen_dlcs: Vec<&str> = Vec::new();
            for dependency in &self.dlc_dependencies {
                let dlc = dependency.dlc.trim();
                if dlc.is_empty() {
                    return Err(ModInfoError::EmptyDlc);
                }
                if seen_dlcs.contains(&dlc) {
                    return Err(ModInfoError::DuplicateDlc(dlc.to_owned()));
                }
                seen_dlcs.push(dlc);
                if dependency.dependant == DlcDependant::Invalid {
                    return Err(ModInfoError::InvalidDlcDependant {
                        dlc: dlc.to_owned(),
                        value: dependency.raw_dependant.clone().unwrap_or_default(),
                    });
                }
            }
        }
        if let Some(development) = &self.development {
            validate_id_list("Development.Dependencies", &development.dependencies)?;
            validate_id_list("Development.Bundle", &development.bundle)?;
            if let Some(path) = &development.deploy_path
                && path.trim().is_empty()
            {
                return Err(ModInfoError::EmptyEntry {
                    field: "Development.DeployPath",
                    key: "path".to_owned(),
                });
            }
        }
        for declaration in &self.guid_ranges {
            match declaration {
                GuidRangeDeclaration::Name(name) if name.trim().is_empty() => {
                    return Err(ModInfoError::InvalidGuidRange(
                        "reservation name must not be empty".to_owned(),
                    ));
                }
                GuidRangeDeclaration::Range { start, end, owner } => {
                    if owner.trim().is_empty() {
                        return Err(ModInfoError::InvalidGuidRange(
                            "reservation name must not be empty".to_owned(),
                        ));
                    }
                    if start > end {
                        return Err(ModInfoError::InvalidGuidRange(format!(
                            "range start {start} is greater than end {end}"
                        )));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Serialize as pretty-printed JSON with a trailing newline.
    pub fn to_json_string(&self) -> Result<String, ModInfoError> {
        let mut json = serde_json::to_string_pretty(self)
            .map_err(|error| ModInfoError::Json(error.to_string()))?;
        json.push('\n');
        Ok(json)
    }

    /// Parse `modinfo.json` text (a leading UTF-8 BOM is ignored). The caller
    /// still has to call [`Self::validate`].
    ///
    /// `DLCDependencies` entries are parsed leniently so invalid DLC
    /// declarations can be reported as warnings by `annomod`-style checks
    /// instead of rejecting the whole file.
    pub fn from_json_str(json: &str) -> Result<Self, ModInfoError> {
        serde_json::from_str(strip_bom(json)).map_err(|error| ModInfoError::Json(error.to_string()))
    }

    /// Read and parse a `modinfo.json` file.
    pub fn load(path: &Path) -> Result<Self, ModInfoError> {
        let bytes = std::fs::read(path).map_err(|error| ModInfoError::Io(error.to_string()))?;
        let text = String::from_utf8(bytes).map_err(|_| ModInfoError::NonUtf8)?;
        Self::from_json_str(&text)
    }

    /// Top-level JSON keys not documented for Anno 1800 (the loader and the
    /// `annomod` CLI report unknown properties as warnings).
    pub fn unknown_top_level_fields(json: &str) -> Result<Vec<String>, ModInfoError> {
        Ok(Self::unknown_fields(json)?
            .into_iter()
            .filter(|path| !path.contains('.') && !path.contains('['))
            .collect())
    }

    /// Unknown properties anywhere the 2026 modinfo schema disallows them:
    /// top-level keys, `Development` fields and `DLCDependencies[]` entry
    /// fields. Returned paths use dotted/indexed notation
    /// (`FutureField`, `Development.Future`, `DLCDependencies[0].Extra`).
    /// Unknown localized-language keys are reported separately as metadata
    /// errors by [`Self::validate`].
    pub fn unknown_fields(json: &str) -> Result<Vec<String>, ModInfoError> {
        let value: serde_json::Value = serde_json::from_str(strip_bom(json))
            .map_err(|error| ModInfoError::Json(error.to_string()))?;
        let Some(object) = value.as_object() else {
            return Ok(Vec::new());
        };
        let mut unknown = Vec::new();
        for (key, child) in object {
            if !KNOWN_TOP_LEVEL_FIELDS.contains(&key.as_str()) {
                unknown.push(key.clone());
                continue;
            }
            match key.as_str() {
                "Development" => {
                    if let Some(development) = child.as_object() {
                        for field in development.keys() {
                            if !DEVELOPMENT_FIELDS.contains(&field.as_str()) {
                                unknown.push(format!("Development.{field}"));
                            }
                        }
                    }
                }
                "DLCDependencies" => {
                    if let Some(items) = child.as_array() {
                        for (index, item) in items.iter().enumerate() {
                            if let Some(entry) = item.as_object() {
                                for field in entry.keys() {
                                    if !DLC_DEPENDENCY_FIELDS.contains(&field.as_str()) {
                                        unknown.push(format!("DLCDependencies[{index}].{field}"));
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(unknown)
    }

    /// Warnings for invalid DLC declarations in raw `modinfo.json` text
    /// (`annomod check`: "Invalid DLC declaration" → Warning): non-array
    /// `DLCDependencies`, non-object entries, missing/wrong-typed `DLC` or
    /// `Dependant`, unknown Anno 1800 DLC identifiers (including Anno 117-only
    /// DLCs), invalid `Dependant` values, empty DLC names and duplicate DLCs.
    pub fn dlc_declaration_warnings(json: &str) -> Result<Vec<String>, ModInfoError> {
        let value: serde_json::Value = serde_json::from_str(strip_bom(json))
            .map_err(|error| ModInfoError::Json(error.to_string()))?;
        let Some(object) = value.as_object() else {
            return Ok(Vec::new());
        };
        let Some(raw) = object.get("DLCDependencies") else {
            return Ok(Vec::new());
        };
        let mut warnings = Vec::new();
        let items = match raw {
            serde_json::Value::Array(items) => items,
            serde_json::Value::Null => return Ok(warnings),
            _ => {
                warnings.push("DLCDependencies must be an array".to_owned());
                return Ok(warnings);
            }
        };
        let mut seen: Vec<String> = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let Some(entry) = item.as_object() else {
                warnings.push(format!(
                    "DLCDependencies[{index}] must be an object with DLC and Dependant"
                ));
                continue;
            };
            match entry.get("DLC") {
                Some(serde_json::Value::String(text)) => {
                    let dlc = text.trim();
                    if dlc.is_empty() {
                        warnings.push(format!("DLCDependencies[{index}].DLC must not be empty"));
                    } else {
                        if !is_anno_1800_dlc(dlc) {
                            warnings.push(format!(
                                "DLCDependencies[{index}].DLC {dlc:?} is not a documented Anno 1800 DLC identifier"
                            ));
                        }
                        if seen.iter().any(|known| known == dlc) {
                            warnings
                                .push(format!("DLCDependencies[{index}] duplicates DLC {dlc:?}"));
                        } else {
                            seen.push(dlc.to_owned());
                        }
                    }
                }
                Some(_) => warnings.push(format!("DLCDependencies[{index}].DLC must be a string")),
                None => warnings.push(format!("DLCDependencies[{index}] is missing DLC")),
            }
            match entry.get("Dependant") {
                Some(serde_json::Value::String(text))
                    if matches!(
                        text.as_str(),
                        "required" | "partly" | "atLeastOneRequired"
                    ) => {}
                Some(serde_json::Value::String(text)) => warnings.push(format!(
                    "DLCDependencies[{index}].Dependant {text:?} is invalid; expected required, partly or atLeastOneRequired"
                )),
                Some(_) => warnings.push(format!(
                    "DLCDependencies[{index}].Dependant must be a string"
                )),
                None => warnings.push(format!("DLCDependencies[{index}] is missing Dependant")),
            }
        }
        Ok(warnings)
    }
}

fn validate_version(version: &str) -> Result<(), ModInfoError> {
    let parts: Vec<&str> = version.split('.').collect();
    let valid = parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    if valid {
        Ok(())
    } else {
        Err(ModInfoError::InvalidVersion(version.to_owned()))
    }
}

fn validate_localized(field: &'static str, value: &LocalizedText) -> Result<(), ModInfoError> {
    match value.english_text() {
        Some(text) if !text.trim().is_empty() => {}
        _ => return Err(ModInfoError::MissingEnglish { field }),
    }
    for (language, text) in &value.0 {
        if language != "English" && !ANNO_1800_LANGUAGE_KEYS.contains(&language.as_str()) {
            return Err(ModInfoError::UnknownLanguage {
                field,
                key: language.clone(),
            });
        }
        if text.trim().is_empty() {
            return Err(ModInfoError::EmptyEntry {
                field,
                key: language.clone(),
            });
        }
    }
    Ok(())
}

fn validate_id_list(field: &'static str, ids: &[String]) -> Result<(), ModInfoError> {
    if ids.iter().any(|id| id.trim().is_empty()) {
        return Err(ModInfoError::EmptyEntry {
            field,
            key: "list".to_owned(),
        });
    }
    Ok(())
}

/// Whether a GUID is in the documented personal-use range
/// (`2001000000–2001009999`). These GUIDs work for local experiments but
/// fail `annomod` publication checks.
pub fn is_personal_guid(guid: u32) -> bool {
    PERSONAL_GUID_RANGE.contains(&guid)
}

/// Legacy ModTool 5.5 allocator GUIDs are not a reservation by themselves:
/// starting at `1400000000` overlaps registered creator ranges (for example
/// `Pawel Malecki` owns `1400000000–1400099999`). Use
/// [`crate::guidranges::check_new_asset_guids`] with the GUID range registry
/// and the mod's `CreatorName` for publication checks.
pub fn legacy_guid_base_in_registered_range(
    registry: &crate::guidranges::GuidRangeRegistry,
) -> Option<String> {
    registry
        .lookup(LEGACY_MODTOOL_GUID_BASE)
        .map(|range| range.owner.clone())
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
    #[error("Version must have three numeric parts MAJOR.Minor.patch (got {0:?})")]
    InvalidVersion(String),
    #[error("{field} must contain a non-empty English text")]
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
