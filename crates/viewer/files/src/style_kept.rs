//! What the style report measured of the game's own files, kept in a file between two runs: that is
//! nearly all of its work and the same for every mod. It counts only for the game and the program that
//! it was made with; anything else, and a file that is damaged, is made anew.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;

use crate::extract::crc32;
use crate::game::Game;

/// What can be written down and read again.
pub(crate) trait Keep: Sized {
    fn puts(&self, into: &mut Vec<u8>);
    /// None: that is not what stands there.
    fn takes(from: &mut &[u8]) -> Option<Self>;
}

/// Each part of a struct in turn.
macro_rules! keeps {
    ($own:ty { $($part:ident),+ }) => {
        impl $crate::style_kept::Keep for $own {
            fn puts(&self, into: &mut Vec<u8>) {
                $($crate::style_kept::Keep::puts(&self.$part, into);)+
            }
            fn takes(from: &mut &[u8]) -> Option<Self> {
                Some(Self { $($part: $crate::style_kept::Keep::takes(from)?),+ })
            }
        }
    };
}
pub(crate) use keeps;

impl Keep for u64 {
    fn puts(&self, into: &mut Vec<u8>) {
        into.extend(self.to_le_bytes());
    }
    fn takes(from: &mut &[u8]) -> Option<Self> {
        let (own, left) = from.split_first_chunk::<8>()?;
        *from = left;
        Some(Self::from_le_bytes(*own))
    }
}

/// Numbers that are written as a u64.
macro_rules! numbers {
    ($($own:ty: $to:expr, $of:expr;)+) => {$(
        impl Keep for $own {
            fn puts(&self, into: &mut Vec<u8>) {
                $to(*self).puts(into);
            }
            fn takes(from: &mut &[u8]) -> Option<Self> {
                $of(u64::takes(from)?)
            }
        }
    )+};
}
numbers! {
    usize: |own| own as u64, |own: u64| usize::try_from(own).ok();
    i64: i64::cast_unsigned, |own: u64| Some(own.cast_signed());
    f64: f64::to_bits, |own| Some(f64::from_bits(own));
    bool: u64::from, |own| (own < 2).then_some(own == 1);
}

impl Keep for String {
    fn puts(&self, into: &mut Vec<u8>) {
        self.len().puts(into);
        into.extend(self.as_bytes());
    }
    fn takes(from: &mut &[u8]) -> Option<Self> {
        let count = usize::takes(from)?;
        let (own, left) = from.split_at_checked(count)?;
        *from = left;
        Self::from_utf8(own.to_vec()).ok()
    }
}

impl<T: Keep> Keep for Option<T> {
    fn puts(&self, into: &mut Vec<u8>) {
        self.is_some().puts(into);
        self.iter().for_each(|own| own.puts(into));
    }
    fn takes(from: &mut &[u8]) -> Option<Self> {
        if bool::takes(from)? { T::takes(from).map(Some) } else { Some(None) }
    }
}

/// What holds many: how many, then each.
macro_rules! many {
    ($([$($what:tt)+] $own:ty, $one:ty;)+) => {$(
        impl<$($what)+> Keep for $own {
            fn puts(&self, into: &mut Vec<u8>) {
                self.len().puts(into);
                self.iter().for_each(|own| own.puts(into));
            }
            fn takes(from: &mut &[u8]) -> Option<Self> {
                (0..usize::takes(from)?).map(|_| <$one>::takes(from)).collect()
            }
        }
    )+};
}
many! {
    [T: Keep] Vec<T>, T;
    [T: Keep + Ord] BTreeSet<T>, T;
}

impl<K: Keep + Ord, V: Keep> Keep for BTreeMap<K, V> {
    fn puts(&self, into: &mut Vec<u8>) {
        self.len().puts(into);
        for (key, own) in self {
            key.puts(into);
            own.puts(into);
        }
    }
    fn takes(from: &mut &[u8]) -> Option<Self> {
        (0..usize::takes(from)?).map(|_| <(K, V)>::takes(from)).collect()
    }
}

impl<T: Keep, const N: usize> Keep for [T; N] {
    fn puts(&self, into: &mut Vec<u8>) {
        self.iter().for_each(|own| own.puts(into));
    }
    fn takes(from: &mut &[u8]) -> Option<Self> {
        (0..N).map(|_| T::takes(from)).collect::<Option<Vec<T>>>()?.try_into().ok()
    }
}

