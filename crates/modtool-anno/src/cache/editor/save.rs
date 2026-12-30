//! Writing the cache files.

use super::*;

impl EditorCache {
    /// First half of `saveCache()` (lines 116-149): rebuild `inCache` and
    /// `outCache` from `inCacheDict`/`outCacheDict`.
    ///
    /// Format (clean, consistent):
    /// `<building text> braucht <input1 text>; <input2 text>` and
    /// `<product text> wird produziert von <producer1 text>; <producer2 text>`.
    /// All inputs/producers are listed (the C# only translated the first two
    /// list items) and the trailing `"; "` emitted for single-item entries by
    /// the C# is gone. Untranslated GUIDs fall back to the GUID itself instead
    /// of producing an empty name. Calling this method again rebuilds the
    /// lists instead of appending duplicate lines.
    pub fn prepare_save_lines(&mut self) {
        self.in_cache.clear();
        self.out_cache.clear();
        for (key, value) in self.in_cache_dict.entries().to_vec() {
            let mapping = format!("{key}->{value}");
            let names = self.translated_list(&value);
            let key_text = self.display_id(&key);
            self.in_cache.push(mapping);
            let mut line = format!("{key_text} braucht");
            if !names.is_empty() {
                line.push(' ');
                line.push_str(&names);
            }
            self.in_cache.push(line);
        }
        for (key, value) in self.out_cache_dict.entries().to_vec() {
            let mapping = format!("{key}->{value}");
            let names = self.translated_list(&value);
            let key_text = self.display_id(&key);
            self.out_cache.push(mapping);
            let mut line = format!("{key_text} wird produziert von");
            if !names.is_empty() {
                line.push(' ');
                line.push_str(&names);
            }
            self.out_cache.push(line);
        }
    }

    /// Display name for a cache GUID: translated text, or the GUID itself when
    /// no translation exists.
    fn display_id(&self, guid: &str) -> String {
        let translated = self.translate(guid);
        if translated.is_empty() {
            guid.to_owned()
        } else {
            translated.to_owned()
        }
    }

    /// Join the translated names of a `;`-separated GUID list. Empty tokens
    /// are ignored; untranslated GUIDs fall back to the GUID.
    fn translated_list(&self, value: &str) -> String {
        value
            .split(';')
            .filter(|token| !token.is_empty())
            .map(|token| self.display_id(token))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// Write the eleven `Temp` cache files: UTF-8 without BOM, CRLF, with a
    /// line break at the end.
    pub fn write_cache_files(&self, out_dir: &Path) -> Result<Vec<PathBuf>, CacheError> {
        let names = editor_cache_file_names(&self.language);
        let lists: [&Vec<String>; 11] = [
            &self.text_cache,
            &self.text_original_cache,
            &self.regions_cache,
            &self.skins_cache,
            &self.icon_cache,
            &self.guids_cache,
            &self.in_cache,
            &self.out_cache,
            &self.rarity,
            &self.models_cache,
            &self.models_cfg_cache,
        ];
        fs::create_dir_all(out_dir).map_err(|source| CacheError::io(out_dir, source))?;
        let mut files = Vec::with_capacity(names.len());
        for (name, lines) in names.iter().zip(lists) {
            let path = out_dir.join(name);
            write_line_file(&path, lines)?;
            files.push(path);
        }
        Ok(files)
    }
}
