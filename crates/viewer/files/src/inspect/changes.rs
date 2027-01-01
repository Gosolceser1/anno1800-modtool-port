//! What each archive of a game does with the files of those before it: replaces them, takes them away or adds new ones.
//! The twin of the counting in `cmd_overwrites` of app/anno_rda_extract.py.
use std::collections::HashMap;

use super::order;
use crate::archive::{self, Archive, Entry, Live};
use crate::game::Game;

/// One entry of one archive: the numbers of the step and of the entry.
pub type Place = (usize, usize);

/// A file that an archive replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replaced {
    pub name: String,
    /// What was there, and what is there now.
    pub before: Place,
    pub now: Place,
    /// Their sizes.
    pub old: u64,
    pub new: u64,
}

/// What one archive does.
#[derive(Clone, Debug, Default)]
pub struct Step {
    pub name: String,
    /// Its number in the game.
    archive: usize,
    /// Files that were never there before.
    pub new: usize,
    /// Bytes of all that was not there, also of what had been taken away.
    pub new_bytes: u64,
    /// In the order of its lists.
    pub replaced: Vec<Replaced>,
    pub replaced_bytes: u64,
    /// What it takes away, with the size.
    pub gone: Vec<(String, u64)>,
    pub gone_bytes: u64,
    /// The names of all that was not there.
    pub added: Vec<String>,
    /// So many files are there after it.
    pub files: usize,
}

/// A file with several versions.
#[derive(Clone, Debug)]
pub struct Many {
    pub name: String,
    pub versions: usize,
    /// The archives that had it first and that have it last.
    pub first: usize,
    pub last: usize,
    pub size: u64,
    /// The bytes of all versions together.
    pub bytes: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub steps: Vec<Step>,
    /// Files that are there in the end.
    pub files: usize,
    /// How many files have more than one version.
    pub several: usize,
    /// The bytes that were replaced in each folder, of two parts, the most first.
    pub folders: Vec<(String, u64)>,
    /// The files with the most versions.
    pub most: Vec<Many>,
}

struct State {
    name: String,
    is_there: bool,
    place: Place,
    size: u64,
    versions: usize,
    first: usize,
    bytes: u64,
}

/// The entries of an archive with a file, each name once: it stands where it was first and is the one that came last.
fn files(own: &Archive) -> Vec<(String, usize)> {
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut found: Vec<(String, usize)> = Vec::new();
    for (number, entry) in own.entries.iter().enumerate().filter(|(_, own)| !own.is_deleted()) {
        let key = entry.name.to_lowercase();
        match places.get(&key) {
            Some(&at) => found[at].1 = number,
            None => {
                places.insert(key.clone(), found.len());
                found.push((key, number));
            }
        }
    }
    found
}

/// Go through the archives in the order in which the game opens them; of folders and of files with several versions only
/// *most* are named.
pub fn changes(game: &Game, most: usize) -> Result<Changes, String> {
    Ok(of(game.archives(), &order(game)?, most))
}