impl<A: Keep, B: Keep> Keep for (A, B) {
    fn puts(&self, into: &mut Vec<u8>) {
        self.0.puts(into);
        self.1.puts(into);
    }
    fn takes(from: &mut &[u8]) -> Option<Self> {
        Some((A::takes(from)?, B::takes(from)?))
    }
}

impl<A: Keep, B: Keep, C: Keep> Keep for (A, B, C) {
    fn puts(&self, into: &mut Vec<u8>) {
        self.0.puts(into);
        self.1.puts(into);
        self.2.puts(into);
    }
    fn takes(from: &mut &[u8]) -> Option<Self> {
        Some((A::takes(from)?, B::takes(from)?, C::takes(from)?))
    }
}

/// How large a file is, and when it was written.
fn stamp(path: &Path) -> Option<String> {
    let own = fs::metadata(path).ok()?;
    let since = own.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(format!("{} {}", own.len(), since.as_nanos()))
}

/// The program that runs, as its file was at the first question. An update puts another file at the same
/// place while this one still runs, so its own `main` asks at once.
pub fn program() -> Option<&'static str> {
    static OWN: OnceLock<Option<String>> = OnceLock::new();
    OWN.get_or_init(|| stamp(&std::env::current_exe().ok()?)).as_deref()
}

/// Which game this is, and which program: to be asked as soon as the game is open. None: that cannot
/// be said, and nothing is kept.
pub(crate) fn stamps(game: &Game) -> Option<String> {
    let mut all = vec![program()?.to_owned(), stamp(&game.exe())?];
    for own in game.archives() {
        all.push(format!("{} {}", own.name, stamp(&own.path)?));
    }
    Some(all.join("\n"))
}

/// What *file* keeps for the game with these `stamps`, which has no mods.
pub(crate) fn read<T: Keep>(file: &Path, stamps: Option<&str>) -> Option<T> {
    opened(&fs::read(file).ok()?, stamps?)
}

fn opened<T: Keep>(bytes: &[u8], stamps: &str) -> Option<T> {
    let (sum, mut left) = bytes.split_first_chunk::<4>()?;
    if u32::from_le_bytes(*sum) != crc32(left) || String::takes(&mut left)? != stamps {
        return None;
    }
    T::takes(&mut left).filter(|_| left.is_empty())
}

fn closed<T: Keep>(own: &T, stamps: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    stamps.to_owned().puts(&mut bytes);
    own.puts(&mut bytes);
    let sum = crc32(&bytes);
    bytes.splice(0..0, sum.to_le_bytes());
    bytes
}

/// Keep what was measured since the *game* had these stamps. The file gets its name when it is whole.
pub(crate) fn write<T: Keep>(
    file: &Path,
    (game, since): (&Game, Option<&str>),
    own: &T,
) -> Result<(), String> {
    let since = since.ok_or("the files of the game do not tell their age")?;
    if stamps(game).as_deref() != Some(since) {
        return Err("the files of the game were changed meanwhile".into());
    }
    let new = file.with_extension(format!("{}.new", std::process::id()));
    let done = file.parent().map_or(Ok(()), fs::create_dir_all);
    let done = done.and_then(|()| fs::write(&new, closed(own, since)));
    done.and_then(|()| fs::rename(&new, file)).map_err(|why| {
        let _ = fs::remove_file(&new); // it may not be there
        format!("{}: {why}", file.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    type All = (Vec<(String, Option<i64>)>, BTreeMap<String, [f64; 2]>, (BTreeSet<usize>, bool));

    #[test]
    fn what_was_kept_comes_back_and_nothing_else() {
        let own: All = (
            vec![("ü".into(), Some(-7)), (String::new(), None)],
            [("a".to_string(), [0.1, f64::MAX])].into(),
            ([3, 1].into(), true),
        );
        let bytes = closed(&own, "one");
        assert_eq!(opened::<All>(&bytes, "one"), Some(own));
        assert_eq!(opened::<All>(&bytes, "two"), None, "another game");
        assert_eq!(opened::<All>(&bytes[..bytes.len() - 1], "one"), None, "cut off");
        let mut other = bytes.clone();
        *other.last_mut().unwrap() ^= 1;
        assert_eq!(opened::<All>(&other, "one"), None, "damaged");
        assert_eq!(opened::<Vec<u64>>(&bytes, "one"), None, "something else");
        assert_eq!(Vec::<u64>::takes(&mut &u64::MAX.to_le_bytes()[..]), None, "too many");
    }
}
