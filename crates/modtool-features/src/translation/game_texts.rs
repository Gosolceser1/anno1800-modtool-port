//! The texts of the game and of mods.

use super::*;
use modtool_core::autoit::reaches_own_guids;
use modtool_core::xml::read_xml_document;
use modtool_core::xml::text_of;

/// Result of [`GameTextDictionary::load_game_texts_xml`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GameTextXmlRead {
    /// Entries with both `<GUID>` and `<Text>` children.
    pub entries_read: usize,
    /// `<Text>` entries missing one of the two children or an empty GUID.
    pub skipped: usize,
    /// Entries whose text is the game's mark for a text never written
    /// ([`modtool_core::game_text::is_placeholder`]); they are no texts.
    pub never_written: usize,
}

/// Result of [`GameTextDictionary::read_mod_lang_text_file`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModLanguageRead {
    /// True when the file existed and parsed (even if it had no entries).
    pub loaded: bool,
    /// Number of dictionary entries (re)written.
    pub entries_updated: usize,
    /// Entries missing `<GUID>`/`<Text>` or with an empty GUID.
    pub skipped_entries: usize,
    /// Entries that replaced an existing dictionary key.
    pub replaced_existing: usize,
    /// `[AssetData(...) Text]` placeholders substituted.
    pub asset_data_replaced: usize,
    /// Unique GUIDs at or above [`BASE_GUID_LOWEST`] (`ADDUSEDGUID`).
    pub used_guids: Vec<String>,
}

/// Game text dictionary: `$ODICTIONARY` plus `$ODICTORIGINALTEXTS`.
#[derive(Debug, Clone, Default)]
pub struct GameTextDictionary {
    texts: OrderedTextMap,
    original_texts: OrderedTextMap,
}

impl GameTextDictionary {
    /// Empty dictionary.
    pub fn new() -> Self {
        Self::default()
    }

    /// Dictionary of the given `(GUID, text)` entries.
    pub fn from_pairs(pairs: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut dictionary = Self::new();
        for (guid, text) in pairs {
            dictionary.texts.replace(&guid, &text);
        }
        dictionary
    }

    /// Read a game `texts_<language>.xml` directly into a fresh dictionary.
    ///
    /// Ports the C# `integrateAnnoLang` reader (`CreateCache.decompiled.cs:215–237`):
    /// `//Texts/Text`, `GUID`/`Text` children, `<br/>` cleanup. Entities are
    /// decoded once by the tolerant DOM; `<br />` and U+200B are also removed
    /// (see [`clean_game_text`]). Both the current and original dictionaries
    /// are populated; later duplicate GUIDs win.
    pub fn from_game_texts_xml(path: &Path) -> Result<Self, TranslationError> {
        let mut dictionary = Self::new();
        dictionary.load_game_texts_xml(path)?;
        Ok(dictionary)
    }

    /// Overlay a game `texts_<language>.xml` onto this dictionary.
    pub fn load_game_texts_xml(
        &mut self,
        path: &Path,
    ) -> Result<GameTextXmlRead, TranslationError> {
        let document = read_document(path)?;
        let mut containers = Vec::new();
        if let Some(root) = document.root_element()
            && document.name(root) == Some("Texts")
        {
            containers.push(root);
        }
        containers.extend(document.descendants_named(document.root(), "Texts"));
        let mut report = GameTextXmlRead::default();
        for container in containers {
            let nodes: Vec<NodeId> = document.children_named(container, "Text").collect();
            for node in nodes {
                let (Some(guid_node), Some(text_node)) =
                    (document.child(node, "GUID"), document.child(node, "Text"))
                else {
                    report.skipped += 1;
                    continue;
                };
                let guid = text_of(&document, guid_node);
                let guid = guid.trim();
                if guid.is_empty() {
                    report.skipped += 1;
                    continue;
                }
                let text = text_of(&document, text_node);
                if modtool_core::game_text::is_placeholder(&text) {
                    report.never_written += 1;
                    continue;
                }
                let cleaned = clean_game_text(&text);
                self.original_texts.replace(guid, &cleaned);
                self.texts.replace(guid, &cleaned);
                report.entries_read += 1;
            }
        }
        Ok(report)
    }

