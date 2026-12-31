//! In which order the games lay mods over each other: Anno 1800 `0x140172160`, Anno 117
//! `0x140729c70`, each read in its own exe.
//!
//! First those that do not ask to come last (`*`), by the names of their folders in Anno 1800 and
//! by their titles in Anno 117 (`[Category] Name`), then the others,
//! by their `ModID`. Each of the two goes through twice: those that want others before them, each
//! behind what it wants, if that is there, and then all that are left (`0x1401714bc` of Anno 1800
//! leaves out in the first round what wants nothing).
use crate::game::Which;
use crate::json::Json;
use crate::mods::{Mod, called};

const LAST: &str = "*";

/// The mods that *own* wants before it: `LoadAfterIds` in Anno 1800, `Dependencies/LoadAfter` in
/// Anno 117.
fn after(which: Which, own: &Mod) -> Vec<&str> {
    let path: &[&str] = match which {
        Which::Anno1800 => &["LoadAfterIds"],
        Which::Anno117 => &["Dependencies", "LoadAfter"],
    };
    said(own, path)
}

/// The texts of the list at *path* in what a mod says of itself.
fn said<'a>(own: &'a Mod, path: &[&str]) -> Vec<&'a str> {
    match own.about.as_ref().and_then(|own| own.at(path)) {
        Some(Json::List(own)) => own.iter().filter_map(Json::text).collect(),
        _ => Vec::new(),
    }
}

fn version(own: &Mod) -> Vec<u32> {
    let text = own.version.as_deref().unwrap_or_default();
    text.split('.')
        .take(3)
        .map(|own| own.trim().parse().unwrap_or(0))
        .collect()
}

/// What the games sort a mod by: Anno 117 writes `[Category] Name`, both in English, over the name
/// of the folder where the mod has such a name (`0x14044d303`, from the text `[{}] {}`).
fn key(which: Which, own: &Mod) -> String {
    let title = || {
        let text = |name: &str| {
            own.about
                .as_ref()?
                .at(&[name, "English"])
                .and_then(Json::text)
        };
        let name = text("ModName").filter(|own| !own.is_empty())?;
        Some(format!("[{}] {name}", text("Category").unwrap_or_default()))
    };
    let title = if which == Which::Anno117 {
        title()
    } else {
        None
    };
    title.unwrap_or_else(|| called(&own.folder))
}

/// The mods that *own* stands in for: `DeprecateIds` in Anno 1800, `Dependencies/Deprecate` in
/// Anno 117.
fn replaced(which: Which, own: &Mod) -> Vec<&str> {
    let path: &[&str] = match which {
        Which::Anno1800 => &["DeprecateIds"],
        Which::Anno117 => &["Dependencies", "Deprecate"],
    };
    said(own, path)
}

