//! The files inside the maps (.a7m), which are archives of their own: the twin of `_unpack_a7m` in
//! app/anno_rda_extract.py; and beside two of them the .xml that Blender imports, if it is wanted (`island_xml`).
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::{Order, Place, Progress, find_like, island_xml};
use crate::archive;
use crate::game::Game;

/// Below the folder that is written to.
pub const FOLDER: &str = "_a7m";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Islands {
    pub maps: usize,
    /// Also what a trial run would write.
    pub files: usize,
    pub bytes: u64,
    /// XML files beside them, in neither of the numbers before.
    pub xml: usize,
    pub failed: Vec<(String, String)>,
    pub is_stopped: bool,
}

/// Unpack each map that is where the *order* looks, whatever types it wants: `_a7m/<map>/<file>`. Of a part or a number
/// of files it takes as many maps.
pub fn islands(
    game: &Game,
    order: &Order,
    stop: &AtomicBool,
    told: impl Fn(Progress) + Sync,
) -> Result<Islands, String> {
    unpacked(game, order, stop, told, false)
}

/// The same, and beside each gamedata.data and rd3d.data an .xml that Blender imports. Of a large
/// island they take several times the room of the map.
pub fn islands_with_xml(
    game: &Game,
    order: &Order,
    stop: &AtomicBool,
    told: impl Fn(Progress) + Sync,
) -> Result<Islands, String> {
    unpacked(game, order, stop, told, true)
}

fn unpacked(
    game: &Game,
    order: &Order,
    stop: &AtomicBool,
    told: impl Fn(Progress) + Sync,
    with_xml: bool,
) -> Result<Islands, String> {
    let place = Place::new(&order.to.join(FOLDER), &game.folder)?;
    let is_map = |name: &str| name.ends_with(".a7m") && order.choice.wants_inside(name);
    let mut maps = find_like(game, &order.choice, is_map).files;
    maps.retain(|own| order.takes(&own.entry.name));
    if order.most > 0 {
        maps.truncate(order.most);
    }
    let (all, done) = (maps.len(), AtomicUsize::new(0));
    let found = Mutex::new(Islands { maps: all, ..Islands::default() });
    let read = archive::with_bytes_until(stop, &maps, |map, bytes| {
        let members = archive::members(bytes)?;
        for (name, bytes) in members {
            if with_xml
                && island_xml::FILES.contains(&&*name)
                && let Ok(bytes) = &bytes
            {
                let to = format!("{}/{}", map.entry.name, name.replace(".data", ".xml"));
                let own = island_xml::xml(bytes);
                let done = own.and_then(|own| match order.is_trial {
                    true => Ok(()),
                    false => place.write(&to, own.as_bytes(), None),
                });
                let mut own = found.lock().unwrap_or_else(|own| own.into_inner());
                match done {
                    Ok(()) => own.xml += 1,
                    Err(why) => own.failed.push((to, why)),
                }
            }
            let name = format!("{}/{name}", map.entry.name);
            let written = bytes.and_then(|own| {
                if !order.is_trial {
                    place.write(&name, &own, None)?;
                }
                Ok(own.len() as u64)
            });
            let mut own = found.lock().unwrap_or_else(|own| own.into_inner());
            match written {
                Ok(bytes) => {
                    own.files += 1;
                    own.bytes += bytes;
                }
                Err(why) => own.failed.push((name, why)),
            }
        }
        told(Progress { done: done.fetch_add(1, Ordering::Relaxed) + 1, all, bytes: 0 });
        Ok(())
    });
    let mut own = found.into_inner().unwrap_or_else(|own| own.into_inner());
    own.is_stopped = stop.load(Ordering::Relaxed);
    for (map, result) in maps.iter().zip(read) {
        if let Err(why) = result.flatten()
            && !why.ends_with("stopped")
        {
            own.failed.push((map.entry.name.clone(), why));
        }
    }
    own.failed.sort_unstable();
    Ok(own)
}
