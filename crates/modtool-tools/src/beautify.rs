//! `BeautifyXML.exe` and the function `BEAUTIFYXML` around it: the layout of
//! every file the program saves, and the comments with the German names behind
//! GUIDs (`-c`). A comment follows an element that `properties.xml` lists, that
//! has no children and whose text translates to more than 3 characters; old
//! comments go, except those with `Author:` or `Autor:`.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use modtool_core::asset_xml::Document;
use serde::Serialize;

use crate::common::{
    ToolsError, all_comment_nodes, insert_localized_comments, read_dictionary_file,
    read_properties_file,
};
use crate::pretty::serialize_pretty;

/// Report of a `commentFile` pass.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CommentFileReport {
    pub removed_comments: usize,
    pub comments_inserted: usize,
    pub skipped_invalid_comments: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// `BEAUTIFYXML` (44109) of the main program for a ModOps document: what stands
/// before `<ModOps>` (the author comment) moves into it, the XML declaration
/// goes, then `BeautifyXML.exe` formats the file.
pub fn beautify_modops(xml: &str) -> Result<String, ToolsError> {
    // The text is decoded already, so a declared encoding must not count.
    let xml = xml.trim_start_matches('\u{feff}').trim_start();
    let body = match xml.strip_prefix("<?xml") {
        Some(rest) => rest.split_once("?>").map_or(xml, |(_, body)| body),
        None => xml,
    };
    let mut document = Document::parse(body)?;
    // MSXML writes comments before <ModOps> into the same line, so the line
    // filter of BEAUTIFYXML drops them: no mod has its "Author:" comment.
    let top: Vec<_> = document.children(document.root()).collect();
    for node in top {
        if document.comment(node).is_some() {
            document.remove(node)?;
        }
    }
    let text = serialize_pretty(&document);
    let is_frame = |line: &&str| {
        let line = line.to_ascii_lowercase();
        ["<modops>", "</modops>", "<modops />", "<?xml "]
            .iter()
            .any(|tag| line.contains(tag))
    };
    let lines: Vec<&str> = text.lines().filter(|line| !is_frame(line)).collect();
    let framed = format!("<ModOps>\n{}\n</ModOps>", lines.join("\n"));
    let text = serialize_pretty(&Document::parse(&framed)?);
    // .NET keeps both tags of an element that was read with both.
    let empty = "<ModOps />";
    Ok(match text == empty {
        true => "<ModOps>\r\n</ModOps>".to_owned(),
        false => text,
    })
}

/// Write the ModOps document `xml` to `path` like every save of the original
/// ends: [`beautify_modops`].
pub fn write_modops(path: &Path, xml: &str) -> Result<(), ToolsError> {
    crate::common::write_atomic(path, beautify_modops(xml)?.as_bytes())
}

/// Remove every comment that does not contain `Author:` or `Autor:`.
///
/// C# `commentFile` lines 132-138: `if (!item.Value.Contains("Author:") &&
/// !item.Value.Contains("Autor:")) item.ParentNode.RemoveChild(item);`.
/// Top-level comments are included (C# `//comment()`).
pub fn remove_non_author_comments(document: &mut Document) -> Result<usize, ToolsError> {
    let comments = all_comment_nodes(document);
    let mut removed = 0;
    for comment in comments {
        let value = document.comment(comment).unwrap_or("");
        if !value.contains("Author:")
            && !value.contains("Autor:")
            && document.parent(comment).is_some()
        {
            document.remove(comment)?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// Port of `commentFile`'s in-memory transformation (lines 128-185): remove
/// non-author comments, then insert localized comments after whitelisted
/// property elements. The caller saves the document.
///
/// C# reloaded the file between Main's save and commentFile; the port applies
/// the same steps to the in-memory document before its single atomic save.
pub fn comment_file(
    document: &mut Document,
    property_names: &HashSet<String>,
    translator: &HashMap<String, String>,
) -> CommentFileReport {
    let mut report = CommentFileReport::default();
    match remove_non_author_comments(document) {
        Ok(removed) => report.removed_comments = removed,
        Err(error) => {
            report
                .warnings
                .push(format!("could not remove old comments: {error}"));
            return report;
        }
    }
    let inserted = insert_localized_comments(document, property_names, translator);
    report.comments_inserted = inserted.inserted;
    report.skipped_invalid_comments = inserted.skipped_invalid;
    report.warnings.extend(inserted.warnings);
    report
}

/// C# `ReadDictionary` free function (loads a texts XML).
pub fn read_dictionary(texts_path: &Path) -> Result<HashMap<String, String>, ToolsError> {
    read_dictionary_file(texts_path)
}

/// C# `ReadProperties` free function.
pub fn read_properties(properties_path: &Path) -> Result<HashSet<String>, ToolsError> {
    read_properties_file(properties_path)
}

/// C# `translate` free function.
pub fn translate(translator: &HashMap<String, String>, guid: &str) -> String {
    crate::common::translate_text(translator, guid)
}
