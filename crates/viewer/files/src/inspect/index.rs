//! The list of all files that a game brings with it (maindata/file.db, file_h.db in Anno 117): in which order it opens
//! its archives, and what stands there beside what the archives say. The twin of `Index` and `cmd_diff` of
//! app/anno_rda_extract.py.
//!
//! It is a FileDB file with nodes of 32 bits. That of Anno 1800 has 589 MB, so it is gone through and not kept.
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::PathBuf;

use super::Progress;
use crate::archive::{DELETED, ONE_PIECE};
use crate::filedb;
use crate::game::{Game, Which};

const FIRST_ATTRIBUTE: u32 = 0x8000;
const ENTRY: u32 = 1; // of a list
const AT_ONCE: usize = 1 << 20;

/// What an entry of a list holds: the numbers of its attributes and their bytes.
type Record = Vec<(u32, Vec<u8>)>;

struct List {
    place: PathBuf,
    file: BufReader<File>,
    /// Up to there are nodes.
    end: u64,
    names: HashMap<String, u32>,
}

impl List {
    fn open(game: &Game) -> Result<Self, String> {
        let name = match game.which {
            Which::Anno1800 => "file.db",
            Which::Anno117 => "file_h.db",
        };
        let place = game.folder.join("maindata").join(name);
        Self::read(&place).ok_or_else(|| format!("{}: not readable", place.display()))
    }

    fn read(place: &std::path::Path) -> Option<Self> {
        let mut file = File::open(place).ok()?;
        let mut last = [0; 16];
        file.seek(SeekFrom::End(-16)).ok()?;
        file.read_exact(&mut last).ok()?;
        let offset =
            |at: usize| u32::from_le_bytes([last[at], last[at + 1], last[at + 2], last[at + 3]]);
        let (tags, attributes) = (offset(0), offset(4));
        let mut tables = Vec::new();
        file.seek(SeekFrom::Start(tags.into())).ok()?;
        file.read_to_end(&mut tables).ok()?;
        let mut names = filedb::table(&tables, 0)?;
        names.extend(filedb::table(&tables, attributes.checked_sub(tags)? as usize)?);
        file.seek(SeekFrom::Start(0)).ok()?;
        Some(Self {
            place: place.into(),
            file: BufReader::with_capacity(AT_ONCE, file),
            end: tags.into(),
            names: names.into_iter().map(|(number, name)| (name, number.into())).collect(),
        })
    }

    /// Tell *each* entry of the lists *name*, of which there can be several, or only of the *first* one that has some.
    /// None: it is damaged, or has no such list.
    fn entries(&mut self, name: &str, first: bool, mut each: impl FnMut(&Record)) -> Option<()> {
        let list = *self.names.get(name)?;
        let (mut open, mut own): (Vec<u32>, Record) = (Vec::new(), Vec::new());
        let (mut at, mut has_some) = (0, false);
        while at + 8 <= self.end {
            let mut head = [0; 8];
            self.file.read_exact(&mut head).ok()?;
            at += 8;
            let [size, number] = [0, 4]
                .map(|at| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]));
            let is_entry = open.ends_with(&[list, ENTRY]);
            if number >= FIRST_ATTRIBUTE {
                let padded = u64::from(size).next_multiple_of(8);
                if at + padded > self.end {
                    return None;
                }
                at += padded;
                if is_entry && size > 0 {
                    let mut bytes = vec![0; padded as usize];
                    self.file.read_exact(&mut bytes).ok()?;
                    bytes.truncate(size as usize);
                    own.push((number, bytes));
                } else {
                    self.file.seek_relative(padded as i64).ok()?;
                }
            } else if number > 0 {
                open.push(number);
                own.clear();
            } else {
                if is_entry {
                    each(&own);
                    has_some = true;
                }
                // One end more than there are beginnings: that of the file.
                let Some(closed) = open.pop() else { return Some(()) };
                if first && has_some && closed == list {
                    return Some(());
                }
            }
        }
        None
    }

    fn damaged(&self) -> String {
        format!("{}: not readable", self.place.display())
    }
}

