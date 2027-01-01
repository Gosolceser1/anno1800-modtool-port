//! Writes files of a game into a folder: all, those that a patch changed, or the user's own choice.
//!
//! The twin of `Extractor` in app/anno_rda_extract.py. Nothing is ever written below the folder of the game, and a file
//! gets its name when it is whole. Not here: pictures in another format.
mod apart;
pub(crate) use apart::crc32;
mod check;
mod choice;
mod heard;
pub mod island_xml;
pub mod islands;
mod named;
mod needs;
mod place;
mod record;
pub mod sizes;
pub mod versions;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::archive::{self, Live, Unread};
use crate::game::Game;
pub use check::{Checked, check};
pub use choice::{Choice, PROFILES, Profile, is_like};
use heard::ByArchive;
pub use heard::{Heard, Whole};
pub use named::{Named, Said, named_by, said};
pub use needs::{Needs, Pictures, needs};
use place::Place;
pub use place::{free_on, is_in_game};
use record::Record;
pub use record::made;

/// What becomes of a file that is there with the right size. One of another size is always written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Existing {
    #[default]
    Written,
    Kept,
    /// It stays when it was written after the file was made and after its archive came to this computer. Python goes
    /// by the size alone when it was not told to keep the times.
    KeptWhenNew,
}

#[derive(Clone, Debug, Default)]
pub struct Order {
    pub to: PathBuf,
    pub choice: Choice,
    /// Not when only the files of patches are wanted: those are written in any case.
    pub existing: Existing,
    /// Files in the folder that the game has deleted since go. Without a trial run this removes them.
    pub removes_deleted: bool,
    /// Only count what would be done.
    pub is_trial: bool,
    /// Beside the files a table of what was done with each. Not of a trial run.
    pub is_recorded: bool,
    /// Only so many of a hundred files, always the same ones. None: all.
    pub percent: Option<u32>,
    /// No more files than that; 0: no limit.
    pub most: usize,
    /// Those of each archive in a folder with its name, also what later ones replace. Not with files that a patch
    /// changed.
    pub is_by_archive: bool,
    /// It ends after so many files that could not be written; 0: it goes on.
    pub most_failed: usize,
    /// Each file gets the time at which it was made, as its archive says.
    pub keeps_times: bool,
    /// A folder stays when the last file in it goes.
    pub keeps_empty: bool,
    /// It begins also when the disk has not enough room for all.
    pub ignores_room: bool,
}

/// How far it is, told after each file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub all: usize,
    /// Of what is written.
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Also what a trial run would write.
    pub written: usize,
    pub bytes: u64,
    /// Those files in the order in which they lie in the archives: the archive, the name and the bytes.
    pub files: Vec<(String, String, u64)>,
    /// The written files and their bytes by type.
    pub types: BTreeMap<String, (usize, u64)>,
    pub kept: usize,
    /// Also there already, and left as they are because an archive is damaged: it could have newer ones.
    pub spared: usize,
    /// Where those are that were there already, below the folder.
    pub there: Vec<String>,
    pub deleted: usize,
    /// Files that the game has deleted and that stay, because an archive is damaged.
    pub undeleted: usize,
    /// The name of a file and what was wrong.
    pub failed: Vec<(String, String)>,
    pub is_stopped: bool,
    /// It stopped by itself, after as many failed ones as the order allows.
    pub gave_up: bool,
}

/// What the archives have for a choice.
struct Found<'a> {
    files: Vec<Live<'a>>,
    /// Those that were there once, and the archive that took them away.
    deleted: Vec<(String, String)>,
}

/// The archives of a patch: those that replace or delete a file of an earlier one, by their numbers. Neither game
/// knows such a thing. PROVEN: each opens its archives in the order of the list `ArchiveFiles` of its index and sorts
/// nothing (Anno 1800 0x1400839c0 for file.db, Anno 117 0x1480f6e00 for file_h.db), and the index says of every file
/// which archive has it. In the shipped files these are data10 to data33, and in Anno 117 all of zz_patchfiles.
#[derive(Default)]
struct Patches(HashSet<usize>);

