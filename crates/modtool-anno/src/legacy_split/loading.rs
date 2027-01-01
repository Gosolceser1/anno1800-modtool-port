//! "Templates, properties and texts (`ReadDictionary`, `ReadProperties`)."

use modtool_core::xml::XmlFileError;

use super::*;

impl From<XmlFileError> for LegacySplitError {
    fn from(error: XmlFileError) -> Self {
        match error {
            XmlFileError::Io(path, source) => Self::Io { path, source },
            XmlFileError::Xml(path, source) => Self::XmlFile { path, source },
        }
    }
}

/// Port of `ReadDictionary` (lines 583-594): `//Texts/Text/GUID` ->
/// `//Texts/Text/Text`. `InnerText` is the C# DOM value (insignificant
/// whitespace stripped). Missing or malformed entries are skipped instead of
/// throwing; duplicate GUIDs keep the last value (C# `Dictionary.Add` threw).
pub fn read_translator(texts: &Document) -> HashMap<String, String> {
    let mut translator = HashMap::new();
    for element in element_ids(texts) {
        if texts.name(element) != Some("Text") {
            continue;
        }
        let is_texts_entry =
            texts.parent(element).and_then(|parent| texts.name(parent)) == Some("Texts");
        if !is_texts_entry {
            continue;
        }
        let (Some(guid_node), Some(text_node)) =
            (texts.child(element, "GUID"), texts.child(element, "Text"))
        else {
            continue;
        };
        let guid = csharp_inner_text(texts, guid_node);
        let value = csharp_inner_text(texts, text_node);
        // The game's mark for a text that was never written is no name: the file of such
        // an object is named after the object, as the files of all objects without a text.
        if modtool_core::game_text::is_placeholder(&value) {
            continue;
        }
        translator.insert(guid, value);
    }
    translator
}

/// Port of `ReadProperties` (lines 959-976): every element whose `InnerText`
/// equals `"0"` contributes its element name. Only membership is used later
/// (C# `List<string>.Contains`).
pub fn read_property_names(properties: &Document) -> HashSet<String> {
    let mut names = HashSet::new();
    for element in element_ids(properties) {
        if csharp_inner_text(properties, element) == "0"
            && let Some(name) = properties.name(element)
        {
            names.insert(name.to_owned());
        }
    }
    names
}
