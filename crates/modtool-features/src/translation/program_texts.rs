//! The texts of the windows: CREATEGUITRANS, GUI_TRANSLATE, GT.

use super::*;
use modtool_core::xml::text_of;

/// Backend of `CREATEGUITRANS` (44195–44214): the GUI translation dictionary
/// plus the loaded document used by `REFRESHTRANSLIST` and the translator.
#[derive(Debug, Clone)]
pub struct GuiTranslations {
    path: PathBuf,
    document: Document,
    entries: OrderedTextMap,
}

/// Result of [`GuiTranslations::upsert_translation_by_gui`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpsertOutcome {
    /// A new `<Item>` was appended.
    Added,
    /// Existing `<Item>`s were updated (count).
    Updated(usize),
}

/// Backend of a single `GUITRANSLATOR` control-click edit (74582–74710).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlEditOutcome {
    /// Old or new text was empty; the original `NOTEMPTY($NEW)` guard ignored it.
    EmptyInput,
    /// Translation nodes whose value equalled the clicked display text were
    /// updated.
    UpdatedByTranslation(usize),
    /// Items whose GUI key matched the clicked text were updated.
    UpdatedByGui(usize),
    /// A new translation item was added for an untranslated control.
    Added,
}

impl GuiTranslations {
    /// `CREATEGUITRANS` (44195–44214): load `local\trans_<suffix>.xml`.
    ///
    /// If the file does not exist, an empty `<Translations>` file is created
    /// (as `_XMLCREATEFILE($FNAME, "Translations")` did). Existing files are
    /// parsed with the tolerant DOM; a file that cannot be parsed (for example
    /// a DTD refusal) is **not** overwritten and returns a structured error.
    /// A document whose root is not `<Translations>` is also an error.
    pub fn load_or_create(path: &Path) -> Result<Self, TranslationError> {
        if path.exists() {
            return Self::load(path);
        }
        write_text(path, &render_empty_translations())?;
        Self::load(path)
    }

    /// Open an existing GUI translation file without creating it.
    pub fn load(path: &Path) -> Result<Self, TranslationError> {
        let bytes = read_required_bytes(path)?;
        let document = Document::parse_bytes(&bytes).map_err(|source| TranslationError::Xml {
            path: path.to_path_buf(),
            source,
        })?;
        require_root(&document, path, "Translations")?;
        let entries = build_gui_entries(&document);
        Ok(Self {
            path: path.to_path_buf(),
            document,
            entries,
        })
    }