    /// Port of `READMODLANGTEXT` with its default filename
    /// (`<mod>\data\config\gui\texts_<game language>.xml`, 44534–44536).
    pub fn read_mod_lang_text(
        &mut self,
        mod_folder: &Path,
        game_language: &GameLanguage,
    ) -> Result<ModLanguageRead, TranslationError> {
        let path = mod_gui_dir(mod_folder).join(game_language.text_file_name());
        self.read_mod_lang_text_file(&path)
    }

    /// Port of `READMODLANGTEXT($MODFOLDER, $FNAME)` (44531–44558) with an
    /// explicit file. A missing file yields `Ok(ModLanguageRead { loaded: false, .. })`
    /// because mods without a language file are normal; parse failures are errors.
    ///
    /// Fixes: entries are paired per `<Text>` Item (a duplicate GUID's own
    /// `<Text>` is used and the later entry wins), GUID keys are trimmed,
    /// `[AssetData(GUID) Text]` placeholders are replaced individually with
    /// surrounding text preserved, and `[AssetData(...)]` resolution plus
    /// cleanup feed every dictionary value. `loaded` is true when the file
    /// parsed, even if it had no entries (AutoIt returned 0 there).
    pub fn read_mod_lang_text_file(
        &mut self,
        path: &Path,
    ) -> Result<ModLanguageRead, TranslationError> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ModLanguageRead::default());
            }
            Err(source) => return Err(io_error(path, source)),
        };
        let document = parse_document_bytes(path, &bytes)?;
        let mut candidates = Vec::new();
        if let Some(root) = document.root_element()
            && document.name(root) == Some("Text")
        {
            candidates.push(root);
        }
        candidates.extend(document.descendants_named(document.root(), "Text"));

        let mut report = ModLanguageRead {
            loaded: true,
            ..ModLanguageRead::default()
        };
        let mut used_seen = HashSet::new();
        for node in candidates {
            let has_guid = document.child(node, "GUID").is_some();
            let has_text = document.child(node, "Text").is_some();
            if !has_guid && !has_text {
                // Inner value `<Text>` or an unrelated Text element.
                continue;
            }
            let (Some(guid_node), Some(text_node)) =
                (document.child(node, "GUID"), document.child(node, "Text"))
            else {
                report.skipped_entries += 1;
                continue;
            };
            let guid = text_of(&document, guid_node);
            let guid = guid.trim().to_owned();
            if guid.is_empty() {
                report.skipped_entries += 1;
                continue;
            }
            if numeric_at_least(&guid, BASE_GUID_LOWEST) && used_seen.insert(guid.clone()) {
                report.used_guids.push(guid.clone());
            }
            let raw = text_of(&document, text_node);
            let (resolved, replacements) = resolve_asset_data_placeholders(&raw, self);
            report.asset_data_replaced += replacements;
            let cleaned = clean_game_text(&resolved);
            if self.texts.contains_key(&guid) {
                report.replaced_existing += 1;
            }
            self.texts.replace(&guid, &cleaned);
            report.entries_updated += 1;
        }
        Ok(report)
    }

    /// Port of `TEXTFORID($ITEMID, $CLEAN = 0)` (44854–44868).
    ///
    /// A dictionary hit returns the stored text; a miss returns the ID itself,
    /// except that `"0"` and the empty string return `""`. The legacy extra
    /// `&amp;` → `&` replacement is intentionally removed: entities are decoded
    /// once at the file boundary, so replacing again would corrupt a literal
    /// `&amp;` in the text.
    pub fn text_for_id(&self, item_id: &str) -> String {
        if item_id.is_empty() {
            return String::new();
        }
        if let Some(text) = self.texts.get(item_id) {
            return text.to_owned();
        }
        if item_id == "0" {
            return String::new();
        }
        item_id.to_owned()
    }

    /// Port of `TEXTFORID($ITEMID, $CLEAN)` with `$CLEAN` = 1 or 2. Cleaning
    /// applies only to dictionary hits; a miss returns the raw ID (or `""`
    /// for `"0"`), exactly like AutoIt.
    pub fn text_for_id_clean(&self, item_id: &str, mode: CleanStringMode) -> String {
        if item_id.is_empty() {
            return String::new();
        }
        if let Some(text) = self.texts.get(item_id) {
            return clean_string(text, mode);
        }
        if item_id == "0" {
            return String::new();
        }
        item_id.to_owned()
    }

    /// Port of `TEXTSFORIDS` (44869–44884): split a `;`-separated ID list,
    /// strip all whitespace from the whole list, look up each token and join
    /// the texts with `;`.
    ///
    /// Fix: unknown IDs are not silently dropped; like `TEXTFORID` they fall
    /// back to the raw ID. Tokens resolving to `""` (e.g. `"0"`) are skipped,
    /// and the `&amp;` double-decode is removed (entities are already decoded).
    pub fn texts_for_ids(&self, item_ids: &str) -> String {
        if item_ids.is_empty() {
            return String::new();
        }
        let compact: String = item_ids
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        if compact.is_empty() {
            return String::new();
        }
        let mut parts = Vec::new();
        for token in compact.split(';') {
            if token.is_empty() {
                continue;
            }
            let value = self.text_for_id(token);
            if !value.is_empty() {
                parts.push(value);
            }
        }
        parts.join(";")
    }

    /// Port of `ADDTEXT` (53356–53359): replace (or add) a dictionary entry.
    /// The dictionary always exists in Rust, so the original `CRITICALERROR`
    /// for an uninitialized dictionary cannot occur.
    pub fn add_text(&mut self, guid: &str, text: &str) {
        self.texts.replace(guid, text);
    }

    /// Port of `ADDTHISTEXT` (53360–53364): store the object name under
    /// `guid` and its description under `description_guid`. AutoIt read
    /// `$INAME`/`$IDESC`; the values are explicit parameters here.
    pub fn add_this_text(
        &mut self,
        guid: &str,
        description_guid: &str,
        name: &str,
        description: &str,
    ) {
        self.texts.replace(guid, name);
        self.texts.replace(description_guid, description);
    }

    /// Port of `OBJTOLANGDICT` (53875–53884): `guid -> object_name`,
    /// `desc_guid -> description`, and (when `Int(chain_guid) > 0`)
    /// `chain_guid -> object_name`.
    pub fn obj_to_lang_dict(
        &mut self,
        description: &str,
        object_name: &str,
        chain_guid: &str,
        guid: &str,
        description_guid: &str,
    ) {
        self.texts.replace(guid, object_name);
        self.texts.replace(description_guid, description);
        if numeric_positive(chain_guid) {
            self.texts.replace(chain_guid, object_name);
        }
    }

    /// Current-language text for `guid` (dictionary hit only).
    pub fn get(&self, guid: &str) -> Option<&str> {
        self.texts.get(guid)
    }

    /// True when the current dictionary contains `guid`.
    pub fn contains_key(&self, guid: &str) -> bool {
        self.texts.contains_key(guid)
    }

    /// Number of current-language entries.
    pub fn len(&self) -> usize {
        self.texts.len()
    }

    /// True when the current dictionary is empty.
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }

    /// Original-language dictionary entry (`$ODICTORIGINALTEXTS.Exists/Item`).
    pub fn original_text(&self, guid: &str) -> Option<&str> {
        self.original_texts.get(guid)
    }

    /// Number of original-language entries.
    pub fn original_len(&self) -> usize {
        self.original_texts.len()
    }

    fn language_entries(&self, input: &SaveLanguageInput<'_>) -> Vec<(String, String)> {
        let mut entries = Vec::new();
        if reaches_own_guids(input.chain_guid) {
            entries.push((
                input.chain_guid.to_owned(),
                self.text_for_id(input.output_guid),
            ));
        }
        if reaches_own_guids(input.guid) {
            entries.push((input.guid.to_owned(), input.object_name.to_owned()));
        }
        if !input.desc.is_empty() && reaches_own_guids(input.desc_guid) {
            entries.push((input.desc_guid.to_owned(), input.desc.to_owned()));
        }
        for &(guid, text) in input.extra_entries {
            entries.push((guid.to_owned(), text.to_owned()));
        }
        entries
    }

    /// Port of `SAVELANGUAGE` (53908–53958): write one `<ModOps>` language
    /// file with the chain, name, description and extra entries.
    ///
    /// Returns the number of `<Text>` entries.
    pub fn save_language_file(
        &self,
        target: &Path,
        input: &SaveLanguageInput<'_>,
    ) -> Result<usize, TranslationError> {
        let entries = self.language_entries(input);
        let count = entries.len();
        write_text(
            target,
            &language_file_xml(
                entries
                    .iter()
                    .map(|(guid, text)| (guid.as_str(), text.as_str())),
            ),
        )?;
        Ok(count)
    }

    /// Port of `SAVELANGUAGES` (53899–53907): write all
    /// `texts_<language>.xml` files into `gui_dir`, then update the dictionary
    /// via `OBJTOLANGDICT`. A text file of another language that lies there
    /// already ([`other_text_files`]) gets the same content.
    ///
    /// Files are written before the dictionary is updated; an I/O error leaves
    /// the dictionary unchanged. The directory is created if needed.
    pub fn save_languages_in_dir(
        &mut self,
        gui_dir: &Path,
        input: &SaveLanguageInput<'_>,
    ) -> Result<SaveLanguagesReport, TranslationError> {
        let entries = self.language_entries(input);
        let entries_per_file = entries.len();
        let content = language_file_xml(
            entries
                .iter()
                .map(|(guid, text)| (guid.as_str(), text.as_str())),
        );
        let mut files = Vec::new();
        for target in GAME_TEXT_FILES
            .into_iter()
            .map(|file| gui_dir.join(file))
            .chain(other_text_files(gui_dir))
        {
            write_text(&target, &content)?;
            files.push(target);
        }
        self.obj_to_lang_dict(
            input.desc,
            input.object_name,
            input.chain_guid,
            input.guid,
            input.desc_guid,
        );
        Ok(SaveLanguagesReport {
            files,
            entries_per_file,
        })
    }

    /// Prepare an updated `<ModOps>` document for `UPDATETEXT`.
    fn prepare_updated_text(
        bytes: &[u8],
        path: &Path,
        guid: &str,
        text: &str,
    ) -> Result<(Document, usize, usize), TranslationError> {
        let mut document = parse_document_bytes(path, bytes)?;
        let modops = ensure_modops(&mut document, path)?;
        let removed_entries = remove_any_text_entries(&mut document, guid, path)?;
        let entries_written = modops.len();
        for modop in modops {
            append_mod_text_entry(&mut document, modop, guid, text, path)?;
        }
        Ok((document, entries_written, removed_entries))
    }

    /// Port of `UPDATETEXT` (54370–54379) for one explicit language file.
    ///
    /// Removes every `<Text>` with a matching `<GUID>` in the file (the
    /// original `//Text[GUID='...']` query), then appends `<GUID>`/`<Text>` to
    /// every `<ModOp>`. A missing file is a no-op report (checked before the
    /// dictionary, like the original `_XMLFILEOPEN` guard); a GUID absent from
    /// the dictionary is a structured error rather than a null item.
    pub fn update_text_in_file(
        &mut self,
        path: &Path,
        guid: &str,
    ) -> Result<UpdateTextOutcome, TranslationError> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(UpdateTextOutcome::FileMissing);
            }
            Err(source) => return Err(io_error(path, source)),
        };
        let Some(text) = self.texts.get(guid).map(str::to_owned) else {
            return Err(TranslationError::MissingDictionaryEntry(guid.to_owned()));
        };
        let (document, entries_written, removed_entries) =
            Self::prepare_updated_text(&bytes, path, guid, &text)?;
        write_bytes(path, &document.to_bytes())?;
        Ok(UpdateTextOutcome::Updated {
            entries_written,
            removed_entries,
        })
    }

    /// Update `texts_<language>.xml` below an explicit `gui_dir`.
    pub fn update_text_in_language_file(
        &mut self,
        gui_dir: &Path,
        language: &GameLanguage,
        guid: &str,
    ) -> Result<UpdateTextOutcome, TranslationError> {
        let path = gui_dir.join(language.text_file_name());
        self.update_text_in_file(&path, guid)
    }

    /// Update every existing `texts_*.xml` below `gui_dir` (including
    /// `texts_brazilian.xml`/`texts_portuguese.xml`).
    ///
    /// Fixes the original hard-coded German update: session files are copied
    /// to the other languages, so a rename must update all existing copies. Files
    /// are parsed and edited in memory first, then written; a malformed file
    /// aborts before anything is written. A directory with no `texts_*.xml`
    /// files returns an empty report without requiring a dictionary entry.
    pub fn update_text_in_all_language_files(
        &mut self,
        gui_dir: &Path,
        guid: &str,
    ) -> Result<UpdateTextReport, TranslationError> {
        let mut paths = Vec::new();
        for entry in fs::read_dir(gui_dir).map_err(|source| io_error(gui_dir, source))? {
            let entry = entry.map_err(|source| io_error(gui_dir, source))?;
            let file_type = entry
                .file_type()
                .map_err(|source| io_error(&entry.path(), source))?;
            if !file_type.is_file() {
                continue;
            }
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if name.starts_with("texts_") && name.ends_with(".xml") {
                paths.push(path);
            }
        }
        modtool_core::files::sort_paths_as_windows(&mut paths);
        if paths.is_empty() {
            // No language file exists: nothing to update, and no dictionary
            // lookup is needed for a no-op file operation.
            return Ok(UpdateTextReport::default());
        }
        let Some(text) = self.texts.get(guid).map(str::to_owned) else {
            return Err(TranslationError::MissingDictionaryEntry(guid.to_owned()));
        };
        let mut documents = Vec::new();
        let mut entries_written = 0;
        for path in &paths {
            let bytes = fs::read(path).map_err(|source| io_error(path, source))?;
            let (document, count, _removed) =
                Self::prepare_updated_text(&bytes, path, guid, &text)?;
            entries_written += count;
            documents.push((path.clone(), document));
        }
        for (path, document) in &documents {
            write_bytes(path, &document.to_bytes())?;
        }
        Ok(UpdateTextReport {
            updated_files: paths,
            entries_written,
        })
    }

    /// Update the mod's selected-language file below
    /// `<game_root>\mods\<mod_folder>\data\config\gui` (the path `UPDATETEXT`
    /// used, but with an explicit language instead of hard-coded German).
    pub fn update_text_in_mod_language_file(
        &mut self,
        game_root: &Path,
        mod_folder: &str,
        language: &GameLanguage,
        guid: &str,
    ) -> Result<UpdateTextOutcome, TranslationError> {
        let gui_dir = mod_gui_dir_in_game(game_root, mod_folder)?;
        self.update_text_in_language_file(&gui_dir, language, guid)
    }

    /// Update all existing `texts_*.xml` of a mod under
    /// `<game_root>\mods\<mod_folder>\data\config\gui` (session rename fix).
    pub fn update_text_in_mod_all_languages(
        &mut self,
        game_root: &Path,
        mod_folder: &str,
        guid: &str,
    ) -> Result<UpdateTextReport, TranslationError> {
        let gui_dir = mod_gui_dir_in_game(game_root, mod_folder)?;
        self.update_text_in_all_language_files(&gui_dir, guid)
    }
}

