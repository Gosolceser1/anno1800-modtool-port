//! The six canonical Anno 1800 ModOp `Type` spellings.
//!
//! The Anno Mod Loader documentation and its `modops7.json`/`modops8.json`
//! checker data list exactly these six values: `add`, `addNextSibling`,
//! `addPrevSibling`, `remove`, `replace`, `merge`. Every writer of the port
//! takes its `Type` spelling from here, so no writer holds a spelling of its
//! own. Readers compare without regard to ASCII case, because the loader
//! accepts every casing and mods in the wild use older spellings such as
//! `Replace`, `AddNextSibling`, `addnextSibling` and `addprevsibling`.

/// `Type="add"`
pub const ADD: &str = "add";
/// `Type="addNextSibling"`
pub const ADD_NEXT_SIBLING: &str = "addNextSibling";
/// `Type="addPrevSibling"`
pub const ADD_PREV_SIBLING: &str = "addPrevSibling";
/// `Type="remove"`
pub const REMOVE: &str = "remove";
/// `Type="replace"`
pub const REPLACE: &str = "replace";
/// `Type="merge"`
pub const MERGE: &str = "merge";

/// The six canonical spellings in documentation order.
pub const ALL: [&str; 6] = [
    ADD,
    ADD_NEXT_SIBLING,
    ADD_PREV_SIBLING,
    REMOVE,
    REPLACE,
    MERGE,
];

/// Exact, case-sensitive membership in the canonical set.
pub fn is_canonical(value: &str) -> bool {
    ALL.contains(&value)
}

/// The loader's rule for reading `Type`: ASCII case does not matter.
pub fn is_type(actual: &str, expected: &str) -> bool {
    actual.eq_ignore_ascii_case(expected)
}

/// The spelling of the loader's documentation for a `Type` written in any case; `None` for a
/// word that is no operation.
pub fn canonical(value: &str) -> Option<&'static str> {
    ALL.into_iter()
        .find(|name| name.eq_ignore_ascii_case(value))
}

/// `xml` with the `Type` of every `<ModOp>` in the spelling of the loader's documentation:
/// for text the port passes on without having written it, such as a shipped template (the
/// intro mod of the original says `AddNextSibling`). Only those letters change; everything
/// else stays byte for byte, comments and other elements included. `None` when there is
/// nothing to change.
pub fn with_canonical_types(xml: &str) -> Option<String> {
    let document = crate::asset_xml::Document::parse(xml).ok()?;
    let text = document.source();
    // Whatever stands before the text the positions count in (a byte order mark) is kept.
    let mut out = String::from(xml.strip_suffix(text)?);
    let mut done = 0;
    let mut changed = false;
    for op in document.descendants_named(document.root(), "ModOp") {
        let Some(written) = document.attr(op, "Type") else {
            continue;
        };
        let Some(name) = canonical(&written).filter(|name| *name != &*written) else {
            continue;
        };
        let Some(place) = document.attr_value_source_span(op, "Type") else {
            continue;
        };
        if place.start < done {
            continue;
        }
        out.push_str(&text[done..place.start]);
        out.push_str(name);
        done = place.end;
        changed = true;
    }
    out.push_str(&text[done..]);
    changed.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_six_names_are_exact_and_unique() {
        assert_eq!(
            ALL,
            [
                "add",
                "addNextSibling",
                "addPrevSibling",
                "remove",
                "replace",
                "merge"
            ]
        );
        for name in ALL {
            assert!(is_canonical(name), "{name}");
        }
        for old in [
            "Add",
            "AddNextSibling",
            "addnextsibling",
            "addnextSibling",
            "addprevsibling",
            "Replace",
            "Remove",
            "Merge",
        ] {
            assert!(!is_canonical(old), "{old}");
            assert!(ALL.iter().any(|name| is_type(old, name)), "{old}");
        }
    }

    #[test]
    fn any_case_gives_the_documented_spelling() {
        for (written, documented) in [
            ("AddNextSibling", "addNextSibling"),
            ("addnextSibling", "addNextSibling"),
            ("ADDPREVSIBLING", "addPrevSibling"),
            ("Replace", "replace"),
            ("merge", "merge"),
        ] {
            assert_eq!(canonical(written), Some(documented));
        }
        // The loader compares the whole value: a blank makes it no operation.
        for none in ["", " add", "add ", "append", "addNext"] {
            assert_eq!(canonical(none), None, "{none:?}");
        }
    }

    #[test]
    fn only_the_types_of_operations_are_respelled() {
        // The intro mod the original ships, and everything that must stay.
        let shipped = "\u{feff}<?xml version=\"1.0\"?>\r\n<ModOps>\r\n  <!-- <ModOp Type=\"Replace\"/> -->\r\n  <ModOp GUID=\"300015\" Type=\"AddNextSibling\" Path=\"/\">\r\n    <Asset><Item Type=\"Replace\"/><![CDATA[<ModOp Type=\"Add\">]]></Asset>\r\n  </ModOp>\r\n  <ModOp Type='addprevsibling' GUID='1' Path=\"/Values[Type='Add']\"/>\r\n  <ModOp Type=\"add\" GUID=\"2\"/>\r\n  <ModOp Type=\"Append\" GUID=\"3\"/>\r\n</ModOps>\r\n";
        let spelled = with_canonical_types(shipped).unwrap();
        assert_eq!(
            spelled,
            shipped
                .replace(
                    "Type=\"AddNextSibling\" Path",
                    "Type=\"addNextSibling\" Path"
                )
                .replace("Type='addprevsibling'", "Type='addPrevSibling'")
        );
        assert_eq!(spelled.len(), shipped.len());
        // Nothing to change: the text is not made anew.
        assert_eq!(with_canonical_types(&spelled), None);
        assert_eq!(with_canonical_types("no xml at all"), None);
        assert_eq!(with_canonical_types(""), None);
    }
}
