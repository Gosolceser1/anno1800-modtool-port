//! Legacy `MODCLONE` essentials: re-GUID an asset wrapper in place.
//!
//! Recovered behavior (`MODCLONE`, 5.5 lines 57907–57949; report §6.2):
//!
//! * allocate a new GUID (`GETFREEGUID`),
//! * copy the per-asset `<GUID> [..].xml` wrapper into the new mod folder,
//! * rewrite `//ModOp[1]`: `Type="addNextSibling"`, `GUID="130248"`, delete
//!   `Path`,
//! * delete `//Values/Locked` and `//Standard/ID`,
//! * create `//Values/Locked/DefaultLockedState` with value `0`,
//! * replace `//Standard/GUID` with the new GUID,
//! * update dictionaries/language files and create the mod tag (outside this
//!   XML helper; use [`crate::metadata::ModMetadata`] and the compiler/store).
//!
//! Everything else in the asset — template, values, unknown elements,
//! attributes, comments, text and formatting of untouched nodes — is
//! preserved. The anchor GUID defaults to the recovered `130248` and can be
//! overridden through [`CloneOptions::anchor_guid`].

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId, XmlError};
use thiserror::Error;

use crate::compiler::CLONE_ANCHOR_GUID;
use crate::guid::{Guid, GuidError, GuidRegistry};
use crate::modops::parse_utf8_document;

/// Operation type written by `MODCLONE`. The original writes it in small letters
/// (`_XMLSETATTRIB(…, "Type", "addnextsibling")`); the port writes the spelling of the
/// loader's documentation, which the loader reads the same.
pub const CLONE_MODOP_TYPE: &str = modtool_core::modop_type::ADD_NEXT_SIBLING;

/// Options for cloning a ModOps wrapper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneOptions {
    /// `GUID` attribute of the rewritten `addNextSibling` operation.
    /// Defaults to `130248` (recovered from `MODCLONE`).
    pub anchor_guid: Guid,
    /// When set, the source asset's `Standard/GUID` must equal this value.
    pub expected_old_guid: Option<Guid>,
}

impl Default for CloneOptions {
    fn default() -> Self {
        Self {
            anchor_guid: CLONE_ANCHOR_GUID,
            expected_old_guid: None,
        }
    }
}

impl CloneOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_anchor(mut self, anchor_guid: Guid) -> Self {
        self.anchor_guid = anchor_guid;
        self
    }

    pub fn expect_old_guid(mut self, old_guid: Guid) -> Self {
        self.expected_old_guid = Some(old_guid);
        self
    }
}

/// The cloned XML wrapper plus the identity transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneResult {
    pub old_guid: Guid,
    pub new_guid: Guid,
    /// `GUID` attribute of the rewritten operation (130248 by default).
    pub anchor_guid: Guid,
    /// Rewritten operation type (`addnextsibling`).
    pub op_type: String,
    /// Complete cloned ModOps XML, in the source document's encoding (or
    /// UTF-8 for [`clone_modops_xml`]).
    pub xml: Vec<u8>,
}

impl CloneResult {
    /// UTF-8 view of [`CloneResult::xml`], when the source encoding was UTF-8.
    pub fn xml_text(&self) -> Result<&str, std::str::Utf8Error> {
        std::str::from_utf8(&self.xml)
    }
}

