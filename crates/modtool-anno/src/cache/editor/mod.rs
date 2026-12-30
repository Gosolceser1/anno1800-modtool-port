//! The lists `CreateCache.exe` collects for the editors.

use super::*;

mod clean;
mod integrate;
mod languages;
mod mods;
mod save;

/// Structured editor cache: the ported static fields of `CreateCache` plus the
/// input resources it loaded.
#[derive(Debug, Clone, Default, Serialize)]
pub struct EditorCache {
    pub language: String,
    pub templates: TemplateGroups,
    pub unsupported: Vec<String>,
    /// `globalLang`: GUID -> text (game texts overridden by mod texts).
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub global_lang: HashMap<String, String>,
    /// `inCacheDict`: building GUID -> `;`-joined input product GUIDs.
    pub in_cache_dict: OrderedPairs,
    /// `outCacheDict`: output product GUID -> `;`-joined producer building GUIDs.
    pub out_cache_dict: OrderedPairs,
    /// `modelsCache`: asset GUID -> localized asset name when available.
    pub models_cache: Vec<String>,
    /// `modelsCFGCache`: asset GUID -> `Object/Variations/Item/Filename` value.
    pub models_cfg_cache: Vec<String>,
    /// `skinsCache`: written to `skins.cache` but never populated by the C#.
    pub skins_cache: Vec<String>,
    /// `inCache`: `inputs.cache` lines (mapping + human-readable lines).
    pub in_cache: Vec<String>,
    /// `outCache`: `outputs.cache` lines.
    pub out_cache: Vec<String>,
    pub regions_cache: Vec<String>,
    /// `textOriginalCache`: game texts filtered by `cleanLanguage`.
    pub text_original_cache: Vec<String>,
    /// `textCache`: `texts_<Lang>.cache` lines (file name uses the
    /// `$G_LANG_NAMES` spelling, e.g. `texts_German.cache`, via
    /// [`editor_cache_file_names`]).
    pub text_cache: Vec<String>,
    pub icon_cache: Vec<String>,
    pub guids_cache: Vec<String>,
    /// `rarity`: `guid->Rarity` lines built by `cleanLanguage`.
    pub rarity: Vec<String>,
    /// Internal key -> line index for `text_cache`, maintained by the cache
    /// methods. Rebuild with [`EditorCache::rebuild_indexes`] if the public
    /// lists are edited directly.
    #[serde(skip)]
    #[doc(hidden)]
    pub text_cache_index: HashMap<String, usize>,
    /// Internal key -> line index for `icon_cache`.
    #[serde(skip)]
    #[doc(hidden)]
    pub icon_cache_index: HashMap<String, usize>,
    /// Internal key -> line index for `regions_cache`.
    #[serde(skip)]
    #[doc(hidden)]
    pub regions_cache_index: HashMap<String, usize>,
    /// Internal key -> line index for `rarity`.
    #[serde(skip)]
    #[doc(hidden)]
    pub rarity_index: HashMap<String, usize>,
}

/// Report returned by [`EditorCache::init_templates`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TemplateLoadReport {
    pub unsupported: usize,
    pub product: usize,
    pub farm: usize,
    pub factory: usize,
    pub item: usize,
    pub vehicle: usize,
    pub public: usize,
    pub skin: usize,
}

/// Context for [`EditorCache::integrate`].
#[derive(Debug, Clone, Copy)]
pub struct IntegrateContext<'a> {
    /// Port of the `isModTool` parameter: emit ModTool-authored ModOp files.
    pub is_mod_tool: bool,
    /// Port of `this_author` (from `modinfo.Json` / previous value).
    pub author: &'a str,
    /// `modgraphics` and `res` give the absolute icon paths in `icons.cache`.
    pub layout: &'a CacheLayout,
}

/// Counters returned by [`EditorCache::integrate`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IntegrateReport {
    pub assets_seen: usize,
    pub assets_integrated: usize,
    pub assets_without_guid: usize,
    pub assets_without_template: usize,
    pub icon_entries: usize,
    pub text_entries: usize,
    pub region_entries: usize,
    pub input_updates: usize,
    pub output_updates: usize,
    pub generated_files: usize,
    pub skipped_unsafe_filenames: usize,
}

impl IntegrateReport {
    fn accumulate(&mut self, other: &IntegrateReport) {
        self.assets_seen += other.assets_seen;
        self.assets_integrated += other.assets_integrated;
        self.assets_without_guid += other.assets_without_guid;
        self.assets_without_template += other.assets_without_template;
        self.icon_entries += other.icon_entries;
        self.text_entries += other.text_entries;
        self.region_entries += other.region_entries;
        self.input_updates += other.input_updates;
        self.output_updates += other.output_updates;
        self.generated_files += other.generated_files;
        self.skipped_unsafe_filenames += other.skipped_unsafe_filenames;
    }
}

