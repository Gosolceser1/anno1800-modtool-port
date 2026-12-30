//! GUIDs in use (`$G_USEDGUIDS`): one list for all editors and tools.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use modtool_features::settings::{Settings, execute_release_unused_guids};
use modtool_mods::{Guid, GuidRegistry};

use crate::program::paths;
use crate::program::resources::Resources;

thread_local! {
    static USED: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    static BASE: Cell<Option<u64>> = const { Cell::new(None) };
}

/// `$G_BASEGUID` and `$G_USEDGUIDS` of the running program. Without this call
/// (tests) the editors only look at their own catalog.
pub fn start_guid_session(base: u64, guids: &[u64]) {
    set_used_guids(guids);
    BASE.set(Some(base));
}

/// `$G_BASEGUID` once [`start_guid_session`] ran.
pub fn guid_session_base() -> Option<u64> {
    BASE.get()
}

pub fn set_used_guids(guids: &[u64]) {
    USED.set(guids.to_vec());
}

pub fn used_guids() -> Vec<u64> {
    USED.with_borrow(Clone::clone)
}

/// `ADDUSEDGUID` (57412)
pub fn add_used_guid(guid: u64) {
    USED.with_borrow_mut(|used| {
        if guid >= u64::from(modtool_features::guid::GUID_MIN) && !used.contains(&guid) {
            used.push(guid);
        }
    });
}

/// The user did not take the last GUID (`_ARRAYPOP`, 55924).
pub(crate) fn release_last_guid() {
    USED.with_borrow_mut(|used| used.pop());
}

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
    start_guid_session(u64::from(base_guid), &values(used));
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
    if guid_session_base().is_none()
        && let Err(error) = refresh(resources)
    {
        eprintln!("warning: could not read the used GUIDs: {error}");
        let reserved = GuidRegistry::with_legacy_reservations();
        start_guid_session(u64::from(reserved.base()), &values(&reserved));
    }
    let base = guid_session_base()
        .and_then(|base| u32::try_from(base).ok())
        .unwrap_or(modtool_features::guid::GUID_MIN);
    let mut registry = GuidRegistry::with_range(base, modtool_features::guid::GUID_MAX);
    for guid in used_guids() {
        if let Ok(guid) = u32::try_from(guid) {
            registry.insert(Guid::new(guid), "used");
        }
    }
    let result = action(&mut registry);
    // New ones come last: `release_last_guid` takes the newest one back.
    let mut left: BTreeSet<u64> = values(&registry).into_iter().collect();
    let mut used = used_guids();
    used.retain(|guid| left.remove(guid));
    used.extend(left);
    set_used_guids(&used);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_guid_is_given_back() {
        let resources = Resources::discover(None, None, None, None, None);
        start_guid_session(
            1_400_000_000,
            &[1_400_000_000, 1_999_999_000, 1_400_000_001],
        );
        assert_eq!(free_guid(&resources), Ok(1_400_000_002));
        release_last_guid();
        assert_eq!(free_guid(&resources), Ok(1_400_000_002));
        assert!(used_guids().contains(&1_999_999_000));
    }
}
