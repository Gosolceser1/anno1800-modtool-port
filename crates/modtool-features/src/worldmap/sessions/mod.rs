//! Creating, renaming and removing a session.

use super::*;

mod create;
mod dialog;
mod documents;
mod fragments;
mod other_mods;
mod remove;

pub use create::*;
pub use dialog::*;
pub use documents::*;
pub use fragments::*;
pub use other_mods::*;
pub use remove::*;

/// `GETSESSIONREGION($GUID)` (source 76832–76843): resolve a session GUID to
/// its map template's `TemplateRegion`.
///
/// Follows `Session/MapTemplate` → `MapTemplate/TemplateRegion` in the
/// `[Sessions] ModTool` mod asset. Returns `Ok(None)` when the session or its
/// template asset is not represented there (base-game sessions need the
/// fallback map in [`flag_icon_for_session`]).
pub fn get_session_region(
    asset: &Document,
    session_guid: &str,
) -> Result<Option<String>, WorldMapError> {
    validate_guid_token(session_guid)?;
    let session_xpath =
        format!("//ModOp/Asset/Values[Standard/GUID=\"{session_guid}\"]/Session/MapTemplate");
    let Some(template) = xml_select_value(asset, &session_xpath)? else {
        return Ok(None);
    };
    let template = template.trim();
    if template.is_empty() {
        return Ok(None);
    }
    validate_guid_token(template)?;
    let template_xpath =
        format!("//ModOp/Asset/Values[Standard/GUID=\"{template}\"]/MapTemplate/TemplateRegion");
    Ok(xml_select_value(asset, &template_xpath)?
        .map(|region| region.trim().to_owned())
        .filter(|region| !region.is_empty()))
}

pub(in crate::worldmap) fn validate_guid_token(guid: &str) -> Result<(), WorldMapError> {
    if guid.is_empty() || !guid.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(WorldMapError::Invalid(format!(
            "expected a decimal GUID, got {guid:?}"
        )));
    }
    Ok(())
}
