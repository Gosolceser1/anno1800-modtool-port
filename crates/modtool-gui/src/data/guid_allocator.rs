//! `GETFREEGUID` (57401) for new objects: from the base GUID of the user, or in
//! the registered range of a creator (`--creator`).

use std::path::Path;

use crate::data::loader::LoadedCatalog;
use crate::program::app::LaunchOptions;

/// `$G_BASEGUIDLOWEST = 1400000000` (38958) and `$G_BASEGUID = 1400000000` (38957).
pub const MOD_GUID_BASE: u64 = 1_400_000_000;

/// `GETFREEGUID($G_BASEGUID)` (57401): the first number from the user's base
/// GUID that no asset and no mod uses. It counts as used from now on.
pub fn free_guid(loaded: &LoadedCatalog) -> String {
    free_guid_without(loaded, &[])
}

fn free_guid_without(loaded: &LoadedCatalog, extra_used: &[u32]) -> String {
    let session = crate::data::guids::guid_session_base();
    let used: std::collections::HashSet<u64> = crate::data::guids::used_guids()
        .into_iter()
        .filter(|_| session.is_some())
        .chain(extra_used.iter().map(|&guid| u64::from(guid)))
        .chain(
            loaded
                .catalog
                .assets
                .iter()
                .filter_map(|asset| asset.guid.parse().ok()),
        )
        .collect();
    let guid = (session.unwrap_or(MOD_GUID_BASE)..)
        .find(|guid| !used.contains(guid))
        .unwrap_or(MOD_GUID_BASE);
    if session.is_some() {
        crate::data::guids::add_used_guid(guid);
    }
    guid.to_string()
}

/// Registered creator GUID range for new mod-range GUIDs (updated Anno Mod
/// Loader / `anno-mods/GuidRanges` registry, e.g. `Vadim`:
/// `2000100000–2000100999`). Without an allocator the legacy ModTool 5.5
/// base `1400000000` (`$G_BASEGUID`) is used for parity.
#[derive(Debug, Clone)]
pub struct GuidAllocator {
    owner: String,
    registry: modtool_mods::GuidRangeRegistry,
}

impl GuidAllocator {
    /// Load an Anno 1800 GUID range registry markdown (`1800/guids.md`) and
    /// verify that `owner` has at least one registered range.
    pub fn load(registry_path: &Path, owner: &str) -> Result<Self, String> {
        let owner = owner.trim();
        if owner.is_empty() {
            return Err("creator name must not be empty".to_owned());
        }
        let registry =
            modtool_mods::GuidRangeRegistry::load_markdown(registry_path, modtool_mods::ANNO_1800)
                .map_err(|error| error.to_string())?;
        if registry.ranges_for_owner(owner).is_empty() {
            return Err(format!(
                "no GUID range registered for creator {owner:?} in {}",
                registry_path.display()
            ));
        }
        Ok(Self {
            owner: owner.to_owned(),
            registry,
        })
    }

    /// Owner name this allocator allocates for.
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// First free GUID in the owner's registered ranges, skipping catalog
    /// GUIDs and `extra_used` (e.g. a freshly allocated companion text GUID).
    pub fn allocate(&self, loaded: &LoadedCatalog, extra_used: &[u32]) -> Option<String> {
        let mut used: Vec<u32> = loaded
            .catalog
            .assets
            .iter()
            .filter_map(|asset| asset.guid.trim().parse::<u32>().ok())
            .collect();
        used.extend_from_slice(extra_used);
        self.registry
            .allocate(&self.owner, &used)
            .map(|guid| guid.to_string())
    }
}

/// Allocate the next free mod-range GUID: inside the configured registered
/// creator range when an allocator is present, otherwise the legacy ModTool
/// 5.5 base `1400000000` (`free_guid`). Falls back to legacy allocation if the
/// creator range is exhausted.
pub fn free_guid_with(loaded: &LoadedCatalog, allocator: Option<&GuidAllocator>) -> String {
    free_guid_with_extra(loaded, allocator, &[])
}

/// [`free_guid_with`] with additional already-reserved GUIDs (for a second
/// GUID allocated in the same operation, e.g. object GUID + text GUID).
pub fn free_guid_with_extra(
    loaded: &LoadedCatalog,
    allocator: Option<&GuidAllocator>,
    extra_used: &[u32],
) -> String {
    if let Some(allocator) = allocator {
        let mut used = extra_used.to_vec();
        if crate::data::guids::guid_session_base().is_some() {
            let known = crate::data::guids::used_guids();
            used.extend(
                known
                    .into_iter()
                    .filter_map(|guid| u32::try_from(guid).ok()),
            );
        }
        if let Some(guid) = allocator.allocate(loaded, &used) {
            if let Ok(value) = guid.parse() {
                crate::data::guids::add_used_guid(value);
            }
            return guid;
        }
    }
    free_guid_without(loaded, extra_used)
}

/// Build the optional registered-range GUID allocator from `--creator` and
/// `--guid-registry` (both required together).
pub fn guid_allocator_from_options(opts: &LaunchOptions) -> Result<Option<GuidAllocator>, String> {
    match (&opts.creator, &opts.guid_registry) {
        (None, None) => Ok(None),
        (Some(creator), Some(registry)) => GuidAllocator::load(registry, creator).map(Some),
        (Some(_), None) => {
            Err("--creator requires --guid-registry <path-to-1800-guids.md>".to_owned())
        }
        (None, Some(_)) => Err("--guid-registry requires --creator <registered name>".to_owned()),
    }
}