    /// Path this dictionary was loaded from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Number of effective GUI translation entries (non-empty translations).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no non-empty translation is loaded.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// True when the effective dictionary contains `key`.
    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// Effective translation for `key`, if any.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key)
    }

    /// Port of `GUI_TRANSLATE` (51879–51887).
    ///
    /// * A mapped key returns its translation with literal `\n` expanded to
    ///   CRLF.
    /// * An unmapped string beginning with `<<` loses that prefix and, when
    ///   present, its closing `>>` marker. (Fix: AutoIt unconditionally removed
    ///   two trailing characters, even without a closing marker.) Literal `\n`
    ///   in the fallback is expanded as well: with English as the default and
    ///   no English dictionary, `GUI_TRANSLATE` would otherwise show raw `\n`
    ///   in tooltips that use it as a line-break encoding.
    /// * Otherwise the input is returned with only the marker and newline
    ///   handling above.
    pub fn translate(&self, text: &str) -> String {
        if let Some(translated) = self.entries.get(text) {
            return translated.replace("\\n", "\r\n");
        }
        let mut value = text;
        if let Some(rest) = value.strip_prefix("<<") {
            value = rest.strip_suffix(">>").unwrap_or(rest);
        }
        value.replace("\\n", "\r\n")
    }

    /// Port of `GT` (51888–51890).
    pub fn gt(&self, text: &str) -> String {
        self.translate(text)
    }

    /// Backend of `REFRESHTRANSLIST` (74499–74514): GUI/translation rows in
    /// document order. Items missing `<trans>` show an empty translation;
    /// translation-only Items are retained with an empty GUI column.
    pub fn translation_rows(&self) -> Vec<(String, String)> {
        build_gui_rows(&self.document)
    }

    /// Re-read the file from disk (e.g. after a reset or external edit).
    pub fn reload(&mut self) -> Result<(), TranslationError> {
        *self = Self::load(&self.path)?;
        Ok(())
    }

    fn persist(&mut self) -> Result<(), TranslationError> {
        write_bytes(&self.path, &self.document.to_bytes())?;
        self.entries = build_gui_entries(&self.document);
        Ok(())
    }

    /// Update every `<Item>` whose `<gui>` equals `gui` (creating a `<trans>`
    /// where missing) and persist. Returns the number of updated Items.
    ///
    /// Used by the translator's list double-click path
    /// (`_XMLUPDATEFIELD("//Item[gui=…]/trans", $NEW)`, 74641) and by the
    /// control-click GUI branch. Unlike AutoIt, all duplicate Items are
    /// updated so the effective mapping cannot silently stay stale.
    pub fn update_translation_by_gui(
        &mut self,
        gui: &str,
        new_translation: &str,
    ) -> Result<usize, TranslationError> {
        if gui.is_empty() {
            return Ok(0);
        }
        let matching_items: Vec<NodeId> = {
            let document = &self.document;
            elements_with_root_named(document, "Item")
                .into_iter()
                .filter(|&item| {
                    document
                        .children_named(item, "gui")
                        .any(|node| text_of(document, node) == gui)
                })
                .collect()
        };
        let path = self.path.clone();
        let mut updated = 0;
        for item in matching_items {
            let trans_nodes: Vec<NodeId> = self.document.children_named(item, "trans").collect();
            if trans_nodes.is_empty() {
                let trans = self
                    .document
                    .new_element("trans")
                    .map_err(|source| xml_edit(&path, source))?;
                self.document
                    .set_text_content(trans, new_translation)
                    .map_err(|source| xml_edit(&path, source))?;
                append_pretty_child(&mut self.document, item, trans, TRANSLATION_INDENT_UNIT)
                    .map_err(|source| xml_edit(&path, source))?;
            } else {
                for node in trans_nodes {
                    self.document
                        .set_text_content(node, new_translation)
                        .map_err(|source| xml_edit(&path, source))?;
                }
            }
            updated += 1;
        }
        if updated > 0 {
            self.persist()?;
        }
        Ok(updated)
    }

    /// Update every `<trans>` under an `<Item>` whose current value equals
    /// `old_translation` (the `_XMLUPDATEFIELD("//Item[trans=…]/trans", $NEW)`
    /// branch of `GUITRANSLATOR`, 74679). Returns the number of updated nodes.
    pub fn update_translation_by_old_trans(
        &mut self,
        old_translation: &str,
        new_translation: &str,
    ) -> Result<usize, TranslationError> {
        if old_translation.is_empty() {
            return Ok(0);
        }
        let matching: Vec<NodeId> = {
            let document = &self.document;
            let mut nodes = Vec::new();
            for item in elements_with_root_named(document, "Item") {
                for trans in document.children_named(item, "trans") {
                    if text_of(document, trans) == old_translation {
                        nodes.push(trans);
                    }
                }
            }
            nodes
        };
        let path = self.path.clone();
        for &node in &matching {
            self.document
                .set_text_content(node, new_translation)
                .map_err(|source| xml_edit(&path, source))?;
        }
        if !matching.is_empty() {
            self.persist()?;
        }
        Ok(matching.len())
    }

    /// Update an existing GUI key or append a new `<Item>` for it.
    pub fn upsert_translation_by_gui(
        &mut self,
        gui: &str,
        new_translation: &str,
    ) -> Result<UpsertOutcome, TranslationError> {
        if gui.is_empty() {
            return Ok(UpsertOutcome::Updated(0));
        }
        let existing = {
            let document = &self.document;
            elements_with_root_named(document, "Item")
                .into_iter()
                .any(|item| {
                    document
                        .children_named(item, "gui")
                        .any(|node| text_of(document, node) == gui)
                })
        };
        if existing {
            let count = self.update_translation_by_gui(gui, new_translation)?;
            return Ok(UpsertOutcome::Updated(count));
        }
        let path = self.path.clone();
        let root = require_root(&self.document, &path, "Translations")?;
        let item = build_two_child_element(
            &mut self.document,
            "Item",
            "gui",
            gui,
            "trans",
            new_translation,
        )
        .map_err(|source| xml_edit(&path, source))?;
        append_pretty_child(&mut self.document, root, item, TRANSLATION_INDENT_UNIT)
            .map_err(|source| xml_edit(&path, source))?;
        // 74699; BEAUTIFYXML of the original frames the file with <ModOps> and
        // drops the line of <Translations>, so it cannot be read again.
        self.document = Document::parse(&serialize_pretty(&self.document))
            .map_err(|source| xml_edit(&path, source))?;
        self.persist()?;
        Ok(UpsertOutcome::Added)
    }

    /// Backend of a `GUITRANSLATOR` control click.
    ///
    /// Follows the original branch order: update an Item whose displayed
    /// translation matches `old_text`; otherwise update Items whose GUI key
    /// matches; otherwise append a new mapping `old_text -> new_text`.
    ///
    /// Unlike AutoIt, the last branch does not require `old_text` to exist in
    /// `local\trans_ger.xml`; a clicked control is always a valid GUI key, so
    /// non-German dictionaries and a missing German file cannot block new
    /// translations. Empty old/new text is ignored (`NOTEMPTY($NEW)` guard).
    pub fn apply_control_edit(
        &mut self,
        old_text: &str,
        new_text: &str,
    ) -> Result<ControlEditOutcome, TranslationError> {
        if old_text.is_empty() || new_text.is_empty() {
            return Ok(ControlEditOutcome::EmptyInput);
        }
        let by_translation = self.update_translation_by_old_trans(old_text, new_text)?;
        if by_translation > 0 {
            return Ok(ControlEditOutcome::UpdatedByTranslation(by_translation));
        }
        let by_gui = self.update_translation_by_gui(old_text, new_text)?;
        if by_gui > 0 {
            return Ok(ControlEditOutcome::UpdatedByGui(by_gui));
        }
        match self.upsert_translation_by_gui(old_text, new_text)? {
            UpsertOutcome::Added => Ok(ControlEditOutcome::Added),
            UpsertOutcome::Updated(count) => Ok(ControlEditOutcome::UpdatedByGui(count)),
        }
    }
}

