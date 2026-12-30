//! Declared number ranges

use super::*;

/// Personal-use GUID range for local experiments; these GUIDs fail
/// `annomod` publication checks and must be replaced by the creator's
/// registered range before publishing.
pub const PERSONAL_GUID_RANGE: std::ops::RangeInclusive<u32> = 2_001_000_000..=2_001_009_999;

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

/// Whether a GUID is in the documented personal-use range
/// (`2001000000–2001009999`). These GUIDs work for local experiments but
/// fail `annomod` publication checks.
pub fn is_personal_guid(guid: u32) -> bool {
    PERSONAL_GUID_RANGE.contains(&guid)
}
