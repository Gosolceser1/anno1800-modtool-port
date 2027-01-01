//! Game text cache used by `TEXTFORID` (AssetEditor.decoded.au3 44854-44866).
//!
//! The original reads `Temp/texts_<language>.cache`, made of the texts that the
//! editors need. The game's `texts_<language>.xml` is only read without it.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};

use quick_xml::Reader;
use quick_xml::events::Event;

/// `GUID -> localized text` dictionary (TEXTFORID). Copies share their
/// entries like the original's `$ODICTIONARY`: a new text is known everywhere.
#[derive(Debug, Default, Clone)]
pub struct GameTexts {
    map: Arc<RwLock<HashMap<String, String>>>,
}

impl GameTexts {
    fn map(&self) -> RwLockReadGuard<'_, HashMap<String, String>> {
        self.map.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// Parse a `texts_<lang>.xml` file of the game or of a mod (44538-44544).
    pub fn load(path: &Path) -> Result<Self, String> {
        let file =
            File::open(path).map_err(|error| format!("cannot open {}: {error}", path.display()))?;
        Self::read(BufReader::new(file), path)
    }

    /// The same for a text file that was read out of an archive of the game.
    pub fn from_bytes(bytes: &[u8], name: &str) -> Result<Self, String> {
        Self::read(bytes, Path::new(name))
    }

    fn read(source: impl std::io::BufRead, path: &Path) -> Result<Self, String> {
        let mut reader = Reader::from_reader(source);
        reader.config_mut().trim_text(false);
        let mut buffer = Vec::new();
        let mut map = HashMap::new();
        let mut stack: Vec<Vec<u8>> = Vec::new();
        let mut guid = String::new();
        let mut text = String::new();
        // `//Text[GUID]`: below `TextExport` in the game, below `ModOp` in mods.
        let entry = |stack: &[Vec<u8>]| -> bool {
            let mut open = stack.iter().rev();
            open.next().is_some_and(|name| name == b"Text")
                && open.next().is_none_or(|parent| parent != b"Text")
        };
        let inside = |stack: &[Vec<u8>], name: &[u8]| -> bool {
            stack
                .split_last()
                .is_some_and(|(last, parents)| last == name && entry(parents))
        };
        loop {
            buffer.clear();
            match reader.read_event_into(&mut buffer) {
                Ok(Event::Start(element)) => {
                    let name = element.name().as_ref().to_vec();
                    stack.push(name);
                    if entry(&stack) {
                        guid.clear();
                        text.clear();
                    }
                }
                Ok(Event::End(element)) => {
                    if element.name().as_ref() == b"Text" && entry(&stack) {
                        let g = guid.trim().to_owned();
                        // A text the game never wrote is no name (192423: "Â§--192423--Â§").
                        if !g.is_empty() && !modtool_core::game_text::is_placeholder(&text) {
                            // First occurrence wins, like the original cache load
                            // (`If Not $ODICTIONARY.Exists($ARR[1]) Then Add`,
                            // 44243) and `TXTCORRECTSTRANGEHEX` (44215–44219)
                            // removes zero-width spaces.
                            map.entry(g).or_insert_with(|| text.replace('\u{200b}', ""));
                        }
                    }
                    stack.pop();
                }
                Ok(Event::Text(value)) => {
                    let unescaped = value
                        .unescape()
                        .map(|cow| cow.into_owned())
                        .unwrap_or_default();
                    if inside(&stack, b"GUID") {
                        guid.push_str(&unescaped);
                    } else if inside(&stack, b"Text") {
                        text.push_str(&unescaped);
                    }
                }
                Ok(Event::CData(value)) => {
                    if inside(&stack, b"Text") {
                        text.push_str(&String::from_utf8_lossy(value.as_ref()));
                    }
                }
                Ok(Event::Eof) => break,
                Err(error) => {
                    return Err(format!(
                        "cannot parse {} at byte {}: {error}",
                        path.display(),
                        reader.error_position()
                    ));
                }
                _ => {}
            }
        }
        Ok(Self {
            map: Arc::new(RwLock::new(map)),
        })
    }