/// Report returned by [`EditorCache::add_internal_mods`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct InternalModsReport {
    pub directory: PathBuf,
    pub files_seen: usize,
    pub files_loaded: usize,
    pub files_failed: usize,
    pub integrated: IntegrateReport,
}

/// Report returned by [`EditorCache::add_external_mods`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct ExternalModsReport {
    pub folder: PathBuf,
    pub mods_scanned: usize,
    pub mods_integrated: usize,
    pub integrated: IntegrateReport,
}

/// Report returned by [`EditorCache::clean_language`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CleanReport {
    pub rarity_entries: usize,
    pub model_entries: usize,
    pub models_cfg_entries: usize,
    /// Number of entries of the C# `List<string>` whitelist (duplicates kept).
    pub whitelist_entries: usize,
    /// Number of distinct whitelist values (Rust extension for diagnostics).
    pub whitelist_unique: usize,
    pub kept_texts: usize,
    pub dropped_texts: usize,
}

impl EditorCache {
    /// Create an empty cache for `language` (`g_lang`).
    pub fn new(language: impl Into<String>) -> Self {
        Self {
            language: language.into(),
            ..Self::default()
        }
    }

    /// Port of `translate(guid)` (lines 107-114): globalLang lookup, `""` when
    /// unknown.
    pub fn translate(&self, guid: &str) -> &str {
        self.global_lang.get(guid).map(String::as_str).unwrap_or("")
    }

    /// Rebuild the internal key -> line indexes after direct edits of the
    /// public cache lists.
    pub fn rebuild_indexes(&mut self) {
        self.text_cache_index = build_line_index(&self.text_cache);
        self.icon_cache_index = build_line_index(&self.icon_cache);
        self.regions_cache_index = build_line_index(&self.regions_cache);
        self.rarity_index = build_line_index(&self.rarity);
    }

    /// Insert or replace a `key->value` line in `text_cache` (mod texts use
    /// last-write-wins so a later mod overrides an earlier one).
    fn upsert_text(&mut self, key: &str, value: &str) {
        upsert_line(
            &mut self.text_cache,
            &mut self.text_cache_index,
            key,
            format!("{key}->{value}"),
        );
    }

    /// Add a `key->value` text line only when the key is still unknown (skin
    /// names/descriptions and game texts never override mod texts or each
    /// other).
    fn push_text_fallback(&mut self, key: &str, value: &str) {
        if !self.text_cache_index.contains_key(key) {
            self.text_cache_index
                .insert(key.to_owned(), self.text_cache.len());
            self.text_cache.push(format!("{key}->{value}"));
        }
    }

    fn upsert_icon(&mut self, key: &str, icon_path: &str) {
        upsert_line(
            &mut self.icon_cache,
            &mut self.icon_cache_index,
            key,
            format!("{key}->{icon_path}"),
        );
    }

    fn upsert_region(&mut self, guid: &str, regions: &str) {
        upsert_line(
            &mut self.regions_cache,
            &mut self.regions_cache_index,
            guid,
            format!("{guid}->{regions}"),
        );
    }

    fn upsert_rarity(&mut self, guid: &str, rarity: &str) {
        upsert_line(
            &mut self.rarity,
            &mut self.rarity_index,
            guid,
            format!("{guid}->{rarity}"),
        );
    }

    fn is_unsupported(&self, guid: &str) -> bool {
        self.unsupported.iter().any(|entry| entry == guid)
    }
}

/// The eleven cache files written by `saveCache`, in the original order.
///
/// The first entry is `texts_<name>.cache` where `<name>` is the
/// `$G_LANG_NAMES` spelling of `language` (for example `"german"` →
/// `"texts_German.cache"`, `"english"` → `"texts_English.cache"`), matching
/// the observed original run (`Temp/texts_German.cache`). Case-insensitive
/// inputs (`"german"`, `"German"`, `"GERMAN"`) all map to the same canonical
/// spelling; unknown names pass through verbatim (see [`cache_language_name`]).
/// The remaining ten names are fixed and independent of the language.
pub fn editor_cache_file_names(language: &str) -> Vec<String> {
    let language = cache_language_name(language);
    vec![
        format!("texts_{language}.cache"),
        "texts_original.cache".to_owned(),
        "regions.cache".to_owned(),
        "skins.cache".to_owned(),
        "icons.cache".to_owned(),
        "guids.cache".to_owned(),
        "inputs.cache".to_owned(),
        "outputs.cache".to_owned(),
        "rarity.cache".to_owned(),
        "models.cache".to_owned(),
        "modelsCFG.cache".to_owned(),
    ]
}
