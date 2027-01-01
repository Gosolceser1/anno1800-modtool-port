//! Which object a file belongs to: the one that names it, itself or through the files that it hangs into itself. For
//! folders that hold the files of more than one object, where names and folders cannot tell.
//!
//! That a file names another is read from the files of the game. To which of several that name it a file is put is a
//! choice of the viewer, for its list alone.
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, PoisonError};

use super::needs::{Pictures, Search, names_others};
use crate::game::Game;

/// The most detailed one of the files that a model is shipped in, and as many simpler ones are looked for.
const WHOLE: &str = "_lod0.rdm";
const SIMPLER: std::ops::RangeInclusive<usize> = 1..=9;

/// Which files each object names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Named {
    numbers: HashMap<String, u32>,
    /// For each file the number of its object.
    owners: Vec<Option<u32>>,
    /// So many .cfg and .prp were followed.
    pub read: usize,
}

impl Named {
    /// The number of the object that *file* belongs to: the things come first, then the loose ones. None: nothing
    /// names it.
    pub fn owner(&self, file: &str) -> Option<usize> {
        let of = |own: &str| self.owners[*self.numbers.get(own)? as usize].map(|own| own as usize);
        of(file).or_else(|| of(&twin(file)?))
    }
}

/// Anno 117 has a baked copy of data/ in shared/. Anno 1800 has no such folder, so there it finds nothing.
fn twin(file: &str) -> Option<String> {
    let other = |from: &str, to: &str| Some(format!("{to}{}", file.strip_prefix(from)?));
    other("data/", "shared/").or_else(|| other("shared/", "data/"))
}

/// The files with a number each, and what those that were read name.
#[derive(Default)]
struct Web {
    numbers: HashMap<String, u32>,
    names: Vec<Vec<u32>>,
}

impl Web {
    fn number(&mut self, file: &str) -> u32 {
        if let Some(&own) = self.numbers.get(file) {
            return own;
        }
        self.numbers.insert(file.into(), self.names.len() as u32);
        self.names.push(Vec::new());
        self.names.len() as u32 - 1
    }
}

/// What every .cfg and .prp of a game names, each name kept once.
pub struct Said {
    web: Web,
    /// Those that were read.
    read: Vec<bool>,
}

impl Said {
    /// The files by their numbers.
    pub(crate) fn files(&self) -> Vec<&str> {
        let mut all = vec![""; self.web.names.len()];
        self.web.numbers.iter().for_each(|(name, own)| all[*own as usize] = name);
        all
    }

    /// The numbers of all files that *file* names, and that these name, itself not counted.
    pub(crate) fn reached(&self, file: &str) -> HashSet<u32> {
        let number = |own: &str| self.web.numbers.get(own).copied();
        let Some(first) = number(file).or_else(|| number(&twin(file)?)) else {
            return HashSet::new();
        };
        let mut found = HashSet::from([first]);
        let mut left = vec![first];
        while let Some(own) = left.pop() {
            let next = self.web.names[own as usize].iter().copied();
            left.extend(next.filter(|own| found.insert(*own)));
        }
        found.remove(&first);
        found
    }
}

/// The same, read; nothing where one cannot be read. All cores work, and what is packed together is unpacked once.
/// The objects reach nearly all of these files, so nobody has to know the objects before: it goes beside the catalogue.
pub fn said(game: &Game) -> Said {
    let files: Vec<String> =
        game.names().filter(|own| names_others(own)).map(str::to_owned).collect();
    let web = Mutex::new(Web::default());
    let names = |file: &str, bytes: &[u8]| {
        // Not what a rock takes from its effect, which all rocks share.
        let own = Search::new(game, Pictures::Every, None).of(&file.to_lowercase(), bytes);
        let mut all: Vec<String> = own.files.into_iter().collect();
        with_simpler(game, &mut all);
        let mut web = web.lock().unwrap_or_else(PoisonError::into_inner);
        all.iter().map(|own| web.number(own)).collect::<Vec<u32>>()
    };
    let found = game.each_named(files.iter(), names);
    let mut web = web.into_inner().unwrap_or_else(PoisonError::into_inner);
    let mut read = Vec::new();
    for (file, names) in found {
        let file = web.number(&file) as usize;
        web.names[file] = names.unwrap_or_default();
        read.resize(web.names.len(), false);
        read[file] = true;
    }
    Said { web, read }
}

