//! Wraps one asset in a ModOp

use super::*;

/// Anchor GUID used by `SAVEPRODUCT`, `SAVEVEHICLE` and `SAVEPUBLIC` for new
/// assets: `<ModOp GUID='114341' Type="addNextSibling">`.
pub const NEW_ASSET_ANCHOR_PRODUCT: Guid = Guid::new(114_341);

/// Anchor GUID used by `SAVEFARM`/`SAVEFACTORY` for new assets.
pub const NEW_ASSET_ANCHOR_FARM_FACTORY: Guid = Guid::new(100_451);

/// Anchor GUID used by `SAVEITEM` for new assets.
pub const NEW_ASSET_ANCHOR_ITEM: Guid = Guid::new(191_388);

/// Default new-asset anchor (the SAVEPRODUCT pattern).
pub const NEW_ASSET_ANCHOR_DEFAULT: Guid = NEW_ASSET_ANCHOR_PRODUCT;

/// Anchor GUID used by `MODCLONE`: `<ModOp GUID='130248' Type="addnextsibling">`.
pub const CLONE_ANCHOR_GUID: Guid = Guid::new(130_248);

/// The six legacy editors; selects the anchor GUID recovered for each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegacyEditor {
    Product,
    Farm,
    Factory,
    Item,
    Vehicle,
    Public,
}

/// How [`wrap_asset_document`] chooses the operation that introduces the
/// asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetWrapMode {
    /// Recovered `SAVEPRODUCT` rule: an existing GUID (`< 1,400,000,000`)
    /// becomes `Type="Replace" Path="/"`; a mod-range GUID (new asset or
    /// clone) becomes `Type="addNextSibling"` anchored at
    /// [`AssetWrapOptions::anchor_guid`] with no `Path`.
    LegacyAuto,
    /// Force `<ModOp GUID="<asset guid>" Type="Replace" Path="<path>">`.
    Replace,
    /// Force `<ModOp GUID="<anchor>" Type="addNextSibling">` (no `Path`).
    AddNextSibling,
}

/// Options for [`wrap_asset_document`] / [`wrap_asset_xml`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetWrapOptions {
    pub mode: AssetWrapMode,
    /// `GUID` attribute for `AddNextSibling` operations (anchor). Defaults to
    /// `114341` (SAVEPRODUCT); use `130248` for the MODCLONE style.
    pub anchor_guid: Guid,
    /// `Path` attribute for `Replace` operations. Defaults to `/`.
    pub path: String,
    /// Optional author name written as `<!-- Author: <name> -->` before
    /// `<ModOps>`, like the save routines.
    pub author: Option<String>,
    /// Emit `<?xml version="1.0"?>` before the wrapper (default `true`).
    pub declaration: bool,
}

impl Default for AssetWrapOptions {
    fn default() -> Self {
        Self {
            mode: AssetWrapMode::LegacyAuto,
            anchor_guid: NEW_ASSET_ANCHOR_DEFAULT,
            path: "/".to_owned(),
            author: None,
            declaration: true,
        }
    }
}