/// Inputs of `SAVELANGUAGE`/`SAVELANGUAGES` (53908–53958), with GUI control
/// reads hoisted into explicit values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveLanguageInput<'a> {
    /// Description text (`$DESC`).
    pub desc: &'a str,
    /// Object name (`$ONAME`).
    pub object_name: &'a str,
    /// Production-chain GUID (`$CHAINGUID`); empty when none.
    pub chain_guid: &'a str,
    /// Value of the `$IOUTPUTGUID` control used by `TEXTFORID` for the chain
    /// text. Only used when `reaches_own_guids(chain_guid)`.
    pub output_guid: &'a str,
    /// Object GUID (`$GUID`).
    pub guid: &'a str,
    /// Description GUID (`$GUID_D`).
    pub desc_guid: &'a str,
    /// Extra entries appended after the standard ones (the vehicle skin branch,
    /// or other caller-computed text entries).
    pub extra_entries: &'a [(&'a str, &'a str)],
}

impl<'a> SaveLanguageInput<'a> {
    /// Inputs without extra entries.
    pub fn new(
        desc: &'a str,
        object_name: &'a str,
        chain_guid: &'a str,
        output_guid: &'a str,
        guid: &'a str,
        desc_guid: &'a str,
    ) -> Self {
        Self {
            desc,
            object_name,
            chain_guid,
            output_guid,
            guid,
            desc_guid,
            extra_entries: &[],
        }
    }