/// A text of 16-bit letters up to its end.
fn text(raw: &[u8]) -> String {
    let letters = raw.as_chunks::<2>().0.iter().map(|&own| u16::from_le_bytes(own));
    let letters: Vec<u16> = letters.take_while(|&own| own != 0).collect();
    String::from_utf16_lossy(&letters)
}

/// The numbers of the archives of `Game::archives` in the order in which the game itself opens them. It does not open
/// those that its list does not name: they come first, so that none of their files takes the place of another.
pub fn order(game: &Game) -> Result<Vec<usize>, String> {
    let (found, _) = named(game, &mut List::open(game)?)?;
    let known: HashSet<usize> = found.iter().copied().collect();
    let unnamed = (0..game.archive_names().count()).filter(|at| !known.contains(at));
    Ok(unnamed.chain(found.iter().copied()).collect())
}

/// The numbers of the archives that the list names, in its order, and how many names it has.
fn named(game: &Game, list: &mut List) -> Result<(Vec<usize>, usize), String> {
    let numbers: HashMap<String, usize> =
        game.archive_names().enumerate().map(|(at, name)| (name.to_lowercase(), at)).collect();
    let (mut found, mut all) = (Vec::new(), 0);
    let read = list.entries("ArchiveFiles", true, |own| {
        all += 1;
        let name = own
            .iter()
            .map(|own| &own.1)
            .max_by_key(|own| own.len())
            .map_or(String::new(), |own| text(own));
        let name = name.rsplit(['/', '\\']).next().unwrap_or_default().to_lowercase();
        found.extend(numbers.get(&name).copied().filter(|at| !found.contains(at)));
    });
    read.ok_or_else(|| list.damaged())?;
    Ok((found, all))
}

/// What the list says as a whole.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub place: PathBuf,
    /// Names of archives in it, and the archives that it does not name.
    pub archives: usize,
    pub unnamed: Vec<String>,
    /// Its entries for files, those that take a file away, and those that lie packed in a block.
    pub live: usize,
    pub deleted: usize,
    pub in_blocks: usize,
    /// Those of them that lie inside of another file, and how large all others are, unpacked.
    pub nested: usize,
    pub bytes: u64,
}

/// A number of the list; an entry leaves out the bytes that are 0.
fn value(raw: Option<&Vec<u8>>) -> u64 {
    let bytes = raw.map_or(&[][..], |own| &own[..own.len().min(8)]);
    bytes.iter().rev().fold(0, |sum, &byte| sum << 8 | u64::from(byte))
}

/// Go through the list of the *game* and count.
pub fn told(game: &Game) -> Result<Told, String> {
    let (found, archives) = named(game, &mut List::open(game)?)?;
    let is_unnamed = |own: &(usize, &str)| !found.contains(&own.0);
    let unnamed = game.archive_names().enumerate().filter(is_unnamed).map(|own| own.1.into());
    let mut list = List::open(game)?;
    let mut own =
        Told { place: list.place.clone(), archives, unnamed: unnamed.collect(), ..Told::default() };
    let number = |name: &str| list.names.get(name).copied();
    let name = number("FileName").ok_or_else(|| list.damaged())?;
    let [flags, packed, whole] = ["Flags", "CompressedSize", "UncompressedSize"].map(number);
    let read = list.entries("FileMap", false, |record| {
        let of = |number: u32| record.iter().rev().find(|own| own.0 == number).map(|own| &own.1);
        let value = |number: Option<u32>| value(number.and_then(of));
        let named = of(name).or_else(|| of(FIRST_ATTRIBUTE)).map(|raw| text(raw));
        if value(flags) & u64::from(DELETED) != 0 {
            own.deleted += 1;
        } else if let Some(name) = named.filter(|own| !own.is_empty()) {
            own.live += 1;
            own.in_blocks += usize::from(value(flags) & u64::from(ONE_PIECE) != 0);
            if name.contains('|') {
                own.nested += 1;
            } else {
                let size = Some(value(whole)).filter(|&own| own != 0);
                own.bytes += size.unwrap_or(value(packed));
            }
        }
    });
    read.ok_or_else(|| list.damaged())?;
    Ok(own)
}