    /// The text table in `Temp` (`CREATELANGUAGE`, 44247).
    pub fn load_table(path: &Path) -> std::io::Result<Self> {
        let map = modtool_features::translation::read_text_table(path)?;
        Ok(Self {
            map: Arc::new(RwLock::new(map)),
        })
    }

    /// `ADDTEXT` (53357): add or replace one text.
    pub fn insert(&self, id: &str, text: &str) {
        self.map
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.trim().to_owned(), text.replace('\u{200b}', ""));
    }

    /// Add a text unless the object already has one.
    pub fn insert_missing(&self, id: &str, text: &str) {
        if !self.contains(id) {
            self.insert(id, text);
        }
    }

    /// All `(GUID, text)` entries, sorted by GUID text.
    pub fn pairs(&self) -> Vec<(String, String)> {
        let map = self.map();
        let mut pairs: Vec<_> = map
            .iter()
            .map(|(id, text)| (id.clone(), text.clone()))
            .collect();
        pairs.sort();
        pairs
    }

    /// `READMODLANGTEXT` (44531): the texts of a mod replace the game's.
    /// `[AssetData(guid) Text]` means the text of that object.
    pub fn overlay(&self, path: &Path) -> Result<(), String> {
        for (id, text) in Self::load(path)?.pairs() {
            let text = if text.contains("[AssetData(") {
                self.text_for_id(&text.replace("[AssetData(", "").replace(") Text]", ""))
            } else {
                text
            };
            self.insert(&id, &text);
        }
        Ok(())
    }

    /// Texts of all active mods below `mods` (`CreateCache`).
    pub fn overlay_mods(&self, mods: &Path, file: &str) {
        let mut folders: Vec<_> = std::fs::read_dir(mods)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                !name.starts_with('-') && !name.starts_with('.')
            })
            .map(|entry| entry.path().join("data/config/gui").join(file))
            .filter(|path| path.is_file())
            .collect();
        folders.sort();
        for path in folders {
            if let Err(error) = self.overlay(&path) {
                eprintln!("warning: {error}");
            }
        }
    }

    /// Number of loaded entries (for startup diagnostics/tests).
    pub fn len(&self) -> usize {
        self.map().len()
    }

    pub fn is_empty(&self) -> bool {
        self.map().is_empty()
    }

    /// `TEXTFORID` (44854–44866): look up the localized text; fall back to the
    /// id itself. Empty text returns `""`; a dictionary hit returns the text
    /// with `&amp;` unescaped to `&` (44858); the id `"0"` falls back to `""`
    /// (44863–44864). (The port additionally trims surrounding whitespace.)
    pub fn text_for_id(&self, id: &str) -> String {
        let id = id.trim();
        if id.is_empty() {
            return String::new();
        }
        match self.map().get(id) {
            Some(text) => text.replace("&amp;", "&"),
            None if id == "0" => String::new(),
            None => id.to_owned(),
        }
    }

    /// The same texts for the parts of the program that change them.
    pub fn dictionary(&self) -> modtool_features::translation::GameTextDictionary {
        modtool_features::translation::GameTextDictionary::from_pairs(self.pairs())
    }

    /// Whether an explicit text exists for this GUID.
    pub fn contains(&self, id: &str) -> bool {
        self.map().contains_key(id.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_texts(name: &str, xml: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join(name);
        std::fs::write(&path, xml).expect("write texts fixture");
        (temp, path)
    }

    #[test]
    fn loads_entries_first_occurrence_wins_and_strips_zero_width_spaces() {
        let (_temp, path) = write_texts(
            "texts_english.xml",
            "<TextExport><Texts>\
             <Text><GUID>1010253</GUID><Text>Cotton</Text></Text>\
             <Text><GUID>1010253</GUID><Text>Duplicate ignored</Text></Text>\
             <Text><GUID>302</GUID><Text>Goods &amp; Production Buildings</Text></Text>\
             <Text><GUID>999</GUID><Text>Zero\u{200b}Width</Text></Text>\
             <Text><GUID>1000</GUID><Text><![CDATA[CData & Text]]></Text></Text>\
             </Texts></TextExport>",
        );
        let texts = GameTexts::load(&path).expect("load texts");
        assert_eq!(texts.len(), 4);
        assert_eq!(texts.text_for_id("1010253"), "Cotton");
        assert_eq!(texts.text_for_id("302"), "Goods & Production Buildings");
        assert_eq!(texts.text_for_id("999"), "ZeroWidth");
        assert_eq!(texts.text_for_id("1000"), "CData & Text");
    }

    /// "Effects lists" of the factory editor showed `Â§--192423--Â§` as the name of a list
    /// (the owner's picture of 2027-01-01): the game's mark for a text never written.
    #[test]
    fn the_mark_for_a_text_never_written_is_no_name() {
        let (_temp, path) = write_texts(
            "texts_english.xml",
            "<TextExport><Texts>\
             <Text><GUID>192423</GUID><Text>\u{c2}\u{a7}--192423--\u{c2}\u{a7}</Text></Text>\
             <Text><GUID>192424</GUID><Text>All Production Buildings</Text></Text>\
             </Texts></TextExport>",
        );
        let texts = GameTexts::load(&path).expect("load texts");
        assert_eq!(texts.len(), 1);
        assert!(!texts.contains("192423"));
        assert_eq!(texts.text_for_id("192423"), "192423");
        // The list of the tool may name it then.
        texts.insert_missing("192423", "all engineer production");
        assert_eq!(texts.text_for_id("192423"), "all engineer production");
    }

    /// A mod adds its texts below `ModOp`; a text without a number is a change
    /// of a game text and has no object.
    #[test]
    fn texts_of_a_mod_replace_those_of_the_game() {
        let (_temp, path) = write_texts(
            "texts_english.xml",
            "<?xml version=\"1.0\"?><ModOps>\r\n<ModOp Type=\"add\" Path=\"/TextExport/Texts\">\r\n\
             <Text>\r\n<GUID>1400000003</GUID>\r\n<Text>My menu</Text>\r\n</Text>\r\n\
             <Text><GUID>7</GUID><Text>[AssetData(1400000003) Text]</Text></Text>\r\n</ModOp>\r\n\
             <ModOp Type=\"replace\" Path=\"/TextExport/Texts/Text[GUID='8']/Text\"><Text>x</Text></ModOp>\
             </ModOps>",
        );
        let texts = GameTexts::default();
        texts.insert("7", "Old");
        texts.overlay(&path).unwrap();
        texts.overlay(&path).unwrap();
        assert_eq!(texts.text_for_id("1400000003"), "My menu");
        assert_eq!(texts.text_for_id("7"), "My menu");
        assert_eq!(texts.len(), 2);
    }

    #[test]
    fn text_for_id_matches_autoit_fallback_and_ampersand_rules() {
        let (_temp, path) = write_texts(
            "texts_german.xml",
            "<TextExport><Texts>\
             <Text><GUID>1010253</GUID><Text>Baumwolle &amp;amp; Co</Text></Text>\
             <Text><GUID>0</GUID><Text>Zero entry</Text></Text>\
             </Texts></TextExport>",
        );
        let texts = GameTexts::load(&path).expect("load texts");
        // quick-xml unescapes `&amp;amp;` to `&amp;`; TEXTFORID replaces the
        // remaining `&amp;` with `&` (44858).
        assert_eq!(texts.text_for_id("1010253"), "Baumwolle & Co");
        // Explicit "0" entry is returned; without an entry TEXTFORID("0") is "".
        assert_eq!(texts.text_for_id("0"), "Zero entry");
        assert!(texts.contains("0"));
        let empty = GameTexts::default();
        assert_eq!(empty.text_for_id("0"), "");
        assert_eq!(empty.text_for_id("  "), "");
        assert_eq!(empty.text_for_id("1010253"), "1010253");
        // Missing ids fall back to the trimmed id itself.
        assert_eq!(texts.text_for_id(" 424242 "), "424242");
    }

    /// The table names objects through their skin; a text that is not in it
    /// belongs to nothing the editors show.
    #[test]
    fn the_table_decides_which_texts_exist() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("texts_English.cache");
        std::fs::write(&path, "80154->Imperial Command Ship\r\n").unwrap();
        let texts = GameTexts::load_table(&path).unwrap();
        assert_eq!(texts.text_for_id("80154"), "Imperial Command Ship");
        assert_eq!(texts.text_for_id("999"), "999");
    }
}