    /// Attach extra `(GUID, text)` entries (e.g. vehicle skin language rows).
    pub fn with_extra_entries(mut self, extra_entries: &'a [(&'a str, &'a str)]) -> Self {
        self.extra_entries = extra_entries;
        self
    }
}

/// Report from [`GameTextDictionary::save_languages_in_dir`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveLanguagesReport {
    /// The written `texts_<language>.xml` paths.
    pub files: Vec<PathBuf>,
    /// Number of `<Text>` entries in each file.
    pub entries_per_file: usize,
}

/// Result of updating one language file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateTextOutcome {
    /// File missing; the original `UPDATETEXT` silently did nothing.
    FileMissing,
    /// Entry replaced and appended.
    Updated {
        /// Number of `<ModOp>` elements that received a `<Text>` entry.
        entries_written: usize,
        /// Number of old `<Text>` entries removed.
        removed_entries: usize,
    },
}

/// Report from updating all language files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateTextReport {
    /// Files that existed and were rewritten.
    pub updated_files: Vec<PathBuf>,
    /// Total `<Text>` entries written across files.
    pub entries_written: usize,
}

/// Report from [`add_gui_text`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiTextWriteReport {
    /// True when the GUID was below [`BASE_GUID_LOWEST`] and nothing was written.
    pub skipped_below_threshold: bool,
    /// Number of existing same-GUID `<Text>` entries replaced.
    pub replaced_entries: usize,
    /// Files created or rewritten.
    pub written_files: Vec<PathBuf>,
}

