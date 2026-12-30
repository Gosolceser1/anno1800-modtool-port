//! DLC dependencies

use super::*;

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
    pub(super) raw_dependant: Option<String>,
}

impl DlcDependency {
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

pub(super) fn deserialize_dlc_dependencies<'de, D>(
    deserializer: D,
) -> Result<Vec<DlcDependency>, D::Error>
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
