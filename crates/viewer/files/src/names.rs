//! Which files belong to one asset, by their paths: `asset_group_key`, `_group_member_rank`
//! and `group_asset_paths` of app/anno_asset_browser.py. The word lists come from there.
//!
//! None comes back for a path with a character outside ASCII or a backslash.
use std::cmp::Reverse;
use std::collections::HashMap;

/// The word lists, each joined by line breaks in Python.
pub struct Words<'a> {
    /// Folders that hold the parts of an asset ("rdm", "maps").
    pub folders: Vec<&'a str>,
    /// What stands behind an asset's name in that of a part ("diff", "cutout").
    pub endings: Vec<&'a str>,
    /// The kinds of files, the one that leads an asset first ("cfg", "rdm").
    pub kinds: Vec<&'a str>,
}

/// The files by asset: *order* has the numbers of the paths, asset after asset in the order
/// they first appear, the leading file first; *sizes* says how many each asset has.
#[derive(Debug, PartialEq)]
pub struct Groups {
    pub keys: Vec<String>,
    pub order: Vec<u32>,
    pub sizes: Vec<u32>,
}

pub fn groups(paths: &[&str], words: &Words) -> Option<Groups> {
    let low: Vec<String> = paths
        .iter()
        .map(|path| {
            let plain = path.is_ascii() && !path.contains(['\\', '\n']);
            plain.then(|| path.to_ascii_lowercase())
        })
        .collect::<Option<_>>()?;
    let keys: Vec<String> = low.iter().map(|path| key(path, words)).collect();
    let mut numbers = HashMap::with_capacity(keys.len());
    let mut present: HashMap<&str, ()> = HashMap::with_capacity(keys.len());
    present.extend(keys.iter().map(|key| (key.as_str(), ())));
    let mut members: Vec<Vec<u32>> = Vec::new();
    for (path, key) in keys.iter().enumerate() {
        // institution_01/rdm/institution_01_main.rdm belongs to the asset its folder is
        // named after, institution_01/institution_01.cfg.
        let folder = parent(key);
        let owner = format!("{folder}/{}", last(folder));
        let key = present.get_key_value(owner.as_str()).map_or(key.as_str(), |(&owner, _)| owner);
        let number = *numbers.entry(key).or_insert(members.len());
        if number == members.len() {
            members.push(Vec::new());
        }
        members[number].push(path as u32);
    }
    for files in &mut members {
        files.sort_by_cached_key(|&file| rank(&low[file as usize], words));
    }
    let sizes = members.iter().map(|files| files.len() as u32).collect();
    let order = members.into_iter().flatten().collect();
    Some(Groups { keys, order, sizes })
}

/// The key of the asset that the file *path*, in lower case, belongs to.
pub fn key(path: &str, words: &Words) -> String {
    // Anno 117 has a baked copy of data/ in shared/: one asset.
    let normalized = match path.strip_prefix("shared/") {
        Some(rest) => format!("data/{rest}"),
        None => path.to_string(),
    };
    let mut folder = parent(&normalized);
    while !folder.is_empty() && (words.folders.contains(&last(folder)) || is_lod(last(folder))) {
        folder = parent(folder);
    }
    let (mut stem, _) = split_kind(last(&normalized));
    if format!("{}/", parent(&normalized)).contains("/maps") {
        stem = stem.strip_prefix("pbr_").unwrap_or(stem);
    }
    let name = without_ending(stem, words);
    format!("{folder}/{}", if name.is_empty() { stem } else { name })
}

/// posixpath.basename
fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// posixpath.dirname: it keeps slashes at the end only when there is nothing else.
fn parent(path: &str) -> &str {
    let folder = &path[..path.rfind('/').map_or(0, |at| at + 1)];
    let shorter = folder.trim_end_matches('/');
    if shorter.is_empty() { folder } else { shorter }
}

