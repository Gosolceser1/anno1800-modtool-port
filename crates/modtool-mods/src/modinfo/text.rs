//! Texts in several languages

use super::*;

/// A language-keyed object (`Category`, `ModName`, `Description`,
/// `KnownIssues` entries). Serializes as `{ "English": "…", "German": "…" }`;
/// explicit `null` entries are preserved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LocalizedText(pub BTreeMap<String, Option<String>>);

impl LocalizedText {
    /// An object with only `English` (mandatory language key for the required
    /// localized objects).
    pub fn english(text: impl Into<String>) -> Self {
        let mut map = BTreeMap::new();
        map.insert("English".to_owned(), Some(text.into()));
        Self(map)
    }

    /// Add or replace one language entry with text.
    pub fn with(mut self, language: &str, text: impl Into<String>) -> Self {
        self.0.insert(language.to_owned(), Some(text.into()));
        self
    }

    /// Add or replace one language entry with an explicit JSON `null`.
    pub fn with_null(mut self, language: &str) -> Self {
        self.0.insert(language.to_owned(), None);
        self
    }

    /// English text, when present and not null.
    pub fn english_text(&self) -> Option<&str> {
        self.get("English")
    }

    pub fn get(&self, language: &str) -> Option<&str> {
        self.0.get(language).and_then(Option::as_deref)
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

/// Strip JSONC remarks (`// ...` and `/* ... */`) outside quoted strings.
/// Shared by modinfo parsing, `mods check` and the export's dependency
/// inference; the viewer keeps its own copy.
pub fn without_jsonc_comments(text: &str) -> String {
    let (mut found, mut rest) = (String::with_capacity(text.len()), text);
    let mut is_quoted = false;
    while let Some(letter) = rest.chars().next() {
        let remark = match rest {
            _ if is_quoted => None,
            own if own.starts_with("//") => Some(own.find('\n').unwrap_or(own.len())),
            own if own.starts_with("/*") => Some(own.find("*/").map_or(own.len(), |at| at + 2)),
            _ => None,
        };
        let mut takes = letter.len_utf8();
        if let Some(size) = remark {
            rest = &rest[size..];
            continue;
        }
        if is_quoted && letter == '\\' {
            takes += rest[takes..].chars().next().map_or(0, char::len_utf8);
        } else if letter == '"' {
            is_quoted = !is_quoted;
        }
        found.push_str(&rest[..takes]);
        rest = &rest[takes..];
    }
    found
}