/// Report from [`remove_gui_text`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoveGuiTextReport {
    /// Number of `<Text>` entries removed across all files.
    pub removed_entries: usize,
    /// Files that lost at least one entry and were rewritten.
    pub changed_files: Vec<PathBuf>,
    /// Language files that did not exist (reported, not an error).
    pub missing_files: Vec<PathBuf>,
}

/// `<mod_root>\data\config\gui`.
pub fn mod_gui_dir(mod_root: &Path) -> PathBuf {
    mod_root.join("data").join("config").join("gui")
}

fn mod_gui_dir_in_game(game_root: &Path, mod_folder: &str) -> Result<PathBuf, TranslationError> {
    let safe =
        SafeRelativePath::parse(mod_folder).map_err(|source| TranslationError::UnsafeModPath {
            mod_folder: mod_folder.to_owned(),
            source,
        })?;
    Ok(game_root
        .join(GAME_MODS_DIR)
        .join(safe.as_path())
        .join("data")
        .join("config")
        .join("gui"))
}

/// Return the existing `<ModOp>` elements, or create one under a `<ModOps>`
/// root. Fixes silent text drops in files whose `<ModOps>` root has no ModOp.
fn ensure_modops(document: &mut Document, path: &Path) -> Result<Vec<NodeId>, TranslationError> {
    let modops = elements_with_root_named(document, "ModOp");
    if !modops.is_empty() {
        return Ok(modops);
    }
    let root = require_root(document, path, "ModOps")?;
    let modop = document
        .new_element("ModOp")
        .map_err(|source| xml_edit(path, source))?;
    document
        .set_attr(modop, "Type", modtool_core::modop_type::ADD)
        .map_err(|source| xml_edit(path, source))?;
    document
        .set_attr(modop, "Path", "/TextExport/Texts")
        .map_err(|source| xml_edit(path, source))?;
    append_pretty_child(document, root, modop, MOD_INDENT_UNIT)
        .map_err(|source| xml_edit(path, source))?;
    Ok(vec![modop])
}