impl Patches {
    /// The archive with the number *own* has a file, or deletes it, that the one with the number *before* had.
    fn sees(&mut self, own: usize, before: Option<usize>) {
        if before.is_some_and(|before| before != own) {
            self.0.insert(own);
        }
    }

    fn has(&self, own: usize) -> bool {
        self.0.contains(&own)
    }
}

fn find<'a>(game: &'a Game, choice: &Choice) -> Found<'a> {
    find_like(game, choice, |name| choice.wants(name))
}

/// *wants*: the names in lower case that are taken.
fn find_like<'a>(game: &'a Game, choice: &Choice, wants: impl Fn(&str) -> bool) -> Found<'a> {
    // A choice of archives sees the game as if there were no others. What a patch changed needs all of them.
    let is_read = |name: &str| choice.is_changed_only() || choice.wants_archive(name);
    let mut first: HashMap<String, usize> = HashMap::new();
    let mut last: HashMap<String, (usize, usize)> = HashMap::new();
    let mut deleted: HashMap<String, usize> = HashMap::new();
    let mut patches = Patches::default();
    let archives = game.archives();
    for (index, archive) in
        archives.iter().enumerate().filter(|(_, archive)| is_read(&archive.name))
    {
        // An archive's own deletions are of what the earlier ones hold.
        for entry in archive.entries.iter().filter(|entry| entry.is_deleted()) {
            let name = entry.name.to_lowercase();
            patches.sees(index, last.remove(&name).map(|own| own.0));
            deleted.insert(name, index);
        }
        for (number, entry) in
            archive.entries.iter().enumerate().filter(|(_, entry)| !entry.is_deleted())
        {
            let name = entry.name.to_lowercase();
            if choice.is_changed_only() {
                first.entry(name.clone()).or_insert(index);
            }
            patches.sees(index, last.insert(name, (index, number)).map(|own| own.0));
        }
    }
    deleted.retain(|name, _| !last.contains_key(name) && wants(name));
    let is_changed = |name: &str, index: usize| {
        let own = &archives[index].name;
        !choice.is_changed_only()
            || choice.wants_archive(own) && (first.get(name) != Some(&index) || patches.has(index))
    };
    let is_like = |(index, number): (usize, usize)| {
        let own: &archive::Entry = &archives[index].entries[number];
        choice.wants_like(own.size, own.time)
    };
    let files = last
        .into_iter()
        .filter(|(name, place)| is_changed(name, place.0) && is_like(*place) && wants(name));
    let live = |(index, number): (usize, usize)| Live {
        archive: &archives[index],
        entry: &archives[index].entries[number],
    };
    let mut files: Vec<Live> = files.map(|(_, place)| live(place)).collect();
    archive::sort(&mut files);
    let of = |(name, index): (String, usize)| (name, archives[index].name.clone());
    let mut deleted: Vec<(String, String)> = deleted.into_iter().map(of).collect();
    deleted.sort_unstable();
    Found { files, deleted }
}

fn kind_of(name: &str) -> String {
    let leaf = name.rsplit(['/', '\\']).next().unwrap_or(name);
    leaf.rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map_or(String::new(), |(_, kind)| kind.to_lowercase())
}

/// Carry out *order*. *told* is called from several threads; *stop* ends the run after the files that are being written.
pub fn run(
    game: &Game,
    order: &Order,
    stop: &AtomicBool,
    told: impl Fn(Progress) + Sync,
) -> Result<Report, String> {
    run_told(game, order, stop, told, |_| {})
}

