//! What each archive has of one file: `stat --save` and `--diff` of app/anno_rda_extract.py.
use std::path::Path;

use super::{Order, Place};
use crate::archive::{self, Live};
use crate::game::Game;

/// The archive, the name of the file there and its bytes, the oldest first. Not where it was taken away.
pub type Version = (String, String, Vec<u8>);

/// All that the archives have of the file *name*.
pub fn versions(game: &Game, name: &str) -> Result<Vec<Version>, String> {
    let name = name.trim().replace('\\', "/").to_lowercase();
    let name = name.trim_matches('/');
    let mut found = Vec::new();
    for archive in game.archives() {
        let own = |own: &&archive::Entry| own.name.replace('\\', "/").to_lowercase() == name;
        for entry in archive.entries.iter().filter(|own| !own.is_deleted()).filter(own) {
            let bytes = archive::bytes(&Live { archive, entry })?;
            found.push((archive.name.clone(), entry.name.clone(), bytes));
        }
    }
    if found.is_empty() { Err(format!("no archive has {name}")) } else { Ok(found) }
}

/// Writes them below *to*, each in a folder with the name of its archive; where they are then.
pub fn save(game: &Game, all: &[Version], to: &Path) -> Result<Vec<String>, String> {
    let place = Place::new(to, &game.folder)?;
    place.make()?;
    let order = Order { is_by_archive: true, ..Order::default() };
    let one = |(archive, name, bytes): &Version| {
        let own = order.target(archive, name);
        place.write(&own, bytes, None).map_err(|why| format!("{own}: {why}"))?;
        Ok(own.into_owned())
    };
    all.iter().map(one).collect()
}
