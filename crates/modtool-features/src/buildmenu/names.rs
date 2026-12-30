//! Names, icons and numbers of game objects.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use super::*;

/// AutoIt `Int()`-like numeric conversion: leading whitespace is ignored, a
/// decimal prefix is parsed and anything else yields `0`.
pub fn guid_number(raw: &str) -> u64 {
    let trimmed = raw.trim();
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().unwrap_or(0)
}

/// Canonical decimal spelling used for file lookups (`String(Int($ID))` for
/// numeric GUIDs).  Non-numeric identifiers are returned trimmed.
pub fn normalize_guid(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        let number = trimmed.trim_start_matches('0');
        if number.is_empty() {
            "0".to_owned()
        } else {
            number.to_owned()
        }
    } else {
        trimmed.to_owned()
    }
}

/// `TEXTFORID` (44854–44868): dictionary lookup with `&amp;` unescaping.
///
/// Unknown GUIDs are returned unchanged (matching the GUI fallback), except
/// `"0"`/empty which return an empty string.
#[derive(Debug, Clone, Default)]
pub struct NameTable {
    names: HashMap<String, String>,
}

impl NameTable {
    /// Empty dictionary.
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a dictionary from `(GUID, text)` pairs.
    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let mut table = Self::new();
        for (key, value) in pairs {
            table.insert(key, value);
        }
        table
    }

    /// Add or replace a `GUID -> text` entry.
    pub fn insert(&mut self, guid: impl Into<String>, text: impl Into<String>) {
        self.names.insert(guid.into(), text.into());
    }

    /// Raw dictionary text without `&amp;` unescaping.
    pub fn get(&self, guid: &str) -> Option<&str> {
        self.names.get(guid).map(String::as_str)
    }

    /// `TEXTFORID($ID)`: dictionary text (with `&amp;` → `&`), else the GUID
    /// itself; `"0"` and empty return `""`.
    pub fn text_for_id(&self, guid: &str) -> String {
        if guid.is_empty() {
            return String::new();
        }
        if let Some(text) = self.names.get(guid) {
            return text.replace("&amp;", "&");
        }
        if guid == "0" {
            String::new()
        } else {
            guid.to_owned()
        }
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// True when the dictionary is empty.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// `$ODICTICONS`: GUID → icon path (`DICTITEM($ODICTICONS, $ID)`).
///
/// `ICONFORID` (44885–44891) returns the mapped path, or the GUID itself when
/// the dictionary has no entry.  `LOADMENU`/`BMLOAD` use the existence test
/// `ICONFORID($VAL) = $VAL` to drop menu entries without an icon.
#[derive(Debug, Clone, Default)]
pub struct IconTable {
    icons: HashMap<String, String>,
}

impl IconTable {
    /// Empty icon dictionary.
    pub fn new() -> Self {
        Self::default()
    }

    /// Build from `(GUID, path)` pairs.
    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let mut table = Self::new();
        for (guid, path) in pairs {
            table.insert(guid, path);
        }
        table
    }

    /// Add or replace an icon entry.
    pub fn insert(&mut self, guid: impl Into<String>, path: impl Into<String>) {
        self.icons.insert(guid.into(), path.into());
    }

    /// True when the GUID has an entry (dictionary existence, not file existence).
    pub fn contains(&self, guid: &str) -> bool {
        self.icons.contains_key(guid)
    }

    /// Raw dictionary path, if any (`DICTITEM` returns `""` when missing).
    pub fn raw(&self, guid: &str) -> Option<&str> {
        self.icons.get(guid).map(String::as_str)
    }

    /// `ICONFORID`: mapped path, or the GUID itself when absent.
    pub fn icon_for_id(&self, guid: &str) -> String {
        self.icons
            .get(guid)
            .cloned()
            .unwrap_or_else(|| guid.to_owned())
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.icons.len()
    }

    /// True when the dictionary is empty.
    pub fn is_empty(&self) -> bool {
        self.icons.is_empty()
    }
}

/// `CLEANSTRING($NAME)` (44131) with its default `$LOW = 1`.
pub fn clean_string(name: &str) -> String {
    crate::editors::clean_string(name, 1)
}

pub(super) fn validate_token(value: &str, what: &str) -> Result<String, BuildMenuError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(BuildMenuError::Invalid(format!("{what} must not be empty")));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err(BuildMenuError::Invalid(format!(
            "{what} contains unsupported characters: {value:?}"
        )));
    }
    Ok(trimmed.to_owned())
}

pub(super) fn validate_safe_relative(icon_relative: &str) -> Result<PathBuf, BuildMenuError> {
    let normalized = icon_relative.replace('\\', "/");
    let path = Path::new(&normalized);
    if normalized.is_empty() || path.is_absolute() {
        return Err(BuildMenuError::Invalid(format!(
            "icon path must be a non-empty relative path: {icon_relative:?}"
        )));
    }
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => {
                return Err(BuildMenuError::Invalid(format!(
                    "icon path escapes the mod folder: {icon_relative:?}"
                )));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(BuildMenuError::Invalid(format!(
            "icon path is empty after normalization: {icon_relative:?}"
        )));
    }
    Ok(clean)
}

/// Strip `@ScriptDir & "\modgraphics\"` from an icon dictionary entry and
/// write `/` like the game's own `IconFilename` (the original leaves `\`).
pub fn strip_modgraphics_prefix(layout: &BuildMenuLayout, raw: &str) -> String {
    let normalized = raw.replace('\\', "/");
    let prefix = layout
        .modgraphics_dir()
        .to_string_lossy()
        .replace('\\', "/");
    normalized
        .strip_prefix(&prefix)
        .map(|rest| rest.trim_start_matches('/'))
        .or_else(|| {
            // An icon in the shipped ModTool folder.
            let at = normalized.find("/modgraphics/data/")?;
            Some(&normalized[at + "/modgraphics/".len()..])
        })
        .unwrap_or(&normalized)
        .to_owned()
}
