//! `modtool.tag` / `modtool.desc` generation and the legacy `FIXMODTAGS`
//! comment convention.
//!
//! Recovered evidence:
//!
//! * `CREATEMODTAG` (5.5 lines 69447–69461) writes
//!   `[ModTool]`, the content type, a blank line, `GUIDs used:` and one
//!   `//Standard/GUID` value per line.
//! * `FIXMODTAGS` (5.5 lines 43360–43410) inserts `<!-- ModTool <tag line 2> -->`
//!   after `<ModOps>` when the tag has more than two lines and the assets file
//!   does not already carry a `<!-- ModTool ` comment. This module applies that
//!   normalization to generated metadata.
//! * `modtool.desc` is a free-form description file (`package_info.txt` in the
//!   package flow).

use modtool_core::asset_xml::{NodeKind, XmlError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::guid::Guid;
use crate::modops::ModOpsDocument;

/// Metadata that generates the two ModTool sidecar files of a mod folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModMetadata {
    /// `modtool.tag` line 2 (e.g. `Product`, `Farm`, `Factory`, `Item`,
    /// `Vehicle`, `Public`, `Trigger`, `MOD package`, …).
    pub content_type: String,
    /// Optional `modtool.desc` body. Written verbatim when supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl ModMetadata {
    pub fn new(content_type: impl Into<String>) -> Self {
        Self {
            content_type: content_type.into(),
            description: None,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Check that the content type can be written as a tag line and as an XML
    /// comment. Descriptions are written verbatim and are not restricted.
    pub fn validate(&self) -> Result<(), MetadataError> {
        if self.content_type.trim().is_empty() {
            return Err(MetadataError::EmptyContentType);
        }
        if self.content_type.chars().any(|ch| ch == '\r' || ch == '\n') {
            return Err(MetadataError::LineBreakInContentType);
        }
        if self.content_type.chars().any(char::is_control) {
            return Err(MetadataError::ControlCharacterInContentType);
        }
        if self.content_type.contains("--") {
            return Err(MetadataError::CommentDelimiterInContentType);
        }
        Ok(())
    }

    /// Render `modtool.tag` exactly in the format written by `CREATEMODTAG`:
    ///
    /// ```text
    /// [ModTool]
    /// <content type>
    ///
    /// GUIDs used:
    /// <guid>...
    /// ```
    ///
    /// The caller is expected to have called [`ModMetadata::validate`]. Lines
    /// are separated by `\n`; the legacy AutoIt build wrote CRLF because it
    /// used `FileWriteLine` on Windows, and all line-oriented readers accept
    /// both.
    pub fn tag_contents(&self, guids: &[Guid]) -> String {
        let mut tag = format!("[ModTool]\n{}\n\nGUIDs used:\n", self.content_type);
        for guid in guids {
            tag.push_str(&guid.to_string());
            tag.push('\n');
        }
        tag
    }

    /// `modtool.desc` body, when a description was supplied.
    pub fn desc_contents(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// The `<!-- ModTool <content type> -->` comment used by `FIXMODTAGS`.
    pub fn modtool_comment(&self) -> String {
        format!("<!-- ModTool {} -->", self.content_type)
    }

    /// Apply the `FIXMODTAGS` normalization to a valid ModOps document:
    /// return the document bytes with `<!-- ModTool <content type> -->`
    /// inserted as the first content after `<ModOps>`, unless a
    /// `<!-- ModTool ` comment already exists anywhere in the document.
    ///
    /// The original encoding/BOM of the document is preserved because the
    /// insertion is performed on the tolerant core DOM rather than by string
    /// concatenation. The returned boolean is `true` when a comment was
    /// inserted.
    pub fn apply_modtool_comment(
        &self,
        document: &ModOpsDocument,
    ) -> Result<(Vec<u8>, bool), MetadataError> {
        self.validate()?;
        if document.source().contains("<!-- ModTool ") {
            return Ok((document.document().to_bytes(), false));
        }
        let root = document.document().root_element();
        let Some(root) = root else {
            return Ok((document.document().to_bytes(), false));
        };
        if document.document().name(root) != Some("ModOps") {
            return Ok((document.document().to_bytes(), false));
        }

        let mut edited = document.document().clone();
        let comment = edited.new_comment(&format!(" ModTool {} ", self.content_type))?;
        match edited.first_child(root) {
            Some(first) => {
                let first_whitespace = if edited.node_kind(first) == Some(NodeKind::Text) {
                    edited
                        .text_content(first)
                        .map(|whitespace| whitespace.into_owned())
                } else {
                    None
                };
                let mut placed = false;
                if let Some(whitespace) = first_whitespace {
                    let line_break = leading_line_break_len(&whitespace);
                    if line_break > 0 {
                        // Keep the original line break before the comment
                        // and re-create the line break + indentation after
                        // it, so the comment sits on its own line.
                        edited.set_text_content(first, &whitespace[..line_break])?;
                        edited.insert_after(root, first, comment)?;
                        let after = edited.new_text(&whitespace);
                        edited.insert_after(root, comment, after)?;
                        placed = true;
                    }
                }
                if !placed {
                    edited.insert_before(root, first, comment)?;
                }
            }
            None => edited.append_child(root, comment)?,
        }
        Ok((edited.to_bytes(), true))
    }
}

fn leading_line_break_len(text: &str) -> usize {
    if text.starts_with("\r\n") {
        2
    } else if text.starts_with('\n') || text.starts_with('\r') {
        1
    } else {
        0
    }
}

/// Errors from metadata validation or comment insertion.
#[derive(Debug, Error)]
pub enum MetadataError {
    #[error("mod content type must not be empty")]
    EmptyContentType,
    #[error("mod content type must not contain line breaks")]
    LineBreakInContentType,
    #[error("mod content type must not contain control characters")]
    ControlCharacterInContentType,
    #[error("mod content type must not contain the XML comment delimiter \"--\"")]
    CommentDelimiterInContentType,
    #[error(transparent)]
    Xml(#[from] XmlError),
}