/// Wrap an edited `<Asset>` DOM in the legacy ModOps envelope and return the
/// complete XML text.
///
/// The helper accepts a document whose root is `<Asset>` (the usual
/// compile-from-edited-asset case) or `<ModOps>` (the first `<ModOp>`'s first
/// `<Asset>` is re-wrapped, which is convenient after reading a splitter
/// file). The embedded `Values/Standard/GUID` is set to `guid` when it differs,
/// mirroring the save routines (`_XMLREPLACE(…/Standard, "GUID", $GUID)`), and
/// all other content is preserved as parsed by the core DOM.
///
/// The operation is selected as follows:
///
/// * [`AssetWrapMode::Replace`] — `<ModOp GUID='<guid>' Type="Replace"
///   Path="/">`;
/// * [`AssetWrapMode::AddNextSibling`] — `<ModOp GUID='<anchor>'
///   Type="addNextSibling">` with no `Path` (no attribute in the recovered
///   writers; clone-style anchors such as `130248` are selected via
///   [`AssetWrapOptions::anchor_guid`]);
/// * [`AssetWrapMode::LegacyAuto`] (default) — `Replace` when `guid <
///   1,400,000,000`, otherwise `addNextSibling` anchored at
///   [`AssetWrapOptions::anchor_guid`] (default `114341`, SAVEPRODUCT).
///
/// The emitted header reproduces the legacy attribute forms: single-quoted
/// `GUID`, double-quoted `Type`/`Path`, and `Type="addNextSibling"` with a
/// capital `N`/`S` as written by the save routines. Preserving the old-style
/// `addNextSibling` behavior for new assets and clones is therefore the
/// default for mod-range GUIDs.
pub fn wrap_asset_document(
    document: &Document,
    guid: Guid,
    options: &AssetWrapOptions,
) -> Result<String, CompileError> {
    if let Some(author) = &options.author {
        validate_comment_text(author)?;
    }
    let root = document
        .root_element()
        .ok_or_else(|| CompileError::WrapUnsupportedRoot("(none)".to_owned()))?;
    let root_name = document.name(root).unwrap_or("").to_owned();
    let asset_node: NodeId = if root_name == "Asset" {
        root
    } else if root_name == "ModOps" {
        let modop = document
            .child_elements(root)
            .find(|&child| document.name(child) == Some("ModOp"))
            .ok_or_else(|| CompileError::WrapNoAsset("<ModOps> has no <ModOp>".to_owned()))?;
        document
            .child_elements(modop)
            .find(|&child| document.name(child) == Some("Asset"))
            .ok_or_else(|| CompileError::WrapNoAsset("first <ModOp> has no <Asset>".to_owned()))?
    } else {
        return Err(CompileError::WrapUnsupportedRoot(root_name));
    };

    // Keep Standard/GUID in sync with the identity passed by the caller; if it
    // already matches, the node stays untouched and its raw spelling is kept.
    let mut edited = document.clone();
    let guid_node = edited
        .find_path(asset_node, &["Values", "Standard", "GUID"])
        .ok_or(CompileError::WrapMissingAssetGuid)?;
    let current = edited
        .text_content(guid_node)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default();
    let wanted = guid.to_string();
    if current != wanted {
        edited.set_text_content(guid_node, &wanted)?;
    }

    let serialized = edited.to_string();
    let spans = scan_elements(&serialized).map_err(CompileError::WrapStructure)?;
    let asset_span = locate_wrapped_asset(&spans, &root_name, false)?;
    let asset_raw = asset_span.raw(&serialized);

    let add_next_sibling = match options.mode {
        AssetWrapMode::LegacyAuto => guid.value() >= GUID_RANGE_LOW,
        AssetWrapMode::Replace => false,
        AssetWrapMode::AddNextSibling => true,
    };
    let mut out = String::new();
    if options.declaration {
        out.push_str("<?xml version=\"1.0\"?>\n");
    }
    if let Some(author) = &options.author {
        out.push_str("<!-- Author: ");
        out.push_str(author);
        out.push_str(" -->\n");
    }
    out.push_str("<ModOps>\n");
    if add_next_sibling {
        out.push_str(&format!(
            "<ModOp GUID='{}' Type=\"{}\">\n",
            options.anchor_guid,
            modtool_core::modop_type::ADD_NEXT_SIBLING
        ));
    } else {
        out.push_str(&format!(
            "<ModOp GUID='{}' Type=\"{}\" Path=\"{}\">\n",
            guid,
            modtool_core::modop_type::REPLACE,
            escape_attribute(&options.path)
        ));
    }
    out.push_str(asset_raw);
    out.push_str("\n</ModOp>\n</ModOps>\n");
    Ok(out)
}

/// Parse XML text (already decoded UTF-8) and wrap its `<Asset>`.
pub fn wrap_asset_xml(
    xml: &str,
    guid: Guid,
    options: &AssetWrapOptions,
) -> Result<String, CompileError> {
    let document = parse_utf8_document(xml)?;
    wrap_asset_document(&document, guid, options)
}

/// Parse raw asset XML bytes (honouring BOM / declared encoding) and wrap the
/// `<Asset>`. The output is a UTF-8 ModOps document.
pub fn wrap_asset_bytes(
    bytes: &[u8],
    guid: Guid,
    options: &AssetWrapOptions,
) -> Result<String, CompileError> {
    let document = Document::parse_bytes(bytes)?;
    wrap_asset_document(&document, guid, options)
}

fn locate_wrapped_asset<'a>(
    spans: &'a [ElementSpan],
    root_name: &str,
    _allow_missing_root: bool,
) -> Result<&'a ElementSpan, CompileError> {
    let root_index = spans
        .iter()
        .position(|span| span.parent.is_none())
        .ok_or_else(|| {
            CompileError::WrapStructure("serialized document has no root element".to_owned())
        })?;
    if root_name == "Asset" {
        return spans
            .get(root_index)
            .filter(|span| span.name == "Asset")
            .ok_or_else(|| CompileError::WrapNoAsset("no root <Asset> element".to_owned()));
    }
    let modop_index = spans
        .iter()
        .position(|span| span.parent == Some(root_index) && span.name == "ModOp")
        .ok_or_else(|| CompileError::WrapNoAsset("<ModOps> has no <ModOp>".to_owned()))?;
    spans
        .iter()
        .find(|span| span.parent == Some(modop_index) && span.name == "Asset")
        .ok_or_else(|| CompileError::WrapNoAsset("first <ModOp> has no <Asset>".to_owned()))
}
