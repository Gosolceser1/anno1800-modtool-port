//! What is heard of an extraction while it runs. The files of all archives are written at once: so here is counted
//! which archive is through (the lines `[ 3/41] data12.rda` of app/anno_rda_extract.py).
use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::archive::Live;
use crate::game::Game;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard<'a> {
    /// That file of that archive is written, with so many bytes.
    File(&'a str, &'a str, u64),
    /// An archive is through.
    Archive(Whole<'a>),
}

/// What was written of an archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Whole<'a> {
    pub name: &'a str,
    /// Its place among the archives of the game, from 1, and how many there are.
    pub at: usize,
    pub of: usize,
    pub files: usize,
    pub bytes: u64,
}

/// For each archive what was written of it, and how many of its files are still to come.
pub struct ByArchive<'a>(BTreeMap<&'a str, Mutex<(Whole<'a>, usize)>>);

impl<'a> ByArchive<'a> {
    pub fn new(game: &'a Game, files: &[Live<'a>]) -> Self {
        let of = game.archives().len();
        let mut all = BTreeMap::new();
        for (at, own) in game.archives().iter().enumerate() {
            let left = files.iter().filter(|file| file.archive.name == own.name).count();
            if left > 0 {
                let name = own.name.as_str();
                let whole = Whole { name, at: at + 1, of, files: 0, bytes: 0 };
                all.insert(name, Mutex::new((whole, left)));
            }
        }
        Self(all)
    }

    /// One more file of that *archive* is through; *bytes*: it was written. The archive, when it was the last one.
    pub fn one(&self, archive: &str, bytes: Option<u64>) -> Option<Whole<'a>> {
        let mut own = self.0.get(archive)?.lock().unwrap_or_else(|own| own.into_inner());
        let (whole, left) = &mut *own;
        whole.files += usize::from(bytes.is_some());
        whole.bytes += bytes.unwrap_or(0);
        *left = left.saturating_sub(1);
        (*left == 0).then_some(*whole)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archive_is_told_when_its_last_file_is_through() {
        let whole = Whole { name: "data1.rda", at: 2, of: 9, files: 0, bytes: 0 };
        let own = ByArchive(BTreeMap::from([("data1.rda", Mutex::new((whole, 3)))]));
        assert_eq!((own.one("data1.rda", Some(7)), own.one("data1.rda", None)), (None, None));
        assert_eq!(own.one("data1.rda", Some(5)), Some(Whole { files: 2, bytes: 12, ..whole }));
        assert_eq!(own.one("data2.rda", Some(5)), None);
    }
}