/// The simpler copies of a model go with it.
fn with_simpler(game: &Game, all: &mut Vec<String>) {
    for at in 0..all.len() {
        let Some(stem) = all[at].strip_suffix(WHOLE).map(str::to_owned) else { continue };
        let simpler = SIMPLER.map(|own| format!("{stem}_lod{own}.rdm"));
        all.extend(simpler.filter(|own| game.has(own)));
    }
}

/// To which object each file belongs that one of them names and that lies in the folder of that one's look or below
/// it: what many objects share lies elsewhere and belongs to none. *things*: those that the data of the game names,
/// each with its looks; *loose*: the .cfg of the others. A thing goes before a loose one; of its kind, the one whose
/// look lies nearest, then the one that names it by the fewest steps, of these the one with the most looks that do,
/// and then the first.
pub fn named_by(said: Said, things: &[&[String]], loose: &[String]) -> Named {
    let Said { mut web, mut read } = said;
    let mut left: Vec<u32> =
        things.iter().flat_map(|own| own.iter()).chain(loose).map(|own| web.number(own)).collect();
    let mut seen = vec![false; web.names.len()];
    read.resize(web.names.len(), false);
    let mut count = 0;
    while let Some(file) = left.pop() {
        let file = file as usize;
        if !std::mem::replace(&mut seen[file], true) {
            count += usize::from(read[file]);
            left.extend(&web.names[file]);
        }
    }
    let numbers = |own: &[String]| own.iter().map(|own| web.numbers[own]).collect::<Vec<u32>>();
    let looks = things.iter().map(|own| (numbers(own), false));
    let looks = looks.chain(loose.iter().map(|own| (vec![web.numbers[own]], true)));
    let mut paths = vec![""; web.names.len()];
    web.numbers.iter().for_each(|(path, &own)| paths[own as usize] = below_all(path));
    let owners = owners(&web.names, &paths, &looks.collect::<Vec<_>>());
    Named { numbers: web.numbers, owners, read: count }
}

/// Without the first folder: a file and its baked copy lie in one place.
fn below_all(path: &str) -> &str {
    path.strip_prefix("data/").or_else(|| path.strip_prefix("shared/")).unwrap_or(path)
}

