//! The files of a folder on the disk, and whether those of two folders are the same.
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::{Differs, Progress};
use crate::archive::each;
use crate::extract::Choice;
use crate::game::Game;

/// What the extraction of the Python program put beside the files of the game.
const OURS: [&str; 2] = ["_manifest.tsv", "_extract.log"];
const OUR_FOLDER: &str = "_a7m";

/// A file: its name below the folder as it is written, its bytes, and its place.
#[derive(Clone, Debug)]
pub(super) struct Found {
    pub name: String,
    pub size: u64,
    pub path: PathBuf,
}

/// All files below *folder* by their names in lower case, without what belongs to our own programs.
pub(super) fn files(folder: &Path) -> Result<BTreeMap<String, Found>, String> {
    let mut found = BTreeMap::new();
    let mut open = vec![(folder.to_path_buf(), String::new())];
    while let Some((folder, before)) = open.pop() {
        let problem = |why: std::io::Error| format!("{}: {why}", folder.display());
        for own in fs::read_dir(&folder).map_err(problem)? {
            let own = own.map_err(problem)?;
            let leaf = own.file_name().to_string_lossy().into_owned();
            let (low, name) = (leaf.to_lowercase(), format!("{before}{leaf}"));
            let about = fs::metadata(own.path()).map_err(problem)?;
            // A link to a folder could lead back to where it is.
            let is_link = own.file_type().map_err(problem)?.is_symlink();
            if about.is_dir() {
                if low != OUR_FOLDER && !is_link {
                    open.push((own.path(), format!("{name}/")));
                }
            } else if !OURS.contains(&low.as_str()) && !low.starts_with("_checksums.") {
                found.insert(
                    name.to_lowercase(),
                    Found { name, size: about.len(), path: own.path() },
                );
            }
        }
    }
    Ok(found)
}

/// The files below *folder* that the *game* does not have, as an older version of it or somebody left them, as far as
/// the *choice* would take them. Its list of files counts not: what somebody added is on no list.
pub fn extra(game: &Game, folder: &Path, choice: &Choice) -> Result<Vec<String>, String> {
    added(folder, choice, |name| game.has(name))
}