/// What is not the same, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Beside {
    /// How many files the archives have, and how many the list.
    pub archives: usize,
    pub listed: usize,
    pub only_archives: Vec<String>,
    pub only_listed: Vec<String>,
    /// The sizes there and there.
    pub sizes: Vec<(String, u64, u64)>,
}

impl Beside {
    pub fn is_same(&self) -> bool {
        self.only_archives.is_empty() && self.only_listed.is_empty() && self.sizes.is_empty()
    }
}

pub fn beside_list(game: &Game, told: impl Fn(Progress)) -> Result<Beside, String> {
    let goes = |done| told(Progress { done, all: 2 });
    goes(0);
    let mut list = List::open(game)?;
    let number = |name: &str| list.names.get(name).copied();
    let name = number("FileName").ok_or_else(|| list.damaged())?;
    let [flags, packed, whole] = ["Flags", "CompressedSize", "UncompressedSize"].map(number);
    let mut listed: HashMap<String, (String, u64)> = HashMap::new();
    let read = list.entries("FileMap", false, |own| {
        let of = |number: u32| own.iter().rev().find(|own| own.0 == number).map(|own| &own.1);
        let value = |number: Option<u32>| value(number.and_then(of));
        let Some(raw) = of(name).or_else(|| of(FIRST_ATTRIBUTE)) else { return };
        let name = text(raw);
        // What lies inside of another file has both names.
        if !name.is_empty() && !name.contains('|') && value(flags) & u64::from(DELETED) == 0 {
            let size = Some(value(whole)).filter(|&own| own != 0).unwrap_or(value(packed));
            listed.insert(name.to_lowercase(), (name, size));
        }
    });
    read.ok_or_else(|| list.damaged())?;
    goes(1);
    let mut names: Vec<&str> = game.names().collect();
    names.sort_unstable();
    let mut own = Beside { archives: names.len(), listed: listed.len(), ..Beside::default() };
    for name in names {
        let size = game.size(name).unwrap_or(0);
        match listed.get(name) {
            None => own.only_archives.push(name.into()),
            Some((shown, other)) if *other != size => own.sizes.push((shown.clone(), size, *other)),
            Some(_) => {}
        }
    }
    let mut others: Vec<_> = listed.iter().filter(|own| !game.has(own.0)).collect();
    others.sort_unstable();
    own.only_listed = others.into_iter().map(|own| own.1.0.clone()).collect();
    goes(2);
    Ok(own)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_gone_through() {
        let node = |number: u32, own: &[u8]| {
            let mut found = [(own.len() as u32).to_le_bytes(), number.to_le_bytes()].concat();
            found.extend(own);
            found.resize(found.len().next_multiple_of(8), 0);
            found
        };
        let mut file: Vec<u8> = Vec::new();
        file.extend([node(2, &[]), node(3, &[]), node(1, &[])].concat());
        file.extend(
            [
                node(0x8001, &[65, 0, 66, 0, 0, 0]),
                node(0, &[]),
                node(0, &[]),
                node(0, &[]),
                node(0, &[]),
            ]
            .concat(),
        );
        let tags = file.len() as u32;
        file.extend(b"\x02\0\0\0\x02\0\x03\0Map\0Files\0");
        let attributes = file.len() as u32;
        file.extend(b"\x01\0\0\0\x01\x80Name\0");
        file.extend([tags.to_le_bytes(), attributes.to_le_bytes()].concat());
        file.extend([8, 0, 0, 0, 0xfd, 0xff, 0xff, 0xff]);
        let place = std::env::temp_dir().join(format!("anno-list-{}.db", std::process::id()));
        std::fs::write(&place, file).unwrap();
        let mut own = List::read(&place).unwrap();
        let mut found = Vec::new();
        own.entries("Files", false, |own| found.push((own[0].0, text(&own[0].1)))).unwrap();
        drop(own);
        std::fs::remove_file(&place).unwrap();
        assert_eq!(found, [(0x8001, "AB".to_string())]);
    }
}