fn of(archives: &[Archive], order: &[usize], most: usize) -> Changes {
    let mut states: Vec<State> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    let mut folders: Vec<(String, u64)> = Vec::new();
    let mut own = Changes::default();
    let mut there = 0;
    let lists = archive::each(order, |&at| files(&archives[at]));
    for (at, (&number, list)) in order.iter().zip(lists).enumerate() {
        let archive = &archives[number];
        let mut step = Step { name: archive.name.clone(), archive: number, ..Step::default() };
        for (key, number) in list {
            let entry = &archive.entries[number];
            let (place, size) = ((at, number), entry.size);
            let Some(&known) = known.get(&key) else {
                known.insert(key, states.len());
                states.push(State {
                    name: entry.name.clone(),
                    is_there: true,
                    place,
                    size,
                    versions: 1,
                    first: at,
                    bytes: size,
                });
                there += 1;
                step.new += 1;
                step.new_bytes += size;
                step.added.push(entry.name.clone());
                continue;
            };
            let state = &mut states[known];
            if state.is_there {
                step.replaced_bytes += state.size;
                let folder = entry.name.split('/').take(2).collect::<Vec<_>>().join("/");
                match folders.iter_mut().find(|own| own.0 == folder) {
                    Some(own) => own.1 += state.size,
                    None => folders.push((folder, state.size)),
                }
                let (before, old) = (state.place, state.size);
                step.replaced.push(Replaced {
                    name: entry.name.clone(),
                    before,
                    now: place,
                    old,
                    new: size,
                });
            } else {
                there += 1;
                step.new_bytes += size;
                step.added.push(entry.name.clone());
            }
            state.name.clone_from(&entry.name);
            (state.is_there, state.place, state.size) = (true, place, size);
            state.versions += 1;
            state.bytes += size;
        }
        for entry in archive.entries.iter().filter(|own| own.is_deleted()) {
            let state = known.get(&entry.name.to_lowercase()).map(|&at| &mut states[at]);
            let Some(state) = state.filter(|own| own.is_there) else { continue };
            state.is_there = false;
            state.place = (at, state.place.1);
            step.gone.push((state.name.clone(), state.size));
            step.gone_bytes += state.size;
            there -= 1;
        }
        step.files = there;
        own.steps.push(step);
    }
    own.files = there;
    folders.sort_by_key(|own| std::cmp::Reverse(own.1));
    folders.truncate(most);
    own.folders = folders;
    let mut several: Vec<&State> = states.iter().filter(|own| own.versions > 1).collect();
    own.several = several.len();
    several.sort_by_key(|own| std::cmp::Reverse((own.versions, own.size)));
    let many = several.into_iter().take(most).map(|own| Many {
        name: own.name.clone(),
        versions: own.versions,
        first: own.first,
        last: own.place.0,
        size: own.size,
        bytes: own.bytes,
    });
    own.most = many.collect();
    own
}

/// The number of the newest patch: the last archive that replaces a file of an earlier one or takes it away. The games
/// know no patches by name; they open their archives in the order of their index (1800 0x1400839c0, 117 0x1480f6e00).
pub fn latest(steps: &[Step]) -> Option<usize> {
    steps.iter().rposition(|own| !own.replaced.is_empty() || !own.gone.is_empty())
}

/// The bytes of one version of a file.
pub fn version(game: &Game, own: &Changes, (step, entry): Place) -> Result<Vec<u8>, String> {
    let own: Option<(&Archive, &Entry)> = own
        .steps
        .get(step)
        .and_then(|own| game.archives().get(own.archive))
        .and_then(|own| Some((own, own.entries.get(entry)?)));
    let (archive, entry) = own.ok_or("there is no such version")?;
    archive::bytes(&Live { archive, entry })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(name: &str, files: &[(&str, u64)], gone: &[&str]) -> Archive {
        let mut entries: Vec<Entry> =
            files.iter().map(|own| Entry::plain(own.0, own.1, false)).collect();
        entries.extend(gone.iter().map(|own| Entry::plain(own, 0, true)));
        Archive { name: name.into(), path: name.into(), entries, loose: Vec::new() }
    }

    #[test]
    fn archives_replace_and_take_away() {
        let all = [
            archive("data0.rda", &[("a/b/One", 10), ("a/b/two", 20)], &[]),
            archive("data1.rda", &[("a/b/one", 11)], &["a/b/TWO", "a/none"]),
            archive("de_de0.rda", &[("a/b/two", 5), ("a/b/one", 12)], &[]),
        ];
        let own = of(&all, &[0, 1, 2], 9);
        let told = |at: usize| {
            let own = &own.steps[at];
            (
                own.new,
                own.new_bytes,
                own.replaced.len(),
                own.replaced_bytes,
                own.gone.len(),
                own.files,
            )
        };
        assert_eq!(
            [told(0), told(1), told(2)],
            [(2, 30, 0, 0, 0, 2), (0, 0, 1, 10, 1, 1), (0, 5, 1, 11, 0, 2)]
        );
        assert_eq!((own.files, own.several, latest(&own.steps)), (2, 2, Some(2)));
        // Its name makes no patch of one that only brings new files.
        let all = [
            archive("data0.rda", &[("a", 1)], &[]),
            archive("zz_patchfiles_1.rda", &[("b", 1)], &[]),
        ];
        assert_eq!(latest(&of(&all, &[0, 1], 9).steps), None);
        assert_eq!(own.folders, [("a/b".to_string(), 21)]);
        let one = &own.most[0];
        assert_eq!(
            (&*one.name, one.versions, one.first, one.last, one.bytes),
            ("a/b/one", 3, 0, 2, 33)
        );
        assert_eq!(own.steps[2].replaced[0].before, (1, 0));
    }
}