/// Port of `GUI_TRANSLATE` when `$ODICTTRANS` may still be `0` (before
/// `CREATEGUITRANS`): without a dictionary the text is returned unchanged.
pub fn gui_translate(dictionary: Option<&GuiTranslations>, text: &str) -> String {
    match dictionary {
        Some(dictionary) => dictionary.translate(text),
        None => text.to_owned(),
    }
}

/// Report from [`create_language_xml`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreateLanguageXmlReport {
    /// True when the target file did not exist and was created.
    pub created: bool,
    /// Number of `<Item>` entries appended.
    pub added: usize,
    /// Seed GUI entries already present in the target.
    pub already_present: usize,
    /// Distinct GUI entries read from the seed.
    pub seed_gui_entries: usize,
}

/// Port of `CREATELANGXML` (74515–74533): create/complete a GUI translation
/// file from the German seed's `//Item/gui` values.
///
/// Every missing GUI string is appended as `<Item><gui>X</gui><trans>X</trans></Item>`.
/// Existing entries, comments and unknown content are preserved. A missing
/// target is created; a missing or empty seed, or a target whose root is not
/// `<Translations>`, is a structured error. Unlike AutoIt, the target is
/// never deleted first and a failed seed read cannot destroy an existing file.
pub fn create_language_xml(
    target: &Path,
    seed: &Path,
) -> Result<CreateLanguageXmlReport, TranslationError> {
    let seed_document = read_document(seed)?;
    let mut seen = HashSet::new();
    let mut seed_guis = Vec::new();
    for gui in collect_gui_values(&seed_document) {
        if seen.insert(gui.clone()) {
            seed_guis.push(gui);
        }
    }
    if seed_guis.is_empty() {
        return Err(TranslationError::EmptySeed(seed.to_path_buf()));
    }
    let seed_gui_entries = seed_guis.len();

    if !target.exists() {
        write_text(target, &render_translations_from_guis(&seed_guis))?;
        return Ok(CreateLanguageXmlReport {
            created: true,
            added: seed_gui_entries,
            already_present: 0,
            seed_gui_entries,
        });
    }

    let target_bytes = read_required_bytes(target)?;
    let mut document =
        Document::parse_bytes(&target_bytes).map_err(|source| TranslationError::Xml {
            path: target.to_path_buf(),
            source,
        })?;
    let root = require_root(&document, target, "Translations")?;
    if is_bare_translations(&document, root) {
        write_text(target, &render_translations_from_guis(&seed_guis))?;
        return Ok(CreateLanguageXmlReport {
            created: false,
            added: seed_gui_entries,
            already_present: 0,
            seed_gui_entries,
        });
    }

    let existing: HashSet<String> = collect_gui_values(&document).into_iter().collect();
    let missing: Vec<String> = seed_guis
        .into_iter()
        .filter(|gui| !existing.contains(gui))
        .collect();
    let added = missing.len();
    for gui in missing {
        let item = build_two_child_element(&mut document, "Item", "gui", &gui, "trans", &gui)
            .map_err(|source| xml_edit(target, source))?;
        append_pretty_child(&mut document, root, item, TRANSLATION_INDENT_UNIT)
            .map_err(|source| xml_edit(target, source))?;
    }
    if added > 0 {
        write_bytes(target, &document.to_bytes())?;
    }
    Ok(CreateLanguageXmlReport {
        created: false,
        added,
        already_present: seed_gui_entries - added,
        seed_gui_entries,
    })
}

