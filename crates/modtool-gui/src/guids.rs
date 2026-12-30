//! GUIDs in use (`$G_USEDGUIDS`): one list for all editors and tools.

use std::cell::RefCell;
use std::path::PathBuf;

use modtool_features::settings::{Settings, execute_release_unused_guids};
use modtool_mods::{Guid, GuidRegistry};

use crate::paths;
use crate::resources::Resources;

struct Used {
    home: PathBuf,
    registry: GuidRegistry,
}

thread_local! {
    static USED: RefCell<Option<Used>> = const { RefCell::new(None) };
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
    let released = outcome.released.len();
    USED.with(|used| {
        *used.borrow_mut() = Some(Used {
            home,
            registry: outcome.registry,
        });
    });
    Ok(released)
}

/// Work on the list; it is read from the mods when it is used first.
pub fn with_registry<T>(resources: &Resources, action: impl FnOnce(&mut GuidRegistry) -> T) -> T {
    let home = paths::home(resources);
    let loaded = USED.with(|used| used.borrow().as_ref().is_some_and(|used| used.home == home));
    if !loaded && let Err(error) = refresh(resources) {
        eprintln!("warning: could not read the used GUIDs: {error}");
        USED.with(|used| {
            *used.borrow_mut() = Some(Used {
                home,
                registry: GuidRegistry::with_legacy_reservations(),
            });
        });
    }
    USED.with(|used| action(&mut used.borrow_mut().as_mut().expect("list is loaded").registry))
}

/// `$G_BASEGUID`: the first GUID for new objects, from the settings.
pub fn base_guid(resources: &Resources) -> u32 {
    Settings::load(&paths::home(resources))
        .map(|load| load.settings)
        .unwrap_or_default()
        .base_guid
}

/// `GETFREEGUID` (57401) from the base GUID of the user.
pub fn free_guid(resources: &Resources) -> Result<u32, String> {
    let base = base_guid(resources);
    with_registry(resources, |registry| {
        registry
            .allocate_from(Guid::new(base), "new object")
            .map(|guid| guid.value())
            .map_err(|error| error.to_string())
    })
}