/// The same for a game that *has* some files.
fn added(
    folder: &Path,
    choice: &Choice,
    has: impl Fn(&str) -> bool,
) -> Result<Vec<String>, String> {
    let choice = Choice { files: None, ..choice.clone() };
    let front = choice.drops.trim_matches(['/', '\\']).replace('\\', "/").to_lowercase();
    let whole =
        |own: &str| if front.is_empty() { own.to_owned() } else { format!("{front}/{own}") };
    let is_extra = |own: &String| {
        // One that has not that front keeps its whole path.
        let names = [whole(own), own.clone()];
        !names.iter().any(|own| has(own)) && names.iter().any(|own| choice.wants_file(own))
    };
    let all = files(folder)?.into_iter().filter(|own| is_extra(&own.0));
    Ok(all.map(|own| own.1.name).collect())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Compared {
    pub same: usize,
    /// Only in the first folder, or only in the second one.
    pub new: Vec<String>,
    pub gone: Vec<String>,
    /// With the size in the first folder, then that in the second one.
    pub changed: Vec<Differs>,
    pub unread: Vec<(String, String)>,
    pub is_stopped: bool,
}

impl Compared {
    pub fn is_clean(&self) -> bool {
        let differs = !self.new.is_empty() || !self.gone.is_empty() || !self.changed.is_empty();
        !differs && self.unread.is_empty() && !self.is_stopped
    }
}

/// Whether two files of the same size have the same bytes.
fn is_same(one: &Path, next: &Path) -> Result<bool, String> {
    let open = |path: &Path| File::open(path).map_err(|why| why.to_string());
    let (mut one, mut next) = (open(one)?, open(next)?);
    let mut parts = [vec![0; 1 << 18], vec![0; 1 << 18]];
    loop {
        let [here, there] = &mut parts;
        let long = one.read(here).map_err(|why| why.to_string())?;
        if long == 0 {
            return Ok(true);
        }
        next.read_exact(&mut there[..long]).map_err(|why| why.to_string())?;
        if here[..long] != there[..long] {
            return Ok(false);
        }
    }
}

/// What is new, changed or gone in the folder *newer*, seen from *older*. Every byte is compared.
pub fn compare(
    newer: &Path,
    older: &Path,
    stop: &AtomicBool,
    told: impl Fn(Progress) + Sync,
) -> Result<Compared, String> {
    let (new, old) = (files(newer)?, files(older)?);
    let only = |one: &BTreeMap<String, Found>, next: &BTreeMap<String, Found>| {
        one.iter().filter(|own| !next.contains_key(own.0)).map(|own| own.1.name.clone()).collect()
    };
    let mut found =
        Compared { new: only(&new, &old), gone: only(&old, &new), ..Compared::default() };
    let both: Vec<_> = new.iter().filter_map(|(name, own)| Some((own, old.get(name)?))).collect();
    let done = AtomicUsize::new(0);
    let results = each(&both, |(one, next)| {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let is = if one.size == next.size { is_same(&one.path, &next.path) } else { Ok(false) };
        told(Progress { done: done.fetch_add(1, Ordering::Relaxed) + 1, all: both.len() });
        Some(is)
    });
    for ((own, next), result) in both.iter().zip(results) {
        match result {
            Some(Ok(true)) => found.same += 1,
            Some(Ok(false)) => {
                let (name, sizes) = (own.name.clone(), [own.size, next.size]);
                found.changed.push(Differs { name, sizes });
            }
            Some(Err(why)) => found.unread.push((own.name.clone(), why)),
            None => {}
        }
    }
    found.is_stopped = stop.load(Ordering::Relaxed);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_folders_tell_what_is_new_changed_and_gone() {
        let home = std::env::temp_dir().join(format!("anno-trees-{}", std::process::id()));
        for (name, text) in [
            ("a/same.x", "1"),
            ("b/Same.X", "1"),
            ("a/d/changed.x", "12"),
            ("b/d/changed.x", "21"),
            ("a/longer.x", "123"),
            ("b/longer.x", "1"),
            ("a/new.x", ""),
            ("b/gone.x", ""),
            ("b/_manifest.tsv", ""),
            ("b/_checksums.sha1", ""),
        ] {
            let path = home.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let own = compare(&home.join("a"), &home.join("b"), &AtomicBool::new(false), |_| ());
        fs::remove_dir_all(&home).unwrap();
        let own = own.unwrap();
        assert_eq!((own.same, own.is_clean()), (1, false));
        assert_eq!([&own.new[0], &own.gone[0]], ["new.x", "gone.x"]);
        let changed: Vec<_> =
            own.changed.iter().map(|own| (own.name.as_str(), own.sizes)).collect();
        assert_eq!(changed, [("d/changed.x", [2, 2]), ("longer.x", [3, 1])]);
    }

    #[test]
    fn a_file_that_somebody_added_is_told_also_when_only_what_was_written_counts() {
        let home = std::env::temp_dir().join(format!("anno-extra-{}", std::process::id()));
        let there = ["data/x.cfg", "data/added.txt", "data/other.dds"];
        fs::create_dir_all(home.join("data")).unwrap();
        there.iter().for_each(|name| fs::write(home.join(name), "").unwrap());
        let written = Choice { files: Some(["data/x.cfg".into()].into()), ..Choice::default() };
        let texts = Choice { types: vec!["txt".into()], ..written.clone() };
        let own = [&written, &texts].map(|choice| added(&home, choice, |own| own == "data/x.cfg"));
        fs::remove_dir_all(&home).unwrap();
        let [all, texts] = own.map(|own| own.unwrap());
        assert_eq!(all, ["data/added.txt", "data/other.dds"]);
        assert_eq!(texts, ["data/added.txt"]); // what the user chose counts still
    }
}