fn append_mod_text_entry(
    document: &mut Document,
    modop: NodeId,
    guid: &str,
    text: &str,
    path: &Path,
) -> Result<(), TranslationError> {
    let entry = build_two_child_element(document, "Text", "GUID", guid, "Text", text)
        .map_err(|source| xml_edit(path, source))?;
    append_pretty_child(document, modop, entry, MOD_INDENT_UNIT)
        .map_err(|source| xml_edit(path, source))?;
    Ok(())
}

fn text_entry_matches(document: &Document, entry: NodeId, guid: &str) -> bool {
    document
        .child(entry, "GUID")
        .is_some_and(|node| text_of(document, node).trim() == guid.trim())
}

/// Remove `<ModOp>/<Text>` entries with a matching GUID from every ModOp.
fn remove_modop_text_entries(
    document: &mut Document,
    guid: &str,
    path: &Path,
) -> Result<usize, TranslationError> {
    let matches: Vec<NodeId> = {
        let mut entries = Vec::new();
        for modop in elements_with_root_named(document, "ModOp") {
            for entry in document.children_named(modop, "Text") {
                if text_entry_matches(document, entry, guid) {
                    entries.push(entry);
                }
            }
        }
        entries
    };
    for entry in &matches {
        remove_node_tidy(document, *entry).map_err(|source| xml_edit(path, source))?;
    }
    Ok(matches.len())
}

