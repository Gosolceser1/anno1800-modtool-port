//! Templates and texts of the game.

use super::*;

impl EditorCache {
    /// Port of `initTemplates()` (lines 180-213): load `unsupported.guid` and
    /// `templateGroups.xml` from `res_dir`.
    pub fn init_templates(&mut self, res_dir: &Path) -> Result<TemplateLoadReport, CacheError> {
        let unsupported_path = res_dir.join("unsupported.guid");
        let unsupported_text = read_text_file(&unsupported_path)?;
        self.unsupported = split_text_lines(&unsupported_text)
            .into_iter()
            .map(|line| line.trim().to_owned())
            .filter(|line| !line.is_empty())
            .collect();

        let groups_path = res_dir.join("templateGroups.xml");
        self.templates = TemplateGroups::load(&groups_path)?;
        Ok(TemplateLoadReport {
            unsupported: self.unsupported.len(),
            product: self.templates.product.len(),
            farm: self.templates.farm.len(),
            factory: self.templates.factory.len(),
            item: self.templates.item.len(),
            vehicle: self.templates.vehicle.len(),
            public: self.templates.public.len(),
            skin: self.templates.skin.len(),
        })
    }

    /// Port of `integrateAnnoLang()` (lines 215-237): read
    /// `texts_<lang>.xml`, store every `//Texts/Text` entry in
    /// `textOriginalCache` and in `globalLang`. `<br/>` and `<br>` are removed
    /// from the text value.
    ///
    /// Defect fix: the C# appended duplicate GUIDs as separate lines while
    /// `globalLang` kept the last value. The port keeps one line per GUID
    /// (last value wins, first position preserved) and returns the number of
    /// unique entries stored by this call.
    pub fn integrate_anno_lang(
        &mut self,
        texts_path: &Path,
        log: &mut BuildLog,
    ) -> Result<usize, CacheError> {
        let document = read_document(texts_path)?;
        let collection = collect_text_entries(&document, TextEntryKind::Game);
        let total = collection.total;
        let mut local_index: HashMap<String, usize> = build_line_index(&self.text_original_cache);
        let mut unique: HashSet<String> = HashSet::new();
        for (index, (guid, text)) in collection.entries.into_iter().enumerate() {
            if index % 100 == 0 {
                log.status("", "Reading text objects...", index, total);
            }
            let guid = guid.trim().to_owned();
            if guid.is_empty() {
                continue;
            }
            upsert_line(
                &mut self.text_original_cache,
                &mut local_index,
                &guid,
                format!("{guid}->{text}"),
            );
            self.global_lang.insert(guid.clone(), text);
            unique.insert(guid);
        }
        if let Some(failure) = collection.failure {
            return Err(CacheError::Config(format!(
                "integrateAnnoLang: {} entry {} is missing a <GUID> or <Text> child",
                texts_path.display(),
                failure
            )));
        }
        log.status("", "Reading text objects...", total, total);
        Ok(unique.len())
    }

    /// Port of `integrateLanguage(lang)` (lines 705-724): read a mod's
    /// `texts_<lang>.xml` (`//ModOp/Text`), add entries to `textCache` and
    /// update `globalLang`. The C# catches failures and stops at the broken
    /// entry; this port records a warning and keeps the entries read so far.
    ///
    /// Defect fix: duplicate text GUIDs now replace the earlier line in place
    /// (last-write-wins, matching `globalLang`) instead of accumulating
    /// duplicate keys. Game texts added later by `cleanLanguage` never
    /// override mod/skin entries.
    pub fn integrate_language(&mut self, texts_path: &Path, log: &mut BuildLog) -> usize {
        let document = match read_document(texts_path) {
            Ok(document) => document,
            Err(error) => {
                log.warning(
                    "mod_texts_unreadable",
                    format!("integrateLanguage: {error}"),
                    Some(texts_path),
                );
                return 0;
            }
        };
        let collection = collect_text_entries(&document, TextEntryKind::ModOps);
        self.apply_text_entries(texts_path, collection, log)
    }

    pub(super) fn apply_text_entries(
        &mut self,
        texts_path: &Path,
        collection: TextEntryCollection,
        log: &mut BuildLog,
    ) -> usize {
        let mut count = 0usize;
        for (guid, text) in collection.entries {
            let guid = guid.trim().to_owned();
            if guid.is_empty() {
                continue;
            }
            self.upsert_text(&guid, &text);
            self.global_lang.insert(guid, text);
            count += 1;
        }
        if let Some(failure) = collection.failure {
            log.warning(
                "mod_texts_incomplete",
                format!(
                    "integrateLanguage: {} entry {} is missing a <GUID> or <Text> child",
                    texts_path.display(),
                    failure
                ),
                Some(texts_path),
            );
        }
        count
    }
}
