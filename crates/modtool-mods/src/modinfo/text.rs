//! Texts in several languages

use super::*;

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

pub(super) fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}