/// Errors from cloning.
#[derive(Debug, Error)]
pub enum CloneError {
    #[error(transparent)]
    Xml(#[from] XmlError),
    #[error(transparent)]
    Guid(#[from] GuidError),
    #[error("failed to read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("clone source must be a <ModOps> document, found <{0}>")]
    UnexpectedRoot(String),
    #[error("clone source contains no <ModOp> element")]
    NoModOp,
    #[error("the first <ModOp> contains no <Asset> element")]
    NoAsset,
    #[error("asset is missing Values/Standard/GUID; cannot clone")]
    MissingAssetGuid,
    #[error("asset Values/Standard/GUID {0:?} is not a canonical decimal GUID")]
    InvalidAssetGuid(String),
    #[error("asset Standard/GUID {found} does not match expected old GUID {expected}")]
    OldGuidMismatch { expected: Guid, found: Guid },
    #[error("new GUID {0} must differ from the cloned asset's GUID")]
    SameGuid(Guid),
}

/// Clone a per-asset ModOps wrapper from raw bytes, rewriting it for a new
/// GUID. The source encoding (BOM, UTF-16, declared Windows-1252) is preserved.
pub fn clone_modops_bytes(
    source: &[u8],
    new_guid: Guid,
    options: &CloneOptions,
) -> Result<CloneResult, CloneError> {
    let document = Document::parse_bytes(source)?;
    clone_document(document, new_guid, options)
}

/// Clone a ModOps wrapper from UTF-8 text.
///
/// The text is treated as already decoded UTF-8 and the result is UTF-8. For
/// files that declare a legacy encoding on disk, use
/// [`clone_modops_bytes`] or [`clone_modops_file`] so the declaration and
/// bytes stay consistent.
pub fn clone_modops_xml(
    source: &str,
    new_guid: Guid,
    options: &CloneOptions,
) -> Result<CloneResult, CloneError> {
    let document = parse_utf8_document(source)?;
    clone_document(document, new_guid, options)
}

/// Read and clone a ModOps wrapper file.
pub fn clone_modops_file(
    path: &Path,
    new_guid: Guid,
    options: &CloneOptions,
) -> Result<CloneResult, CloneError> {
    let bytes = fs::read(path).map_err(|source| CloneError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    clone_modops_bytes(&bytes, new_guid, options)
}

/// Allocate the new GUID from a registry (`GETFREEGUID`) and clone.
///
/// The old GUID is registered in the registry before allocation so the new ID
/// can never collide with the asset being cloned.
pub fn clone_with_registry(
    source: &[u8],
    registry: &mut GuidRegistry,
    options: &CloneOptions,
) -> Result<CloneResult, CloneError> {
    let document = Document::parse_bytes(source)?;
    let parts = prepare(document, options)?;
    registry.insert(parts.old_guid, format!("clone-source:{}", parts.old_guid));
    let new_guid = registry.allocate_for(format!("clone:{}", parts.old_guid))?;
    apply(parts, new_guid, options)
}

struct CloneParts {
    document: Document,
    modop: NodeId,
    asset: NodeId,
    guid_node: NodeId,
    old_guid: Guid,
}

fn prepare(document: Document, options: &CloneOptions) -> Result<CloneParts, CloneError> {
    let root = document
        .root_element()
        .ok_or_else(|| CloneError::UnexpectedRoot("(none)".to_owned()))?;
    let root_name = document.name(root).unwrap_or("").to_owned();
    if root_name != "ModOps" {
        return Err(CloneError::UnexpectedRoot(root_name));
    }
    let modop = document
        .child_elements(root)
        .find(|&child| document.name(child) == Some("ModOp"))
        .ok_or(CloneError::NoModOp)?;
    let asset = document
        .child_elements(modop)
        .find(|&child| document.name(child) == Some("Asset"))
        .ok_or(CloneError::NoAsset)?;
    let guid_node = document
        .find_path(asset, &["Values", "Standard", "GUID"])
        .ok_or(CloneError::MissingAssetGuid)?;
    let raw = document
        .text_content(guid_node)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default();
    if raw.is_empty() {
        return Err(CloneError::MissingAssetGuid);
    }
    let old_guid = Guid::parse(&raw).map_err(|_| CloneError::InvalidAssetGuid(raw.clone()))?;
    if let Some(expected) = options.expected_old_guid
        && expected != old_guid
    {
        return Err(CloneError::OldGuidMismatch {
            expected,
            found: old_guid,
        });
    }
    Ok(CloneParts {
        document,
        modop,
        asset,
        guid_node,
        old_guid,
    })
}

fn clone_document(
    document: Document,
    new_guid: Guid,
    options: &CloneOptions,
) -> Result<CloneResult, CloneError> {
    let parts = prepare(document, options)?;
    apply(parts, new_guid, options)
}

fn apply(
    parts: CloneParts,
    new_guid: Guid,
    options: &CloneOptions,
) -> Result<CloneResult, CloneError> {
    if new_guid == parts.old_guid {
        return Err(CloneError::SameGuid(new_guid));
    }
    let CloneParts {
        mut document,
        modop,
        asset,
        guid_node,
        old_guid,
    } = parts;

    // //ModOp[1]: Type="addNextSibling", GUID="130248", Path removed.
    document.set_attr(modop, "Type", CLONE_MODOP_TYPE)?;
    document.set_attr(modop, "GUID", &options.anchor_guid.to_string())?;
    document.remove_attr(modop, "Path")?;

    // //Values (create only when a malformed asset lacks it).
    let values = match document.find_path(asset, &["Values"]) {
        Some(values) => values,
        None => {
            let values = document.new_element("Values")?;
            document.append_child(asset, values)?;
            values
        }
    };

    // Delete //Values/Locked (all direct Locked children of Values).
    let old_locked: Vec<NodeId> = document
        .child_elements(values)
        .filter(|&child| document.name(child) == Some("Locked"))
        .collect();
    for node in old_locked {
        document.remove(node)?;
    }

    // Delete //Standard/ID.
    let standard = document
        .child(values, "Standard")
        .ok_or(CloneError::MissingAssetGuid)?;
    let old_ids: Vec<NodeId> = document
        .child_elements(standard)
        .filter(|&child| document.name(child) == Some("ID"))
        .collect();
    for node in old_ids {
        document.remove(node)?;
    }

    // Create //Values/Locked/DefaultLockedState=0 at the end of Values.
    let locked = document.new_element("Locked")?;
    document.append_child(values, locked)?;
    let state = document.new_element("DefaultLockedState")?;
    document.append_child(locked, state)?;
    document.set_text_content(state, "0")?;

    // Replace //Standard/GUID with the new GUID.
    document.set_text_content(guid_node, &new_guid.to_string())?;

    let xml = document.to_bytes();
    Ok(CloneResult {
        old_guid,
        new_guid,
        anchor_guid: options.anchor_guid,
        op_type: CLONE_MODOP_TYPE.to_owned(),
        xml,
    })
}