/// The *mods* in the order in which the game lays them, and what it leaves out: of two with the
/// same `ModID` the lower version, and each that another one says it stands in for
/// (`0x140172900` of Anno 1800, `0x14072a2a0` of Anno 117). In Anno 1800 one without a `ModID` has
/// the name of its folder for it (`0x1400b7cfb`); in Anno 117, which would not load it, and for
/// loose files it was asked for here and comes on top, in the order in which it was named.
pub(crate) fn ordered(which: Which, mut mods: Vec<Mod>) -> (Vec<Mod>, Vec<String>) {
    for own in &mut mods {
        let is_none = own.id.as_ref().is_none_or(String::is_empty);
        if is_none {
            own.id = (own.is_whole && which == Which::Anno1800).then(|| called(&own.folder));
        }
    }
    let (named, others): (Vec<Mod>, Vec<Mod>) = mods.into_iter().partition(|own| own.id.is_some());
    let mut problems = Vec::new();
    let mut mods: Vec<Mod> = Vec::with_capacity(named.len());
    for own in named {
        let Some(at) = mods.iter().position(|known| known.id == own.id) else {
            mods.push(own);
            continue;
        };
        let is_same = version(&mods[at]) == version(&own);
        let less = if version(&mods[at]) < version(&own) {
            std::mem::replace(&mut mods[at], own)
        } else {
            own
        };
        let version = less.version.as_deref().unwrap_or("without a version");
        let other = if is_same { "the same" } else { "a newer one" };
        problems.push(format!(
            "{} {version}: left out, {other} is there",
            less.title()
        ));
    }
    let by: Vec<(String, String)> = mods
        .iter()
        .flat_map(|own| {
            replaced(which, own)
                .into_iter()
                .map(|id| (id.into(), own.title()))
        })
        .collect();
    mods.retain(|own| {
        let other = by.iter().find(|by| own.id.as_ref() == Some(&by.0));
        problems.extend(other.map(|by| format!("{}: left out, {} replaces it", own.title(), by.1)));
        other.is_none()
    });
    mods.sort_by(|one, other| one.id.cmp(&other.id));
    let is_last: Vec<bool> = mods
        .iter()
        .map(|own| after(which, own).contains(&LAST))
        .collect();
    let mut first: Vec<usize> = (0..mods.len()).filter(|own| !is_last[*own]).collect();
    first.sort_by_key(|own| key(which, &mods[*own]));
    let last = (0..mods.len()).filter(|own| is_last[*own]);
    let mut found = Vec::with_capacity(mods.len());
    for all in [first, last.collect()] {
        let (wanting, others): (Vec<usize>, Vec<usize>) = all
            .into_iter()
            .partition(|own| !after(which, &mods[*own]).is_empty());
        for own in wanting.into_iter().chain(others) {
            comes(
                which,
                &mods,
                &is_last,
                own,
                &mut vec![false; mods.len()],
                &mut found,
            );
        }
    }
    let mut mods: Vec<Option<Mod>> = mods.into_iter().map(Some).collect();
    let mut all: Vec<Mod> = found
        .into_iter()
        .filter_map(|own| mods[own].take())
        .collect();
    all.extend(others);
    (all, problems)
}

