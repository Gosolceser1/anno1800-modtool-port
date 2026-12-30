//! Error type returned by parsing and by DOM operations.

use thiserror::Error;

/// Errors returned by parsing and by DOM operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum XmlError {
    /// Markup declared a DTD or entity declaration. Refused outright; nothing
    /// from the DTD is interpreted or fetched.
    #[error(
        "refusing DTD/entity declaration at byte {offset}: DTD and external entity processing is disabled"
    )]
    DtdForbidden { offset: usize },

    /// The input could not be decoded (strict mode, forced encoding or
    /// structurally impossible UTF-16).
    #[error("encoding error: {0}")]
    Encoding(String),

    /// Structural error in strict mode, or an unparsed remainder.
    #[error("malformed XML at byte {offset}: {message}")]
    Syntax { offset: usize, message: String },

    /// A [`ParseLimits`](crate::asset_xml::ParseLimits) bound was exceeded.
    #[error("{what} limit exceeded ({limit}) at byte {offset}")]
    LimitExceeded {
        what: &'static str,
        limit: usize,
        offset: usize,
    },

    /// A [`NodeId`](crate::asset_xml::NodeId) does not belong to this document.
    #[error("unknown node id")]
    InvalidNode,

    /// A name supplied to an editing method is not a valid XML name.
    #[error("invalid XML name: {0:?}")]
    InvalidName(String),

    /// The requested edit is not possible on that node (e.g. adding a child to
    /// a text node, cloning the document node, moving a node into its own
    /// descendant, or creating an invalid comment).
    #[error("invalid DOM operation: {0}")]
    InvalidOperation(String),
}