/// Report from [`reset_language_file`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResetLanguageReport {
    /// True when the German seed was copied byte-for-byte.
    pub copied_legacy_seed: bool,
    /// Number of seeded GUI entries for a freshly generated file.
    pub added: usize,
}

/// Backend of the translator's `Reset` button (74660–74669).
///
/// * German (`$G_LANG = 1`): replace `local\trans_ger.xml` with the bytes of
///   `res\trans_ger.xml`.
/// * Any other language: recreate the target as a fresh skeleton seeded from
///   `res\trans_ger.xml` (all user edits are discarded).
///
/// The replacement is atomic; a missing/empty seed returns an error and leaves
/// the existing file untouched (AutoIt deleted the target before rebuilding).
pub fn reset_language_file(
    local_file: &Path,
    res_dir: &Path,
    language: Language,
) -> Result<ResetLanguageReport, TranslationError> {
    let seed = res_dir.join(LEGACY_TRANSLATION_SEED);
    if language == Language::German {
        let bytes = read_required_bytes(&seed)?;
        write_bytes(local_file, &bytes)?;
        return Ok(ResetLanguageReport {
            copied_legacy_seed: true,
            added: 0,
        });
    }
    let seed_guis = read_deduplicated_seed_guis(&seed)?;
    let added = seed_guis.len();
    write_text(local_file, &render_translations_from_guis(&seed_guis))?;
    Ok(ResetLanguageReport {
        copied_legacy_seed: false,
        added,
    })
}
