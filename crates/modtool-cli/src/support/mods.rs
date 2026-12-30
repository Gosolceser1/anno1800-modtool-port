//! Conversion of mod-command flags into `modtool-mods` types.

use std::path::Path;
use std::str::FromStr;

use anyhow::{Context, Result, anyhow, bail};
use modtool_mods::{
    ANNO_1800, CollisionPolicy, DlcDependant, Guid, GuidRangeRegistry, ModInfo, ModMetadata,
};

use crate::cli::ModInfoArgs;

pub(crate) fn parse_guid(raw: &str, flag: &str) -> Result<Guid> {
    raw.parse::<Guid>()
        .map_err(|error| anyhow!("invalid {flag} {raw:?}: {error}"))
}

pub(crate) fn parse_collision(raw: &str) -> Result<CollisionPolicy> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "error" | "fail" => Ok(CollisionPolicy::Error),
        "backup" => Ok(CollisionPolicy::Backup),
        "replace" | "overwrite" => Ok(CollisionPolicy::Replace),
        "skip" => Ok(CollisionPolicy::Skip),
        other => bail!("unknown --collision {other:?}; expected error, backup, replace or skip"),
    }
}

pub(crate) fn install_action_name(action: modtool_mods::InstallAction) -> &'static str {
    match action {
        modtool_mods::InstallAction::Install => "install",
        modtool_mods::InstallAction::Replace => "replace",
        modtool_mods::InstallAction::Backup => "backup+install",
        modtool_mods::InstallAction::Skip => "skip",
    }
}

pub(crate) fn metadata_from_flags(
    content_type: &Option<String>,
    description: &Option<String>,
) -> Result<Option<ModMetadata>> {
    if content_type.is_none() && description.is_none() {
        return Ok(None);
    }
    let mut metadata = ModMetadata::new(
        content_type
            .clone()
            .unwrap_or_else(|| "Product".to_string()),
    );
    if let Some(description) = description {
        metadata = metadata.with_description(description);
    }
    metadata
        .validate()
        .context("invalid modtool.tag/desc metadata")?;
    Ok(Some(metadata))
}

/// Parse one `--dlc-dependency DLC:Dependant` flag (Dependant: required,
/// partly or atLeastOneRequired).
pub(crate) fn parse_dlc_dependency(raw: &str) -> Result<(String, DlcDependant)> {
    let Some((dlc, dependant)) = raw.rsplit_once(':') else {
        bail!(
            "invalid --dlc-dependency {raw:?}; expected DLC:Dependant (required, partly or atLeastOneRequired)"
        );
    };
    let dlc = dlc.trim();
    if dlc.is_empty() {
        bail!("invalid --dlc-dependency {raw:?}; DLC name must not be empty");
    }
    let dependant = DlcDependant::from_str(dependant)
        .map_err(|error| anyhow!("invalid --dlc-dependency {raw:?}: {error}"))?;
    Ok((dlc.to_owned(), dependant))
}

/// Build `modinfo.json` content from the compile flags. Returns `Ok(None)`
/// when no modinfo flag was supplied (legacy ModTool compile only).
pub(crate) fn modinfo_from_flags(args: &ModInfoArgs) -> Result<Option<ModInfo>> {
    let any_flag = args.mod_id.is_some()
        || args.mod_version.is_some()
        || args.mod_name.is_some()
        || args.category.is_some()
        || args.mod_description.is_some()
        || args.creator.is_some()
        || args.creator_contact.is_some()
        || !args.mod_dependencies.is_empty()
        || !args.load_after_ids.is_empty()
        || !args.deprecate_ids.is_empty()
        || !args.incompatible_ids.is_empty()
        || !args.dlc_dependencies.is_empty();
    if !any_flag {
        return Ok(None);
    }
    let mod_id = args
        .mod_id
        .clone()
        .ok_or_else(|| anyhow!("--mod-id is required when generating modinfo.json"))?;
    let mod_name = args
        .mod_name
        .clone()
        .ok_or_else(|| anyhow!("--mod-name is required when generating modinfo.json"))?;
    let category = args
        .category
        .clone()
        .ok_or_else(|| anyhow!("--category is required when generating modinfo.json"))?;
    let version = args
        .mod_version
        .clone()
        .unwrap_or_else(|| "1.0.0".to_owned());
    let mut modinfo = ModInfo::new(mod_id, version, category, mod_name)
        .with_mod_dependencies(args.mod_dependencies.clone())
        .with_load_after_ids(args.load_after_ids.clone())
        .with_deprecate_ids(args.deprecate_ids.clone())
        .with_incompatible_ids(args.incompatible_ids.clone());
    if let Some(description) = &args.mod_description {
        modinfo = modinfo.with_description_english(description);
    }
    if let Some(creator) = &args.creator {
        modinfo = modinfo.with_creator(creator);
    }
    if let Some(contact) = &args.creator_contact {
        modinfo = modinfo.with_creator_contact(contact);
    }
    for raw in &args.dlc_dependencies {
        let (dlc, dependant) = parse_dlc_dependency(raw)?;
        modinfo = modinfo.with_dlc_dependency(dlc, dependant);
    }
    modinfo
        .validate()
        .map_err(|error| anyhow!("invalid modinfo.json: {error}"))?;
    Ok(Some(modinfo))
}

/// Load the Anno 1800 GUID range registry markdown (`anno-mods/GuidRanges`
/// `1800/guids.md`).
pub(crate) fn load_guid_registry(path: &Path) -> Result<GuidRangeRegistry> {
    GuidRangeRegistry::load_markdown(path, ANNO_1800)
        .with_context(|| format!("cannot load GUID range registry {}", path.display()))
}
