//! The written mod holds only what the mod loader of Anno 1800 reads.
//!
//! The loader of Anno 117 knows more: the short way of writing an operation,
//! `Property=`, `MaxRepeat`, `SkipParent` and `<ModValue>`. Anno 1800 leaves an
//! operation written so undone without a word, so none of it may be written.
//! The short way is refused by the check of the operations already (it has no
//! `Type`); this refuses the rest.

/// What only Anno 117 reads, as an attribute of an operation.
const ATTRIBUTES: [&str; 3] = ["Property", "MaxRepeat", "SkipParent"];
/// What only Anno 117 reads, as an element.
const ELEMENT: &str = "ModValue";

/// The first thing in `text` that Anno 1800 does not read, as a sentence.
pub(super) fn not_for_anno_1800(text: &str) -> Option<String> {
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        if let Some(comment) = rest.strip_prefix("!--") {
            rest = comment.split_once("-->").map_or("", |(_, after)| after);
            continue;
        }
        let end = tag_end(rest);
        let tag = &rest[..end];
        rest = &rest[end..];
        let name_end = tag
            .find(|c: char| c.is_whitespace() || c == '/' || c == '>')
            .unwrap_or(tag.len());
        let name = &tag[..name_end];
        if name.eq_ignore_ascii_case(ELEMENT) {
            return Some(format!("<{name}> is read by Anno 117 only"));
        }
        if !name.eq_ignore_ascii_case("ModOp") {
            continue;
        }
        for attribute in attribute_names(&tag[name_end..]) {
            if ATTRIBUTES
                .iter()
                .any(|known| known.eq_ignore_ascii_case(attribute))
            {
                return Some(format!("{attribute}= is read by Anno 117 only"));
            }
        }
    }
    None
}

/// Where the tag that starts `text` ends; a `>` inside a quoted value is no end.
fn tag_end(text: &str) -> usize {
    let mut quote = None;
    for (at, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), _) if open == c => quote = None,
            (None, '>') => return at,
            _ => {}
        }
    }
    text.len()
}

/// The names of the attributes in the rest of a start tag.
fn attribute_names(mut rest: &str) -> Vec<&str> {
    let mut names = Vec::new();
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        let Some(equals) = rest.find('=') else {
            return names;
        };
        names.push(rest[..equals].trim());
        let value = rest[equals + 1..].trim_start();
        let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            return names;
        };
        let Some(close) = value[1..].find(quote) else {
            return names;
        };
        rest = &value[close + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::not_for_anno_1800;

    #[test]
    fn what_anno_1800_reads_is_let_through() {
        let text = "<ModOps>\n  <ModOp Type=\"add\" GUID=\"1,2\" Path=\"/Values/A[B='MaxRepeat']\" Condition=\"#x\">\n    <Property>1</Property>\n  </ModOp>\n  <ModOp Type='remove' GUID='3' Path='/Values/SkipParent'/>\n  <!-- <ModOp Type=\"add\" MaxRepeat=\"2\"/> <ModValue/> -->\n</ModOps>";
        assert_eq!(not_for_anno_1800(text), None);
    }

    #[test]
    fn what_only_anno_117_reads_is_named() {
        for (text, word) in [
            (
                "<ModOp Type=\"add\" GUID=\"1\" Property=\"/Values/A\"/>",
                "Property",
            ),
            (
                "<ModOp GUID=\"1\" Type=\"add\" Path=\"/a>b\" maxrepeat='3'>",
                "maxrepeat",
            ),
            (
                "<ModOp Type=\"add\" GUID=\"1\"\n  SkipParent = \"1\" Path=\"/x\">",
                "SkipParent",
            ),
            (
                "<ModOp Type=\"add\" GUID=\"1\" Path=\"/x\"><A><ModValue Add=\"1\"/></A></ModOp>",
                "ModValue",
            ),
        ] {
            let found = not_for_anno_1800(text).unwrap_or_default();
            assert!(found.contains(word), "{text}: {found}");
        }
    }
}
