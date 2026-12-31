//! The `ExpeditionAttribute` of items and ships.

use modtool_core::asset_xml::{Document, XmlError};

/// What the asset had there before it was saved.
pub(crate) struct ExpeditionText {
    values: String,
    own: Option<String>,
}

impl ExpeditionText {
    /// `values` is the path of the `Values` of the asset.
    pub(crate) fn of(document: &Document, values: &str) -> Self {
        let text = |path: &str| document.value(&format!("{values}/{path}"));
        let description = text("Standard/InfoDescription");
        Self {
            values: values.to_owned(),
            own: text("ExpeditionAttribute/FluffText")
                .filter(|own| !own.is_empty() && Some(own) != description.as_ref()),
        }
    }

    /// Completes the saved expedition. A text of its own stays; the original replaces it by the
    /// description (56659, 59550). After a change it needs a difficulty, or no expedition offers
    /// it (56658, 59549).
    pub(crate) fn finish(self, document: &mut Document, changed: bool) -> Result<(), XmlError> {
        let expedition = format!("{}/ExpeditionAttribute", self.values);
        if let Some(own) = &self.own {
            document.replace_node(&expedition, "FluffText", own)?;
        }
        let difficulty = document.value(&format!("{expedition}/ItemDifficulties"));
        if changed && difficulty.is_none_or(|text| text.is_empty()) {
            document.replace_node(&expedition, "ItemDifficulties", "Hard")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(before: &str) -> Option<String> {
        let mut document = Document::parse(&format!(
            "<Values><Standard><InfoDescription>1</InfoDescription></Standard>\
             <ExpeditionAttribute>{before}</ExpeditionAttribute></Values>"
        ))
        .unwrap();
        let text = ExpeditionText::of(&document, "Values");
        document
            .replace_node("Values/ExpeditionAttribute", "FluffText", "2")
            .unwrap();
        text.finish(&mut document, false).unwrap();
        document.value("Values/ExpeditionAttribute/FluffText")
    }

    #[test]
    fn only_a_text_of_its_own_stays() {
        assert_eq!(
            saved("<FluffText>7</FluffText>").as_deref(),
            Some("7"),
            "own"
        );
        assert_eq!(
            saved("<FluffText>1</FluffText>").as_deref(),
            Some("2"),
            "the description"
        );
        assert_eq!(saved("").as_deref(), Some("2"));
    }
}
