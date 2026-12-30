//! Texts, icons and regions without an object.

use super::*;

impl EditorCache {
    /// Port of `cleanLanguage()` (lines 475-584), operating on the merged
    /// collection document (the C# re-reads `collection.xml` from disk).
    ///
    /// Builds `rarity`, `modelsCache`, `modelsCFGCache`, filters
    /// `textOriginalCache` against the whitelist and appends the surviving
    /// game texts to `textCache`. `include_texts` are the lines of
    /// `include_texts.txt`; missing files are diagnosed and treated as empty.
    ///
    /// Defect fixes: key matching uses `"->"`; textCache keeps one line per
    /// GUID with mod/skin entries taking precedence; malformed text entries
    /// and empty rarity/model values are dropped; the latest definition of an
    /// asset GUID replaces earlier rarity/model entries in the collection.
    pub fn clean_language(
        &mut self,
        collection: &Document,
        include_texts: &[String],
        log: &mut BuildLog,
    ) -> CleanReport {
        let mut report = CleanReport::default();

        // Rarity + variation model caches, resolved per asset GUID in
        // collection order. Defect fixes over the C#:
        // * empty Rarity/Filename values are skipped;
        // * when a later ModOp redefines the same asset GUID, the later
        //   definition replaces the earlier rarity and model list instead of
        //   leaving stale entries;
        // * rarity keeps one line per GUID.
        let mut rarity_models: Vec<(String, Option<String>, Vec<String>)> = Vec::new();
        let mut rarity_models_index: HashMap<String, usize> = HashMap::new();
        for asset in all_elements_named(collection, "Asset") {
            let rarity = asset_rarity(collection, asset);
            let filenames = asset_model_filenames(collection, asset);
            if rarity.is_none() && filenames.is_empty() {
                continue;
            }
            let Some(guid_node) = collection.find_path(asset, &["Values", "Standard", "GUID"])
            else {
                log.warning(
                    "rarity_model_without_guid",
                    "cleanLanguage: asset with Item/Rarity or variation Filename has no Values/Standard/GUID; skipped",
                    None,
                );
                continue;
            };
            let guid = text_trimmed(collection, guid_node);
            if guid.is_empty() {
                continue;
            }
            if let Some(&position) = rarity_models_index.get(&guid) {
                rarity_models[position].1 = rarity;
                rarity_models[position].2 = filenames;
            } else {
                rarity_models_index.insert(guid.clone(), rarity_models.len());
                rarity_models.push((guid, rarity, filenames));
            }
        }
        for (guid, rarity, _) in &rarity_models {
            if let Some(rarity) = rarity {
                self.upsert_rarity(guid, rarity);
            }
        }
        report.rarity_entries = self.rarity.len();
        for (guid, _, filenames) in &rarity_models {
            let display = self
                .global_lang
                .get(guid)
                .cloned()
                .unwrap_or_else(|| guid.clone());
            for filename in filenames {
                self.models_cache.push(format!("{guid}->{display}"));
                self.models_cfg_cache.push(format!("{guid}->{filename}"));
                report.model_entries += 1;
                report.models_cfg_entries += 1;
            }
        }
        report.rarity_entries = self.rarity.len();

        // Whitelist: hard-coded IDs, all collection GUIDs, InfoDescription,
        // SkinAssetGuid, SkinName, SkinDescription, ProductCategory and
        // include_texts.txt.
        let mut whitelist: Vec<String> = CLEAN_LANGUAGE_HARDCODED_IDS
            .iter()
            .map(|entry| (*entry).to_owned())
            .collect();
        for node in nodes_at_path(collection, &["Asset", "Values", "Standard", "GUID"]) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(
            collection,
            &["Asset", "Values", "Standard", "InfoDescription"],
        ) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(
            collection,
            &[
                "Asset",
                "Values",
                "Object",
                "Skins",
                "SkinList",
                "Item",
                "SkinAssetGuid",
            ],
        ) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(collection, &["Asset", "Values", "Skin", "SkinName"]) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(collection, &["Asset", "Values", "Skin", "SkinDescription"]) {
            whitelist.push(text_trimmed(collection, node));
        }
        for node in nodes_at_path(collection, &["Product", "ProductCategory"]) {
            whitelist.push(text_trimmed(collection, node));
        }
        whitelist.extend(include_texts.iter().cloned());
        report.whitelist_entries = whitelist.len();
        let whitelist_set: HashSet<&str> = whitelist.iter().map(String::as_str).collect();
        report.whitelist_unique = whitelist_set.len();

        // Filter textOriginalCache; keep the original order. Defect fixes:
        // * the key is the part before "->" (the C# split on '-' which only
        //   works for numeric GUIDs);
        // * entries without "->" are reported and dropped;
        // * original texts never override mod/skin entries, so textCache keeps
        //   exactly one line per GUID.
        let original = std::mem::take(&mut self.text_original_cache);
        let mut kept = Vec::new();
        for entry in original {
            let Some((key, _)) = entry.split_once("->") else {
                log.warning(
                    "malformed_text_entry",
                    format!("cleanLanguage: text cache entry without '->' dropped: {entry:?}"),
                    None,
                );
                report.dropped_texts += 1;
                continue;
            };
            if whitelist_set.contains(key) {
                kept.push(entry.clone());
                if !self.text_cache_index.contains_key(key) {
                    self.text_cache_index
                        .insert(key.to_owned(), self.text_cache.len());
                    self.text_cache.push(entry);
                }
                report.kept_texts += 1;
            } else {
                report.dropped_texts += 1;
            }
        }
        self.text_original_cache = kept;
        report
    }
}