/// *names*: what each of the *paths* names; *objects*: the looks of each, and whether it is a loose one.
fn owners(names: &[Vec<u32>], paths: &[&str], objects: &[(Vec<u32>, bool)]) -> Vec<Option<u32>> {
    /// How near its look lies (the letters of its folder) and the steps from there.
    type Way = (Reverse<usize>, u32);
    /// Whether it is a loose one, the best way, how many looks have one as good, and the number of the object.
    type Claim = (bool, Way, Reverse<u32>, u32);
    let mut best: Vec<Option<Claim>> = vec![None; names.len()];
    // The last look that came to a file, and for the object that has it: the best way and how many are as good.
    let mut seen = vec![u32::MAX; names.len()];
    let mut own: Vec<Option<(Way, u32)>> = vec![None; names.len()];
    let (mut look, mut touched) = (0, Vec::new());
    for (number, (looks, is_loose)) in objects.iter().enumerate() {
        for &first in looks {
            let home =
                &paths[first as usize][..paths[first as usize].rfind('/').map_or(0, |at| at + 1)];
            let mut now = vec![first];
            seen[first as usize] = look;
            for steps in 0.. {
                let mut next = Vec::new();
                for file in now {
                    if paths[file as usize].starts_with(home) {
                        let way = (Reverse(home.len()), steps);
                        let known = &mut own[file as usize];
                        *known = Some(match *known {
                            Some(known) if known.0 < way => known,
                            Some((same, looks)) if same == way => (same, looks + 1),
                            _ => (way, 1),
                        });
                        touched.push(file);
                    }
                    for &name in &names[file as usize] {
                        if seen[name as usize] != look {
                            seen[name as usize] = look;
                            next.push(name);
                        }
                    }
                }
                if next.is_empty() {
                    break;
                }
                now = next;
            }
            look += 1;
        }
        for file in touched.drain(..) {
            let Some((way, looks)) = own[file as usize].take() else { continue };
            let new = (*is_loose, way, Reverse(looks), number as u32);
            let best = &mut best[file as usize];
            *best = Some(best.map_or(new, |own| own.min(new)));
        }
    }
    best.into_iter().map(|own| own.map(|own| own.3)).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};

    use super::*;
    use crate::catalogue::Catalogue;
    use crate::game::Which;

    /// What each file of `FILES` names.
    fn web() -> Vec<Vec<u32>> {
        let mut names = vec![Vec::new(); FILES.len()];
        let mut says = |file: &str, all: &[&str]| {
            names[at(file) as usize] = all.iter().map(|own| at(own)).collect()
        };
        says("g/a.cfg", &["g/part.cfg", "g/both.rdm", "g/a.rdm", "wood.dds"]);
        says("g/b.cfg", &["g/wheel.rdm", "g/both.rdm", "wood.dds"]);
        says("g/c.cfg", &["g/both.rdm", "g/a.cfg"]);
        says("g/part.cfg", &["g/wheel.rdm", "g/part.cfg", "g/a.cfg"]); // a circle
        says("g/loose.cfg", &["g/part.cfg", "g/own.rdm", "g/wheel.rdm"]);
        says("g/deep/d.cfg", &["g/deep/d.rdm", "g/both.rdm"]);
        names
    }

    const FILES: [&str; 12] = [
        "g/a.cfg",
        "g/b.cfg",
        "g/c.cfg",
        "g/part.cfg",
        "g/loose.cfg",
        "g/deep/d.cfg",
        "g/both.rdm",
        "g/a.rdm",
        "g/wheel.rdm",
        "g/own.rdm",
        "g/deep/d.rdm",
        "wood.dds",
    ];

    fn at(own: &str) -> u32 {
        FILES.iter().position(|one| *one == own).unwrap() as u32
    }

    #[test]
    fn a_file_belongs_to_the_nearest_that_names_it() {
        let object =
            |own: &[&str], is_loose| (own.iter().map(|own| at(own)).collect::<Vec<_>>(), is_loose);
        let objects = [
            object(&["g/a.cfg"], false),
            object(&["g/b.cfg", "g/c.cfg"], false),
            object(&["g/deep/d.cfg"], false),
            object(&["g/loose.cfg"], true),
        ];
        let found = owners(&web(), &FILES, &objects);
        let of = |own: &str| found[at(own) as usize];
        assert_eq!(of("g/wheel.rdm"), Some(1)); // the first needs a step more, and the last is a loose one
        assert_eq!(of("g/part.cfg"), Some(0)); // though the loose one names it too
        assert_eq!(of("g/both.rdm"), Some(1)); // two looks against one, and it is not below g/deep
        assert_eq!([of("g/a.cfg"), of("g/a.rdm")], [Some(0); 2]); // its own look, though c names it
        assert_eq!([of("g/loose.cfg"), of("g/own.rdm")], [Some(3); 2]);
        assert_eq!(of("g/deep/d.rdm"), Some(2));
        assert_eq!(of("wood.dds"), None); // it lies in the folder of neither
        assert_eq!(owners(&web(), &FILES, &objects[..1])[at("g/own.rdm") as usize], None);
    }

    #[test]
    fn of_two_that_hang_one_into_the_other_the_nearer_has_the_file() {
        // The outer one names the inner, and so its model by two steps.
        let names = [vec![1], vec![2], vec![]];
        let paths = ["g/ship.cfg", "g/mast/mast.cfg", "g/mast/mast.rdm"];
        let found = owners(&names, &paths, &[(vec![0], false), (vec![1], false)]);
        assert_eq!(found, [Some(0), Some(1), Some(1)]);
        // A loose one goes to the thing that hangs it into itself, with what it names.
        let found = owners(&names, &paths, &[(vec![0], false), (vec![1], true)]);
        assert_eq!(found, [Some(0); 3]);
    }

    #[test]
    fn a_baked_copy_goes_with_its_source() {
        let numbers =
            HashMap::from([("data/a/x.rdm".to_owned(), 0), ("data/a/y.rdm".to_owned(), 1)]);
        let own = Named { numbers, owners: vec![Some(3), None], read: 1 };
        assert_eq!([own.owner("data/a/x.rdm"), own.owner("shared/a/x.rdm")], [Some(3), Some(3)]);
        assert_eq!([own.owner("shared/a/y.rdm"), own.owner("data/z.rdm")], [None, None]);
    }

    fn folder(file: &str) -> &str {
        file.rsplit_once('/').map_or("", |own| own.0)
    }

    /// ANNO_GAMES: folders, `;` between them.
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn a_folder_of_several_things_is_told_apart() {
        for path in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(path.as_ref()).unwrap();
            let all = Catalogue::read(&game).unwrap();
            let things: Vec<&[String]> = all.things.iter().map(|own| &own.files[..]).collect();
            let began = std::time::Instant::now();
            let said = said(&game);
            let took = began.elapsed();
            let again = std::time::Instant::now();
            let found = named_by(said, &things, &all.others);
            let again = again.elapsed();
            let mut folders: HashMap<&str, BTreeSet<usize>> = HashMap::new();
            for (number, looks) in things.iter().enumerate() {
                for own in looks.iter() {
                    folders.entry(folder(own)).or_default().insert(number);
                }
            }
            let (mut of_things, mut of_loose, mut of_none) = (0, 0, 0);
            let mut kinds: HashMap<&str, usize> = HashMap::new();
            for name in game.names() {
                match found.owner(name) {
                    Some(own) if own < things.len() => of_things += 1,
                    Some(_) => of_loose += 1,
                    None => {
                        of_none += 1;
                        *kinds.entry(name.rsplit_once('.').map_or("", |own| own.1)).or_default() +=
                            1;
                    }
                }
            }
            let mut kinds: Vec<_> = kinds.into_iter().collect();
            kinds.sort_unstable_by_key(|own| Reverse(own.1));
            println!(
                "NAMED {path}: {} things, {} loose, {} .cfg and .prp followed, read in {took:.2?}, \
                 told apart in {again:.2?}; {of_things} \
                 files of things, {of_loose} of loose ones, {of_none} named by none {:?}; {} of {} folders have several \
                 things",
                things.len(),
                all.others.len(),
                found.read,
                &kinds[..kinds.len().min(9)],
                folders.values().filter(|own| own.len() > 1).count(),
                folders.len()
            );
            // Every look is its own, or that of another thing that has it too; no thing names a loose one that stays.
            for (number, looks) in things.iter().enumerate() {
                for own in looks.iter() {
                    let owner = found.owner(own).unwrap();
                    assert!(owner == number || things[owner].contains(own), "{own}");
                }
            }
            let taken = all.others.iter().filter(|own| found.owner(own).unwrap() < things.len());
            println!(
                "LOOSE that a thing hangs into itself: {} of {}",
                taken.count(),
                all.others.len()
            );
            let of =
                |guid: i64| all.things.iter().position(|own| own.guids.contains(&guid)).unwrap();
            let files = |number: usize| {
                game.names().filter(|own| found.owner(own) == Some(number)).collect::<HashSet<_>>()
            };
            if game.which == Which::Anno117 {
                // The Arena of the campaign and the Colosseum have one folder.
                let [arena, colosseum] = [97849, 3621].map(|own| files(of(own)));
                let stage = |own: &&&str| {
                    own.contains("stage_2") || own.contains("stage2") || own.contains("stage_02")
                };
                println!("ARENA {} files, COLOSSEUM {}", arena.len(), colosseum.len());
                assert!(arena.len() > 20);
                assert_eq!(colosseum.iter().filter(stage).count(), 0);
                assert!(
                    !arena.iter().any(|own| own.contains("naumachia") || own.contains("crowd"))
                );
            }
        }
    }
}