/// Remove every `<Text>` with a matching `<GUID>` anywhere (the
/// `//Text[GUID='...']` query of `REMOVEGUITEXT`/`UPDATETEXT`).
fn remove_any_text_entries(
    document: &mut Document,
    guid: &str,
    path: &Path,
) -> Result<usize, TranslationError> {
    let mut candidates = Vec::new();
    if let Some(root) = document.root_element()
        && document.name(root) == Some("Text")
    {
        candidates.push(root);
    }
    candidates.extend(document.descendants_named(document.root(), "Text"));
    let matches: Vec<NodeId> = candidates
        .into_iter()
        .filter(|&entry| text_entry_matches(document, entry, guid))
        .collect();
    for entry in &matches {
        remove_node_tidy(document, *entry).map_err(|source| xml_edit(path, source))?;
    }
    Ok(matches.len())
}

/// A language file of a mod as `BeautifyXML.exe` leaves it (53957): CRLF, two
/// spaces per level, no line break at the end.
pub fn language_file_xml<'a>(entries: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let mut output = format!(
        "<ModOps>\r\n  <ModOp Type=\"{}\" Path=\"/TextExport/Texts\">\r\n",
        modtool_core::modop_type::ADD
    );
    for (guid, text) in entries {
        // The original's XML parser turns every line break into one LF.
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        output.push_str(&format!(
            "    <Text>\r\n      <GUID>{}</GUID>\r\n      <Text>{}</Text>\r\n    </Text>\r\n",
            escape_xml_text(guid),
            escape_xml_text(&text)
        ));
    }
    output.push_str("  </ModOp>\r\n</ModOps>");
    output
}

/// Fresh `<ModOps>` file created by `ADDGUITEXT` (`_XMLCREATEFILE` produced an
/// XML declaration); formatted with two-space indentation.
fn render_new_gui_text_file(guid: &str, text: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<ModOps>\n  <ModOp Type=\"{}\" Path=\"/TextExport/Texts\">\n    <Text>\n      <GUID>{}</GUID>\n      <Text>{}</Text>\n    </Text>\n  </ModOp>\n</ModOps>\n",
        modtool_core::modop_type::ADD,
        escape_xml_text(guid),
        escape_xml_text(text)
    )
}

