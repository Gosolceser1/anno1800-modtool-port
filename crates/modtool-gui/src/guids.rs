//! GUIDs in use (`$G_USEDGUIDS`): one list for all editors and tools. The list
//! itself is kept in [`crate::dialogs`].

use modtool_features::settings::{Settings, execute_release_unused_guids};
use modtool_mods::{Guid, GuidRegistry};

use crate::dialogs;
use crate::paths;
use crate::resources::Resources;

/// `RELEASEUNUSEDGUIDS` (47948): collect the GUIDs of the exported and the
/// installed mods again. Returns how many GUIDs are free again.
pub fn refresh(resources: &Resources) -> Result<usize, String> {
    let home = paths::home(resources);
    let settings = Settings::load(&home)
        .map(|load| load.settings)
        .unwrap_or_default();
    let outcome = execute_release_unused_guids(
        &home,
        &paths::game_dir(resources),
        settings.modtool_first,
        &settings.effective_game_language(&home),
    )
    .map_err(|error| error.to_string())?;
    start_session(&outcome.registry, settings.base_guid);
    Ok(outcome.released.len())
}

/// From now on the GUIDs of `used` are the ones in use.
pub(crate) fn start_session(used: &GuidRegistry, base_guid: u32) {
    dialogs::start_guid_session(u64::from(base_guid), &values(used));
}

fn values(registry: &GuidRegistry) -> Vec<u64> {
    registry
        .guids()
        .map(|guid| u64::from(guid.value()))
        .collect()
}

/// Work on the list; it is read from the mods when it is used first. New GUIDs
/// start at the base GUID of the user (`$G_BASEGUID`).
pub fn with_registry<T>(resources: &Resources, action: impl FnOnce(&mut GuidRegistry) -> T) -> T {
    if dialogs::guid_session_base().is_none()
        && let Err(error) = refresh(resources)
    {
        eprintln!("warning: could not read the used GUIDs: {error}");
        let reserved = GuidRegistry::with_legacy_reservations();
        dialogs::start_guid_session(u64::from(reserved.base()), &values(&reserved));
    }
    let base = dialogs::guid_session_base()
        .and_then(|base| u32::try_from(base).ok())
        .unwrap_or(modtool_features::guid::GUID_MIN);
    let mut registry = GuidRegistry::with_range(base, modtool_features::guid::GUID_MAX);
    for guid in dialogs::used_guids() {
        if let Ok(guid) = u32::try_from(guid) {
            registry.insert(Guid::new(guid), "used");
        }
    }
    let result = action(&mut registry);
    dialogs::set_used_guids(&values(&registry));
    result
}

/// `GETFREEGUID` (57401): the next free GUID, which is in use from now on.
pub fn free_guid(resources: &Resources) -> Result<u32, String> {
    with_registry(resources, |registry| {
        registry
            .allocate()
            .map(|guid| guid.value())
            .map_err(|error| error.to_string())
    })
}