/// Put *own* behind those that it wants before it. *is_open*: those that wait for this already.
fn comes(
    which: Which,
    mods: &[Mod],
    is_last: &[bool],
    own: usize,
    is_open: &mut Vec<bool>,
    found: &mut Vec<usize>,
) {
    if found.contains(&own) || std::mem::replace(&mut is_open[own], true) {
        return;
    }
    for id in after(which, &mods[own]) {
        let before = mods.iter().position(|own| own.id.as_deref() == Some(id));
        if let Some(before) = before.filter(|before| is_last[*before] == is_last[own]) {
            comes(which, mods, is_last, before, is_open, found);
        }
    }
    found.push(own);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(folder: &str, id: &str, version: &str, after: &str) -> Mod {
        let about = format!(
            "{{\"LoadAfterIds\": [{after}], \"Dependencies\": {{\"LoadAfter\": [{after}]}}}}"
        );
        Mod {
            folder: folder.into(),
            id: (!id.is_empty()).then(|| id.into()),
            version: Some(version.into()),
            about: Json::read(&about),
            ..Mod::default()
        }
    }

    #[test]
    fn anno_117_goes_by_the_titles() {
        let mut mods = vec![
            one("a", "1", "1", ""),
            one("b", "2", "1", ""),
            one("c", "3", "1", ""),
        ];
        for (own, says) in mods.iter_mut().zip([("UI", "A"), ("Map", "Z"), ("", "")]) {
            own.about = Json::read(&format!(
                "{{\"Category\": {{\"English\": \"{}\"}}, \"ModName\": {{\"English\": \"{}\"}}}}",
                says.0, says.1
            ));
        }
        for (which, wanted) in [
            (Which::Anno1800, ["1", "2", "3"]),
            (Which::Anno117, ["2", "1", "3"]),
        ] {
            let (all, _) = ordered(which, mods.clone());
            let ids: Vec<&str> = all.iter().filter_map(|own| own.id.as_deref()).collect();
            assert_eq!(ids, wanted);
        }
    }

    /// `ANNO_LOGS`: the `mod-loader.log` of each game in `ANNO_GAMES`, as the game wrote it with
    /// the same mods.
    #[test]
    #[ignore = "needs the games with mods, and what they wrote"]
    fn the_order_is_what_the_games_wrote() {
        let [games, logs] = ["ANNO_GAMES", "ANNO_LOGS"].map(|own| std::env::var(own).unwrap());
        for (folder, log) in games.split(';').zip(logs.split(';')) {
            let which = if folder.contains("1800") {
                Which::Anno1800
            } else {
                Which::Anno117
            };
            let log = std::fs::read_to_string(log).unwrap();
            let mods = crate::mods::installed(std::path::Path::new(folder)).unwrap();
            let (mods, problems) = ordered(which, mods);
            let ours: Vec<&str> = mods.iter().filter_map(|own| own.id.as_deref()).collect();
            // `] Load Name (1.0, ModID) from mods` of Anno 1800, `] Load "Name" ModID@1.0 (from "`
            // of Anno 117.
            let id = |line: &str| {
                let own = line.split_once("] Load ")?.1;
                let id = match which {
                    Which::Anno1800 => own.rsplit_once(") from ")?.0.rsplit_once(", ")?.1,
                    Which::Anno117 => own.rsplit_once(" (from \"")?.0.rsplit_once(' ')?.1,
                };
                id.split('@').next().map(String::from)
            };
            let games: Vec<String> = log
                .lines()
                .filter_map(id)
                .filter(|own| ours.contains(&own.as_str()))
                .collect();
            println!(
                "{which:?}: {} of {} mods are in the log, {problems:?}",
                games.len(),
                ours.len()
            );
            let ours: Vec<&str> = ours
                .into_iter()
                .filter(|own| games.iter().any(|id| id == own))
                .collect();
            assert!(games.len() > 3);
            assert_eq!(games, ours);
        }
    }

    #[test]
    fn some_stand_in_for_others_and_a_folder_can_be_the_number() {
        for which in [Which::Anno1800, Which::Anno117] {
            let mut new = one("new", "n", "1", "");
            new.about = Json::read(
                "{\"DeprecateIds\": [\"o\", \"gone\"], \"Dependencies\": {\"Deprecate\": [\"o\"]}}",
            );
            let mut bare = one("b.x", "", "1", "");
            bare.is_whole = true;
            let mods = vec![bare, one("loose", "", "1", ""), one("a", "o", "9", ""), new];
            let (all, problems) = ordered(which, mods);
            let ids: Vec<&str> = all
                .iter()
                .map(|own| own.id.as_deref().unwrap_or_default())
                .collect();
            match which {
                Which::Anno1800 => assert_eq!(ids, ["b.x", "n", ""]),
                Which::Anno117 => assert_eq!(ids, ["n", "", ""]),
            }
            assert_eq!(problems, ["a: left out, new replaces it"]);
        }
    }

    #[test]
    fn mods_come_as_the_games_lay_them() {
        for which in [Which::Anno1800, Which::Anno117] {
            let mods = vec![
                one("mine", "", "1", ""),
                one("[B] b", "z", "1", ""),
                one("c", "a", "1.2", "\"m\", \"not there\""),
                one("a", "y", "1", "\"*\""),
                one("d", "m", "1", "\"a\""),
                one("e", "x", "1", "\"*\", \"y\""),
                one("old", "a", "1.1.9", ""),
            ];
            let (all, problems) = ordered(which, mods);
            let names: Vec<&str> = all.iter().filter_map(|own| own.folder.to_str()).collect();
            assert_eq!(names, ["d", "c", "[B] b", "a", "e", "mine"]);
            assert_eq!(problems.len(), 1);
        }
    }
}