/// Port of `ADDGUITEXT` (53852–53874).
///
/// `mod_root` is the mod folder (`$GGTARGET & SORTER() & $MODNAME`); the
/// `data/config/gui` directory is created and all `texts_*.xml` files
/// are created or updated; a text file of another language is updated where
/// it exists ([`other_text_files`]). GUIDs below [`BASE_GUID_LOWEST`] are skipped. A
/// same-GUID entry is replaced in every file. Existing files keep their
/// content/encoding; a missing `<ModOp>` is created; a root other than
/// `<ModOps>` is an error.
pub fn add_gui_text(
    mod_root: &Path,
    guid: &str,
    text: &str,
) -> Result<GuiTextWriteReport, TranslationError> {
    if !numeric_at_least(guid, BASE_GUID_LOWEST) {
        return Ok(GuiTextWriteReport {
            skipped_below_threshold: true,
            ..GuiTextWriteReport::default()
        });
    }
    let gui_dir = mod_gui_dir(mod_root);
    let mut plans: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut replaced_entries = 0;
    for path in GAME_TEXT_FILES
        .into_iter()
        .map(|file| gui_dir.join(file))
        .chain(other_text_files(&gui_dir))
    {
        let bytes = if path.exists() {
            let mut document = read_xml_document(&path)?;
            let modops = ensure_modops(&mut document, &path)?;
            replaced_entries += remove_modop_text_entries(&mut document, guid, &path)?;
            for modop in modops {
                append_mod_text_entry(&mut document, modop, guid, text, &path)?;
            }
            document.to_bytes()
        } else {
            render_new_gui_text_file(guid, text).into_bytes()
        };
        plans.push((path, bytes));
    }
    let mut written_files = Vec::new();
    for (path, bytes) in plans {
        write_bytes(&path, &bytes)?;
        written_files.push(path);
    }
    Ok(GuiTextWriteReport {
        skipped_below_threshold: false,
        replaced_entries,
        written_files,
    })
}

/// The text files in `gui_dir` that are not in [`GAME_TEXT_FILES`], sorted.
///
/// The original copies a session's texts to Brazilian and Portuguese as well
/// (77526, 77540), and an earlier build of this program gave every mod both.
/// The game cannot show these languages, so no new file is made for them; one
/// that exists is changed together with the others. The GUID checks read
/// every text file, and a stale one would keep a removed number "in use".
pub fn other_text_files(gui_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(gui_dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(modtool_core::files::is_file)
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            name.starts_with("texts_")
                && name.ends_with(".xml")
                && !GAME_TEXT_FILES.contains(&name.as_str())
        })
        .collect();
    modtool_core::files::sort_paths_as_windows(&mut found);
    found
}

/// Port of `REMOVEGUITEXT` (53838–53851).
///
/// `mod_root` is the mod folder; all existing `texts_*.xml` files are scanned
/// and `<ModOp>/<Text>` entries with a matching GUID are removed. Missing
/// files are reported (the original showed an info message for each). Files
/// with no matching entry are left byte-identical.
pub fn remove_gui_text(
    mod_root: &Path,
    guid: &str,
) -> Result<RemoveGuiTextReport, TranslationError> {
    let gui_dir = mod_gui_dir(mod_root);
    let mut report = RemoveGuiTextReport::default();
    let mut writes: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for path in GAME_TEXT_FILES
        .into_iter()
        .map(|file| gui_dir.join(file))
        .chain(other_text_files(&gui_dir))
    {
        if !path.exists() {
            report.missing_files.push(path);
            continue;
        }
        let mut document = read_xml_document(&path)?;
        let removed = remove_modop_text_entries(&mut document, guid, &path)?;
        if removed > 0 {
            report.removed_entries += removed;
            report.changed_files.push(path.clone());
            writes.push((path, document.to_bytes()));
        }
    }
    for (path, bytes) in writes {
        write_bytes(&path, &bytes)?;
    }
    Ok(report)
}