/// posixpath.splitext of the last part, the kind without its dot: dots at the start of a
/// name begin none.
fn split_kind(path: &str) -> (&str, &str) {
    let name = path.len() - last(path).len();
    match path.rfind('.') {
        Some(at) if at > name && path[name..at].bytes().any(|byte| byte != b'.') => {
            (&path[..at], &path[at + 1..])
        }
        _ => (path, ""),
    }
}

/// `lod[_-]?\d` at the start of *text*: the digit and what follows.
fn lod(text: &str) -> Option<(u8, &str)> {
    let rest = text.strip_prefix("lod")?;
    let rest = rest.strip_prefix(['_', '-']).unwrap_or(rest);
    let digit = *rest.as_bytes().first().filter(|byte| byte.is_ascii_digit())?;
    Some((digit - b'0', &rest[1..]))
}

fn is_lod(folder: &str) -> bool {
    matches!(lod(folder), Some((_, "")))
}

/// *stem* without the longest of what `_GROUP_SUFFIX_RE` matches at its end: a LOD, a word
/// for the kind of picture, a number and again a LOD, each if it is there.
fn without_ending<'a>(stem: &'a str, words: &Words) -> &'a str {
    stem.char_indices()
        .filter(|(_, letter)| matches!(letter, '_' | '-'))
        .find(|&(at, _)| is_ending(&stem[at..], 0, words))
        .map_or(stem, |(at, _)| &stem[..at])
}

fn is_ending(text: &str, step: u8, words: &Words) -> bool {
    if step == 4 {
        return text.is_empty();
    }
    let behind = text.strip_prefix(['_', '-']);
    let taken = behind.is_some_and(|rest| match step {
        0 | 3 => lod(rest).is_some_and(|(_, rest)| is_ending(rest, step + 1, words)),
        1 => words
            .endings
            .iter()
            .filter_map(|word| rest.strip_prefix(word))
            .any(|rest| is_ending(rest, step + 1, words)),
        _ => rest
            .strip_prefix(|letter: char| letter.is_ascii_digit())
            .is_some_and(|rest| is_ending(rest, step + 1, words)),
    });
    taken || is_ending(text, step + 1, words)
}

/// What orders the files of one asset.
fn rank(path: &str, words: &Words) -> (Reverse<usize>, bool, u8, String) {
    let (stem, kind) = split_kind(path);
    let stem = last(stem);
    let place = words.kinds.iter().rev().position(|&one| one == kind).map_or(0, |at| at + 1);
    let number = stem.match_indices("lod").find_map(|(at, _)| lod(&stem[at..]));
    (
        Reverse(place),
        stem.contains("cutout"),
        number.map_or(0, |(digit, _)| digit),
        path.to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Words<'static> {
        Words {
            folders: vec!["rdm", "maps"],
            endings: vec!["cutout", "diff"],
            kinds: vec!["cfg", "rdm"],
        }
    }

    #[test]
    fn the_parts_of_an_asset_share_its_key() {
        for path in [
            "data/a/x.cfg",
            "shared/a/x.cfg",
            "data/a/rdm/x_lod0.rdm",
            "data/a/maps/lod4/pbr_x_lod4_diff_0.dds",
            "data/a/maps/x-cutout_1_lod-2.dds",
        ] {
            assert_eq!(key(path, &words()), "data/a/x", "{path}");
        }
        assert_eq!(key("_lod1.rdm", &words()), "/_lod1");
        assert_eq!(key("a/.x", &words()), "a/.x");
    }

    #[test]
    fn the_leading_file_comes_first() {
        let paths = [
            "d/x/maps/x_diff_0.dds",
            "d/x/rdm/x_lod1.rdm",
            "d/x/rdm/x_lod0.rdm",
            "d/x/rdm/y.rdm",
            "d/x/x.cfg",
            "e/z.cfg",
        ];
        let found = groups(&paths, &words()).unwrap();
        assert_eq!(found.order, [4, 2, 3, 1, 0, 5]);
        assert_eq!(found.sizes, [5, 1]);
        assert!(groups(&["ä.cfg"], &words()).is_none());
    }
}
