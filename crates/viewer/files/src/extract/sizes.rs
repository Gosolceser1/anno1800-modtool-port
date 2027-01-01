//! How much there is of what: the ready-made profiles and the folders of a game, counted without writing anything.
use std::collections::HashMap;

use super::{Choice, PROFILES, find};
use crate::game::Game;

/// Files and their bytes.
pub type Amount = (usize, u64);

/// The amount of each of the `PROFILES`, in their order.
pub fn of_profiles(game: &Game) -> Vec<Amount> {
    let all = find(game, &Choice::default()).files;
    let names: Vec<String> = all.iter().map(|file| file.entry.name.to_lowercase()).collect();
    let amount = |sizes: &mut dyn Iterator<Item = u64>| {
        sizes.fold((0, 0), |own, size| (own.0 + 1, own.1 + size))
    };
    let one = |profile| {
        let choice = Choice { profiles: vec![profile], ..Choice::default() };
        if choice.needs_archives() {
            return amount(&mut find(game, &choice).files.iter().map(|file| file.entry.size));
        }
        let files = all.iter().zip(&names).filter(|own| choice.wants(own.1));
        amount(&mut files.map(|own| own.0.entry.size))
    };
    PROFILES.iter().map(one).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folders {
    pub all: Amount,
    /// The largest first.
    pub folders: Vec<(String, Amount)>,
    /// The largest files, as many as were asked for.
    pub largest: Vec<(u64, String)>,
}

/// The first *depth* folders of a path; a file above them counts for its own folder.
fn folder_of(name: &str, depth: usize) -> String {
    let parts: Vec<&str> = name.split(['/', '\\']).collect();
    let many = depth.min(parts.len() - 1);
    if many == 0 { "(root)".into() } else { parts[..many].join("/") }
}

pub fn of_folders(game: &Game, choice: &Choice, depth: usize, largest: usize) -> Folders {
    let mut own = Folders::default();
    let mut folders: HashMap<String, Amount> = HashMap::new();
    let mut files = Vec::new();
    for file in find(game, choice).files {
        let (name, size) = (&file.entry.name, file.entry.size);
        for amount in
            [&mut own.all, folders.entry(folder_of(choice.short(name), depth)).or_default()]
        {
            amount.0 += 1;
            amount.1 += size;
        }
        files.push((size, name));
    }
    own.folders = folders.into_iter().collect();
    own.folders
        .sort_unstable_by(|one, next| next.1.1.cmp(&one.1.1).then_with(|| one.0.cmp(&next.0)));
    files.sort_unstable_by(|one, next| next.cmp(one));
    own.largest =
        files.into_iter().take(largest).map(|(size, name)| (size, name.clone())).collect();
    own
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_counts_for_the_folder_that_holds_it() {
        let all = [("a/b/c/d.x", "a/b"), ("a/b/d.x", "a/b"), ("a/d.x", "a"), ("d.x", "(root)")];
        for (name, folder) in all {
            assert_eq!(folder_of(name, 2), folder, "{name}");
        }
    }
}
