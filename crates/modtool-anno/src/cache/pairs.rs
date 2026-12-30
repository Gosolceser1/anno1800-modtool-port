//! Text pairs that keep their order (`Dictionary<string, string>`).

use super::*;

/// Insertion-ordered `string -> string` map used for `inCacheDict` and
/// `outCacheDict`. The values are semicolon-joined GUID lists.
///
/// The original program de-duplicated list entries with `String.Contains`,
/// which drops distinct GUIDs that happen to be substrings (for example `"10"`
/// is skipped when `"100"` is already present). This implementation uses exact
/// token (set) semantics and supports replacing/removing entries so a later
/// definition of the same asset does not leave stale production links behind.
#[derive(Debug, Clone, Default, Serialize)]
pub struct OrderedPairs {
    pub(super) entries: Vec<(String, String)>,
    #[serde(skip)]
    index: HashMap<String, usize>,
}

impl OrderedPairs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.index
            .get(key)
            .map(|&position| self.entries[position].1.as_str())
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entries in insertion order.
    pub fn entries(&self) -> &[(String, String)] {
        &self.entries
    }

    /// Keys in insertion order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(key, _)| key.as_str())
    }

    /// Insert or replace a value.
    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let key = key.into();
        let value = value.into();
        if let Some(&position) = self.index.get(&key) {
            self.entries[position].1 = value;
        } else {
            self.index.insert(key.clone(), self.entries.len());
            self.entries.push((key, value));
        }
    }

    /// Append `piece` to the semicolon-separated value of `key` unless the
    /// exact token is already present. The original used `String.Contains`
    /// here (decompiled lines 843-873 for outputs and 857-890 for inputs),
    /// which mis-deduplicated substring GUIDs; the Rust port compares exact
    /// `;`-separated tokens instead.
    pub fn add_piece(&mut self, key: &str, piece: &str) {
        if let Some(&position) = self.index.get(key) {
            let value = &mut self.entries[position].1;
            if !value.split(';').any(|token| token == piece) {
                value.push(';');
                value.push_str(piece);
            }
        } else {
            self.index.insert(key.to_owned(), self.entries.len());
            self.entries.push((key.to_owned(), piece.to_owned()));
        }
    }

    /// Remove `key` and return its value.
    pub fn remove(&mut self, key: &str) -> Option<String> {
        let position = self.index.remove(key)?;
        let (_, value) = self.entries.remove(position);
        // Re-index the entries after the removed position.
        for (offset, (entry_key, _)) in self.entries.iter().enumerate().skip(position) {
            self.index.insert(entry_key.clone(), offset);
        }
        Some(value)
    }

    /// Remove the exact token `piece` from every value (used before adding the
    /// current outputs of a building, so an overridden asset does not remain a
    /// stale producer of its old products). Entries whose value becomes empty
    /// are dropped.
    pub fn remove_value_token(&mut self, piece: &str) {
        let mut changed = false;
        for (_, value) in &mut self.entries {
            let tokens: Vec<&str> = value.split(';').filter(|token| *token != piece).collect();
            let joined = tokens.join(";");
            if joined != *value || joined.is_empty() {
                *value = joined;
                changed = true;
            }
        }
        if changed {
            let removed_keys: Vec<String> = self
                .entries
                .iter()
                .filter(|(_, value)| value.is_empty())
                .map(|(key, _)| key.clone())
                .collect();
            if !removed_keys.is_empty() {
                self.entries.retain(|(key, _)| !removed_keys.contains(key));
                self.index.clear();
                for (position, (key, _)) in self.entries.iter().enumerate() {
                    self.index.insert(key.clone(), position);
                }
            }
        }
    }
}
