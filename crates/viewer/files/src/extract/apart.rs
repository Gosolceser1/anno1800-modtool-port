//! What an order takes of a choice: a part of its files, only so many of them, or those of each archive in a folder of
//! their own (`_sampled`, `limit` and `per_archive` of app/anno_rda_extract.py).
use std::borrow::Cow;

use super::{Found, Order, Place, find_like};
use crate::archive::{Archive, Live};
use crate::game::Game;

/// Beside the files of an archive: what it deletes.
const DELETED: &str = "_tombstones.txt";

/// As zlib has it, so that a part is the same as that of the Python program.
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |own, byte| {
        (0..8).fold(own ^ u32::from(*byte), |own, _| {
            (own >> 1) ^ (0xEDB8_8320 & (own & 1).wrapping_neg())
        })
    })
}

fn stem(archive: &str) -> &str {
    let at = archive.len().saturating_sub(4);
    let is_archive = archive.is_char_boundary(at) && archive[at..].eq_ignore_ascii_case(".rda");
    if is_archive { &archive[..at] } else { archive }
}

impl Order {
    /// Where the file *name* of an *archive* goes, below the folder.
    pub fn target<'a>(&self, archive: &str, name: &'a str) -> Cow<'a, str> {
        let name = self.choice.short(name);
        if self.is_by_archive { format!("{}/{name}", stem(archive)).into() } else { name.into() }
    }

    /// Whether it takes all that its choice wants, each file where the game has it.
    pub fn is_whole(&self) -> bool {
        self.most == 0 && !self.has_part() && !self.is_by_archive
    }

    fn has_part(&self) -> bool {
        self.percent.is_some_and(|own| own < 100)
    }

    /// Whether so many *failed* ones are enough to end it.
    pub(super) fn gives_up(&self, failed: usize) -> bool {
        self.most_failed > 0 && failed >= self.most_failed
    }

    /// Whether *name* is in the part of a hundred that is wanted.
    pub(super) fn takes(&self, name: &str) -> bool {
        self.percent.is_none_or(|own| own >= 100 || crc32(name.as_bytes()) % 100 < own.max(1))
    }
}

/// Every archive that is wanted, also with what later ones replace.
fn archives<'a>(game: &'a Game, order: &Order) -> impl Iterator<Item = &'a Archive> {
    game.archives().iter().filter(|own| order.choice.wants_archive(&own.name))
}

fn is_wanted(order: &Order, file: &Live) -> bool {
    let own = file.entry;
    order.choice.wants(&own.name.to_lowercase()) && order.choice.wants_like(own.size, own.time)
}

/// Its files in the order in which they lie in the archives.
pub(super) fn find<'a>(game: &'a Game, order: &Order) -> Found<'a> {
    let mut found = if order.is_by_archive {
        let live = |archive: &'a Archive| {
            let there = archive.entries.iter().filter(|own| !own.is_deleted());
            there.map(move |entry| Live { archive, entry })
        };
        let files = archives(game, order).flat_map(live).filter(|own| is_wanted(order, own));
        Found { files: files.collect(), deleted: Vec::new() }
    } else {
        find_like(game, &order.choice, |name| order.choice.wants(name))
    };
    found.files.retain(|own| order.takes(&own.entry.name));
    if order.most > 0 {
        found.files.truncate(order.most);
    }
    found
}

/// In the folder of each archive the names that it deletes.
pub(super) fn notes(game: &Game, order: &Order, place: &Place) -> Vec<(String, String)> {
    let note = |own: &Archive| {
        let gone = own.entries.iter().filter(|own| own.is_deleted());
        let gone: String = gone.map(|own| format!("{}\n", own.name)).collect();
        let name = order.target(&own.name, DELETED).into_owned();
        let why = place.write(&name, gone.as_bytes(), None).err()?;
        Some((name, why))
    };
    let has_any = |own: &&Archive| own.entries.iter().any(|own| own.is_deleted());
    archives(game, order).filter(has_any).filter_map(note).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_always_the_same_one() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let own = |percent| Order { percent: Some(percent), ..Order::default() };
        let names: Vec<String> = (0..1000).map(|own| format!("data/{own}.cfg")).collect();
        let many = |order: Order| names.iter().filter(|name| order.takes(name)).count();
        assert_eq!((many(own(100)), many(Order::default())), (1000, 1000));
        assert!((200..300).contains(&many(own(25))));
        assert!(!own(25).is_whole() && own(100).is_whole());
    }

    #[test]
    fn each_archive_has_a_folder() {
        let own = Order { is_by_archive: true, ..Order::default() };
        assert_eq!(own.target("Data1.RDA", "data/a.cfg"), "Data1/data/a.cfg");
        assert_eq!(Order::default().target("data1.rda", "data/a.cfg"), "data/a.cfg");
        let mut own = Order::default();
        for (front, there) in [
            ("Data/", "b/c.cfg"),
            ("data\\b", "c.cfg"),
            ("dat", "data/b/c.cfg"),
            ("", "data/b/c.cfg"),
        ] {
            own.choice.drops = front.into();
            assert_eq!(own.target("data1.rda", "data/b/c.cfg"), there, "{front}");
        }
    }
}
