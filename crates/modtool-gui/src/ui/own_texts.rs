//! German for the texts the port shows that the original has no German line for: its own new
//! notices, and texts the original hands to its translation without a line in `trans_ger.xml`
//! (`program/translations_data.rs` is made from that file and is not edited by hand).
//!
//! A text that also stands on a button or a label has no line here: a control takes its German
//! text from the table of its window, and the same words must read the same everywhere
//! ("Import" and "History" are such texts, and German as they are).

/// (English, German), in the order of the English texts. The English text is what the code
/// hands to [`translate`](super::form::translate); parts that vary (names, paths, reasons) are
/// joined to the translated sentence by the caller.
pub(crate) const OWN_DE: &[(&str, &str)] = &[
    ("Choose image", "Bild wählen"),
    ("Choose language", "Sprache wählen"),
    ("Cleaning...", "Aufräumen..."),
    ("Creating icon library...", "Erstelle Icon-Bibliothek..."),
    (
        "Error restoring backup.",
        "Fehler beim Wiederherstellen der Sicherheitskopie.",
    ),
    ("Error!", "Fehler!"),
    ("Extracting...", "Entpacke..."),
    ("Illegal name:", "Ungültiger Name:"),
    ("Influence Cost Type", "Art der Einflusskosten"),
    ("Invalid output folder.", "Ungültiger Ausgabeordner."),
    ("Select output folder", "Ausgabeordner wählen"),
    ("Shipyard", "Werft"),
    ("empty", "leer"),
    ("invalid", "ungültig"),
];

/// The German line of a text of the port.
pub(crate) fn own_de(key: &str) -> Option<&'static str> {
    OWN_DE
        .binary_search_by(|(english, _)| english.cmp(&key))
        .ok()
        .map(|index| OWN_DE[index].1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::translations_data::TR_DE;
    use crate::ui::form::{Lang, translate};

    #[test]
    fn the_table_is_in_order_without_doubles_and_without_texts_of_the_original() {
        for pair in OWN_DE.windows(2) {
            assert!(
                pair[0].0 < pair[1].0,
                "{:?} before {:?}",
                pair[0].0,
                pair[1].0
            );
        }
        for (english, german) in OWN_DE {
            assert!(!english.is_empty() && !german.is_empty(), "{english:?}");
            assert_ne!(english, german, "{english:?}");
            assert!(
                TR_DE.iter().all(|(original, _)| original != english),
                "{english:?} has a line in trans_ger.xml already"
            );
        }
    }

    /// The round of 2027-01-01 01:28 failed on this: "Import" had a line here, so the chooser of
    /// the ship editor said "Importieren" and the button beside it "Import".
    #[test]
    fn no_text_of_a_button_or_a_label_has_a_line_here() {
        use crate::tables::{FORMS, buildings, item, product, public, vehicle};
        let editors = [
            buildings::FARM_CONTROLS,
            buildings::FARM_EXTRAS_CONTROLS,
            buildings::FACTORY_CONTROLS,
            buildings::FACTORY_EXTRAS_CONTROLS,
            item::ITEM_CONTROLS,
            product::PRODUCT_CONTROLS,
            public::PUBLIC_CONTROLS,
            vehicle::VEHICLE_CONTROLS,
        ];
        let controls = FORMS
            .iter()
            .map(|form| form.controls)
            .chain(editors)
            .flatten();
        let mut seen = 0;
        for control in controls {
            seen += 1;
            for text in [
                control.text_key,
                control.text_en,
                control.tooltip_key,
                control.tooltip_en,
            ] {
                assert_eq!(own_de(text), None, "{} {text:?}", control.instance);
            }
        }
        assert!(seen > 2000, "{seen} controls");
    }

    #[test]
    fn a_text_of_the_port_is_shown_in_german() {
        assert_eq!(translate(Lang::German, "Choose image"), "Bild wählen");
        assert_eq!(translate(Lang::German, "invalid"), "ungültig");
        // Other languages keep the English text, and the original's own lines come first.
        assert_eq!(translate(Lang::English, "Choose image"), "Choose image");
        assert_eq!(translate(Lang::French, "Shipyard"), "Shipyard");
        assert_eq!(translate(Lang::German, "Saving..."), "Speichern...");
        assert_eq!(own_de("Saving..."), None);
        // A text of a button stays what the button says.
        assert_eq!(translate(Lang::German, "Import"), "Import");
    }
}