/// The same; *heard* is told of each file as soon as it is written, and of each archive that is through.
pub fn run_told(
    game: &Game,
    order: &Order,
    stop: &AtomicBool,
    told: impl Fn(Progress) + Sync,
    heard: impl Fn(Heard) + Sync,
) -> Result<Report, String> {
    if order.is_by_archive && order.choice.is_changed_only() {
        return Err("what the patches changed is not in folders by archive".into());
    }
    let place = Place::new(&order.to, &game.folder)?;
    let Found { files, deleted } = apart::find(game, order);
    let target = |file: &Live| order.target(&file.archive.name, &file.entry.name).into_owned();
    let all = files.len();
    let keeps = order.existing != Existing::Written && !order.choice.is_changed_only();
    let came: HashMap<&str, Option<SystemTime>> = match order.existing {
        Existing::KeptWhenNew => {
            let time = |own: &Path| fs::metadata(own).and_then(|own| own.modified()).ok();
            game.archives().iter().map(|own| (own.name.as_str(), time(&own.path))).collect()
        }
        _ => HashMap::new(),
    };
    let is_there = |file: &Live| {
        let Some(written) =
            keeps.then_some(&place).and_then(|place| place.written(&target(file), file.entry.size))
        else {
            return false;
        };
        let made = UNIX_EPOCH + Duration::from_secs(file.entry.time);
        let is_new = || {
            // The time of the file is then its own, and not that of the writing (as in Python, to a second).
            if order.keeps_times && file.entry.time > 0 {
                return written + Duration::from_secs(1) >= made;
            }
            let came = came.get(file.archive.name.as_str()).copied().flatten();
            came.is_some_and(|came| written >= came && written >= made)
        };
        order.existing == Existing::Kept || is_new()
    };
    let there = archive::each(&files, is_there);
    let named = files.iter().zip(&there).filter(|own| *own.1).map(|own| target(own.0));
    let there_already = named.collect();
    let mut record = Record::new();
    files.iter().zip(&there).filter(|own| *own.1).for_each(|own| record.tells("skip", own.0));
    let mut new = there.iter().map(|is_there| !is_there);
    let mut files = files;
    files.retain(|_| new.next().unwrap_or(true));
    let kept = all - files.len();
    // Of a file that a damaged archive has too, the others have only an older one. In folders by archive none
    // replaces that of another.
    let is_wanted = |own: &&Unread| order.choice.wants_archive(&own.name);
    if !order.is_by_archive && game.unread().iter().any(|own| is_wanted(&own)) {
        files.retain(|file| {
            let is_new = !place.has(&target(file));
            if !is_new {
                record.tells("skip", file);
            }
            is_new
        });
    }
    let spared = all - kept - files.len();
    let mut report = Report { kept, spared, there: there_already, ..Report::default() };
    if !order.is_trial {
        place.make()?;
        if !order.ignores_room {
            place.has_room_for(files.iter().map(|file| file.entry.size).sum())?;
        }
    }
    let start = Progress { done: kept + spared, all, bytes: 0 };
    told(start);
    let progress = Mutex::new(start);
    let step = |bytes| {
        let mut own = progress.lock().unwrap_or_else(|own| own.into_inner());
        own.done += 1;
        own.bytes += bytes;
        // The lock is held, so that nobody hears of an earlier state later.
        told(*own);
    };
    let archives = ByArchive::new(game, &files);
    let through = |file: &Live, bytes| {
        let whole = archives.one(&file.archive.name, bytes);
        whole.into_iter().for_each(|own| heard(Heard::Archive(own)));
    };
    let results: Vec<Result<(), String>> = if order.is_trial {
        let counts = |file: &Live| {
            let own = place::check(&file.entry.name).map(|()| step(file.entry.size));
            through(file, own.is_ok().then_some(file.entry.size));
            own
        };
        files.iter().map(counts).collect()
    } else {
        let failed = AtomicUsize::new(0);
        let write = |file: &Live, bytes: &[u8]| {
            if order.gives_up(failed.load(Ordering::Relaxed)) {
                return Err(format!("{}: stopped", file.entry.name));
            }
            let time = Some(file.entry.time).filter(|&own| order.keeps_times && own > 0);
            let own = place.write(&target(file), bytes, time);
            if own.is_ok() {
                heard(Heard::File(&file.archive.name, &file.entry.name, bytes.len() as u64));
            } else if failed.fetch_add(1, Ordering::Relaxed) + 1 == order.most_failed {
                stop.store(true, Ordering::Relaxed);
            }
            step(if own.is_ok() { bytes.len() as u64 } else { 0 });
            through(file, own.is_ok().then_some(bytes.len() as u64));
            own
        };
        archive::with_bytes_until(stop, &files, write).into_iter().map(Result::flatten).collect()
    };
    report.is_stopped = stop.load(Ordering::Relaxed);
    for (file, result) in files.iter().zip(results) {
        match result {
            Ok(()) => {
                record.tells("write", file);
                report.written += 1;
                report.bytes += file.entry.size;
                report.files.push((
                    file.archive.name.clone(),
                    file.entry.name.clone(),
                    file.entry.size,
                ));
                let kind = report.types.entry(kind_of(&file.entry.name)).or_default();
                kind.0 += 1;
                kind.1 += file.entry.size;
            }
            Err(problem) if problem.ends_with(": stopped") => {}
            Err(problem) => {
                record.tells("fail", file);
                report.failed.push((file.entry.name.clone(), problem));
            }
        }
    }
    report.gave_up = order.gives_up(report.failed.len());
    let unread = game.unread().iter().filter(is_wanted);
    report.failed.extend(unread.map(|own| (own.name.clone(), own.told())));
    // A damaged archive may bring back what an older one took away.
    let is_whole = game.unread().is_empty();
    if order.removes_deleted && !report.is_stopped && !is_whole {
        let stays = |own: &&(String, String)| place.has(order.choice.short(&own.0));
        report.undeleted = deleted.iter().filter(stays).count();
    }
    if order.removes_deleted && !report.is_stopped && is_whole {
        for (name, archive) in deleted {
            match place.remove(order.choice.short(&name), order) {
                Ok(true) => {
                    record.deletes(&archive, &name);
                    report.deleted += 1;
                }
                Ok(false) => {}
                Err(problem) => report.failed.push((name, problem)),
            }
        }
    }
    if order.is_by_archive && !order.is_trial && !report.is_stopped {
        report.failed.extend(apart::notes(game, order, &place));
    }
    if order.is_recorded && !order.is_trial {
        record.saves(&order.to)?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Which;

    #[test]
    fn a_patch_has_files_of_an_earlier_archive() {
        let mut own = Patches::default();
        own.sees(0, None);
        own.sees(1, Some(1)); // the same name twice in one archive
        own.sees(2, Some(0));
        assert_eq!([0, 1, 2].map(|at| own.has(at)), [false, false, true]);
    }

    /// In both games the archives that replace files are one block behind those that were there first.
    #[test]
    #[ignore = "needs the games"]
    fn the_patches_are_those_of_the_game() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let choice = Choice { is_changed_only: true, ..Choice::default() };
            let found = find(&game, &choice);
            let mut names: Vec<&str> = found.files.iter().map(|own| &*own.archive.name).collect();
            names.sort_unstable();
            names.dedup();
            println!("PATCHES {:?} {} files of {names:?}", game.which, found.files.len());
            let is_one = |own: &str| match game.which {
                Which::Anno117 => own.starts_with("zz_patchfiles"),
                Which::Anno1800 => own.len() == "data10.rda".len() && own.starts_with("data"),
            };
            assert!(!names.is_empty() && names.iter().all(|own| is_one(own)), "{names:?}");
        }
    }

    #[test]
    fn the_type_is_behind_the_last_dot() {
        assert_eq!(["a.b/c", "a/B.CFG", "a/.hidden"].map(kind_of), ["", "cfg", ""]);
    }
}
