//! Pictures of the game that are not unpacked. The program that has the game open names
//! here how it is asked whether the game has a picture, and how that picture is written
//! as a file at the moment a mod needs a copy of it. Without it only files count.

use std::path::Path;
use std::sync::OnceLock;

/// `known`: whether the game has the picture that this file of the unpacked copy stands
/// for. `fetch`: writes that file if the game has it; whether it is there afterwards.
#[derive(Clone, Copy)]
pub struct Source {
    pub known: fn(&Path) -> bool,
    pub fetch: fn(&Path) -> bool,
}

static SOURCE: OnceLock<Source> = OnceLock::new();

/// The first call counts.
pub fn set_source(source: Source) {
    let _ = SOURCE.set(source);
}

/// Whether the picture can be shown: the file is there, or the game has it.
pub fn is_known(path: &Path) -> bool {
    path.is_file() || SOURCE.get().is_some_and(|source| (source.known)(path))
}

/// Whether the file is there, written out of the game now if need be.
pub fn fetch(path: &Path) -> bool {
    path.is_file() || SOURCE.get().is_some_and(|source| (source.fetch)(path))
}
