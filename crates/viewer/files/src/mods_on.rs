//! Which of the installed mods the player has on, as their game reads it: only read, never written.
//!
//! Anno 1800 (`0x1400b7400`): a mod is on unless the `disabledIds` of the `activations.json` that
//! lies beside it name it (`0x1400aae40`). The game also has a list of its own in memory, which the
//! player changes in its menu; where that is kept is not known, so it is not read.
//!
//! Anno 117 (`0x14044cb50`): `profile.txt` in the player's documents names one of `profiles/`, and
//! that lists the mods; `#` before one switches it off. What is not in the list is on, unless
//! `EnableNewMods` has a `#` too. The mods that come with the game are on only when listed.
//!
//! In both the outermost mod decides for those in it.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::game::{Which, exe_of};
use crate::inside;
use crate::json::Json;
use crate::mods::{self, Mod};
use crate::program::Program;
use crate::quality;

static DOCUMENTS: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where the player's documents are. Without this nothing of theirs is read, and every mod is on.
pub fn documents_are(own: Option<PathBuf>) {
    *DOCUMENTS.lock().unwrap_or_else(PoisonError::into_inner) = own;
}

fn documents() -> Option<PathBuf> {
    DOCUMENTS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// An installed mod, and why the game leaves it out. None: it is on.
pub struct Installed {
    pub own: Mod,
    pub off: Option<String>,
}

/// The text to which the instruction with these bytes leads; its last four are the way there.
fn text(program: &Program, at: u64, code: &str) -> Result<String, String> {
    let found = program.located(at, code).and_then(|(at, code)| {
        let end = code.windows(3).position(|own| matches!(own, [0x48, 0x8d, 5 | 0x15 | 0x1d]))? + 7;
        let place = quality::target(at, &code, end)?;
        // Anno 117 has the names of files in wide letters, and the lines in them in plain ones.
        let is_wide = program.exactly::<2>(place)?[1] == 0;
        if is_wide { program.wide_text(place) } else { program.text(place) }
    });
    found.ok_or_else(|| format!("NOT FOUND: the text that {at:#x} of the game takes"))
}

/// The same where the instruction, the first of these, takes the place of the text from memory.
fn start(program: &Program, at: u64, code: &str) -> Result<String, String> {
    let found = program.located(at, code).and_then(|(at, code)| {
        let place = quality::target(at, &code, 7)?;
        program.text(u64::from_le_bytes(program.exactly(place)?))
    });
    found.ok_or_else(|| format!("NOT FOUND: the text that {at:#x} of the game takes"))
}

/// The folder of the player's mods below the documents.
fn theirs(which: Which, program: &Program) -> Option<PathBuf> {
    let below = quality::below_documents(which, program)?;
    Some(mods::place(&documents()?.join(below)))
}

/// The list of a profile of Anno 117 (`0x14040a990`).
#[derive(Debug, PartialEq)]
struct Listed {
    is_on: HashMap<String, bool>,
    takes_new: bool,
}

impl Listed {
    fn all() -> Self {
        Self { is_on: HashMap::new(), takes_new: true }
    }

    /// *new*: the line that stands for what is not listed. *title*: how the line with the name
    /// of the profile begins.
    fn read(text: &str, new: &str, title: &str) -> Self {
        let mut found = Self::all();
        for line in text.lines().map(str::trim) {
            let (is_on, own) = line.strip_prefix('#').map_or((true, line), |own| (false, own));
            let own = own.trim_start();
            // The character before a remark behind the name goes with it.
            let own = match own.find('#') {
                Some(at) => own[..at].char_indices().next_back().map_or("", |last| &own[..last.0]),
                None => own,
            }
            .trim_end();
            if own == new {
                found.takes_new = is_on;
            } else if !own.is_empty() && !own.starts_with(title) {
                found.is_on.insert(own.into(), is_on);
            }
        }
        found
    }

    /// Why the mod *id* is off. *is_shipped*: it came with the game.
    fn off(&self, id: &str, is_shipped: bool) -> Option<&'static str> {
        match self.is_on.get(id) {
            Some(true) => None,
            Some(false) => Some("switched off in the player's list"),
            None if is_shipped => {
                Some("comes with the game, and the player's list does not have it")
            }
            None if self.takes_new => None,
            None => Some("not in the player's list, which takes no new ones"),
        }
    }
}

/// What the player chose in Anno 117. None: they start it without any mods (`0x14040c470`).
fn listed(program: &Program, theirs: &Path) -> Result<Option<Listed>, String> {
    let file =
        text(program, 0x1_4040_a77b, "41 b8 0b 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8d 4c 24 38 e8")?;
    let folder =
        text(program, 0x1_4040_a863, "48 8d 05 ?? ?? ?? ?? 48 89 45 b7 48 c7 45 bf 08 00 00 00")?;
    let ending =
        text(program, 0x1_4040_a8b4, "48 8d 05 ?? ?? ?? ?? 48 89 45 b7 48 c7 45 bf 04 00 00 00")?;
    let new = text(program, 0x1_4040_afc5, "49 83 f8 0d 75 1c 48 8d 15 ?? ?? ?? ?? 49 8b cf e8")?;
    let active = start(program, 0x1_4040_c8b8, "4c 8b 05 ?? ?? ?? ?? 48 8b 0a 49 2b 08 75 18")?;
    let title =
        start(program, 0x1_4040_ad91, "48 8b 05 ?? ?? ?? ?? 48 8b 0a 48 2b 08 75 09 8b 4a 08")?;
    // `0x14040c4c0`: without that file every mod is on.
    let Ok(own) = std::fs::read(theirs.join(file)) else { return Ok(Some(Listed::all())) };
    let own = String::from_utf8_lossy(&own).into_owned();
    let name = own.lines().find_map(|own| own.strip_prefix(&*active)).map_or("", str::trim);
    if name.is_empty() {
        return Ok(None);
    }
    // The name of a profile is a name, and no way to another folder.
    let list = inside::within(theirs, theirs, &format!("{folder}/{name}{ending}"))?;
    let own = std::fs::read(list);
    // `0x14040c540`: so is it when the list itself is not there.
    Ok(Some(own.map_or_else(
        |_| Listed::all(),
        |own| Listed::read(&String::from_utf8_lossy(&own), &new, &title),
    )))
}

/// What the `activations.json` of Anno 1800 in this folder of mods switches off.
fn disabled(program: &Program, root: &Path) -> Result<Vec<String>, String> {
    let file = "48 8d 05 ?? ?? ?? ?? 48 89 44 24 30 48 c7 44 24 38 10 00 00 00";
    let file = text(program, 0x1_400a_ae83, file)?;
    let list = "80 7d b8 00 0f 84 ?? ?? ?? ?? 48 8d 1d ?? ?? ?? ?? 48 8b cb 0f 1f 00";
    let list = text(program, 0x1_400a_b1d9, list)?;
    let Ok(own) = std::fs::read(root.join(&file)) else { return Ok(Vec::new()) };
    let own = Json::read(&String::from_utf8_lossy(&own))
        .ok_or_else(|| format!("{}: it is damaged", root.join(&file).display()))?;
    Ok(match own.get(&list) {
        Some(Json::List(own)) => own.iter().filter_map(Json::text).map(String::from).collect(),
        _ => Vec::new(),
    })
}

/// The mods of one folder, each with why it is off; *off* tells it for a `ModID`.
fn of(root: &Path, off: impl Fn(&str) -> Option<String>) -> Result<Vec<Installed>, String> {
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut found: Vec<Installed> = Vec::new();
    for own in mods::players(root)? {
        // They come by path, so the outermost one is there before those in it.
        let around = found.iter().find(|around| own.folder.starts_with(&around.own.folder));
        let off = match around {
            Some(around) => around.off.clone(),
            None => off(&own.known_as()),
        };
        found.push(Installed { own, off });
    }
    Ok(found)
}

/// All mods that the game in *folder* finds, and what of the player's choice could not be read.
pub fn every(folder: &Path) -> Result<(Vec<Installed>, Vec<String>), String> {
    let which = crate::which::which(folder)
        .ok_or_else(|| format!("{}: neither Anno 117 nor Anno 1800", folder.display()))?;
    let program = Program::open(&exe_of(folder, which))?;
    let mut problems = Vec::new();
    let place = mods::place(folder);
    let theirs = theirs(which, &program);
    let mut found = Vec::new();
    match which {
        Which::Anno1800 => {
            for root in std::iter::once(&place).chain(&theirs) {
                let list = disabled(&program, root).unwrap_or_else(|why| {
                    problems.push(why);
                    Vec::new()
                });
                let off = "switched off in the player's list";
                found.extend(of(root, |id| list.iter().any(|own| own == id).then(|| off.into()))?);
            }
        }
        Which::Anno117 => {
            let list = theirs
                .as_ref()
                .map_or_else(|| Ok(Some(Listed::all())), |own| listed(&program, own));
            let list = list.unwrap_or_else(|why| {
                problems.push(why);
                Some(Listed::all())
            });
            let off = |id: &str, is_shipped| match &list {
                Some(list) => list.off(id, is_shipped).map(String::from),
                None => Some("the player starts the game without mods".into()),
            };
            let code = "41 b8 09 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8d 4d 97 e8";
            match text(&program, 0x1_4046_5735, code) {
                Ok(own) => found.extend(of(&folder.join(own), |id| off(id, true))?),
                Err(why) => problems.push(why),
            }
            for root in std::iter::once(&place).chain(&theirs) {
                found.extend(of(root, |id| off(id, false))?);
            }
        }
    }
    Ok((found, problems))
}

/// What to ask for (`mods::wants`) so that the game in *folder* is there as the player has it: the
/// outermost of the mods that are on.
pub fn on(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found: Vec<PathBuf> = Vec::new();
    for Installed { own, off } in every(folder)?.0 {
        if off.is_none() && !found.iter().any(|around| own.folder.starts_with(around)) {
            found.push(own.folder);
        }
    }
    Ok(found)
}

/// What the player set in the options of the mods, by `<ModID>.<option>` (`0x14040d410` of
/// Anno 117; Anno 1800 has no options): the first of the two files that is there.
pub(crate) fn options(folder: &Path, which: Which) -> Result<Vec<(String, String)>, String> {
    if which == Which::Anno1800 || documents().is_none() {
        return Ok(Vec::new());
    }
    let program = Program::open(&exe_of(folder, which))?;
    let Some(theirs) = theirs(which, &program) else {
        return Err("NOT FOUND: where the game keeps the options of the mods".into());
    };
    for (at, code) in [
        (0x1_4040_d856, "41 b8 14 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8d 4c 24 70 e8"),
        (0x1_4040_da6b, "41 b8 13 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8d 4d d0 e8"),
    ] {
        let file = theirs.join(text(&program, at, code)?);
        let Ok(own) = std::fs::read(&file) else { continue };
        return set(&String::from_utf8_lossy(&own))
            .ok_or_else(|| format!("{}: it is damaged", file.display()));
    }
    Ok(Vec::new())
}

fn set(text: &str) -> Option<Vec<(String, String)>> {
    let Json::Object(all) = Json::read(&mods::without_remarks(text))? else { return None };
    let mut found = Vec::new();
    for (id, own) in all {
        let Json::Object(own) = own else { continue };
        for (name, value) in own {
            let value = match value {
                Json::Text(own) => own,
                Json::Number(own) => own.to_string(),
                Json::Is(own) => own.to_string(),
                _ => continue,
            };
            found.push((format!("{id}.{name}"), value));
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_says_which_are_on() {
        let text = "## Disable a mod:\r\n## - `#`\r\nNew\r\nTitle Mine\r\n\r\na\r\n# b\r\n#c\r\nd # why\r\n b";
        let own = Listed::read(text, "New", "Title ");
        assert_eq!([own.off("a", true), own.off("d", false), own.off("x", false)], [None; 3]);
        assert!(own.off("b", false).is_none(), "the last line counts");
        assert!(own.off("c", false).is_some() && own.off("x", true).is_some());
        assert_eq!(own.is_on.len(), 4);
        assert!(Listed::read("#New\na", "New", "Title ").off("x", false).is_some());
    }

    #[test]
    fn options_go_by_the_mod() {
        let own = set("// mine\n{\"m\": {\"a\": true, \"b\": \"x\", \"c\": 2}, \"n\": 1}").unwrap();
        let own: Vec<(&str, &str)> = own.iter().map(|own| (&*own.0, &*own.1)).collect();
        assert_eq!(own, [("m.a", "true"), ("m.b", "x"), ("m.c", "2")]);
        assert!(set("[]").is_none());
    }

    #[test]
    #[ignore = "needs the games"]
    fn the_lists_of_a_player_are_followed() {
        let theirs = std::env::temp_dir().join(format!("anno_theirs_{}", std::process::id()));
        let lays = |name: &str, text: &str| {
            let path = theirs.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        for game in ["Anno 1800", "Anno 117 - Pax Romana"] {
            for id in ["a", "b", "b/in"] {
                let text = format!("{{\"ModID\": \"{}\"}}", id.replace('/', "_"));
                lays(&format!("{game}/mods/{id}/modinfo.json"), &text);
            }
        }
        lays("Anno 1800/mods/activations.json", "{\"disabledIds\": [\"b\", \"none\"]}");
        let place = "Anno 117 - Pax Romana/mods";
        lays(&format!("{place}/profile.txt"), "## ActiveProfile no\nActiveProfile mine");
        lays(&format!("{place}/profiles/mine.txt"), "#EnableNewMods\na\n# b\ninfinite-money-ubi");
        lays(&format!("{place}/active-options.jsonc"), "{\"a\": {\"x\": false}} // so");
        documents_are(Some(theirs.clone()));
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';').map(Path::new) {
            let which = crate::which::which(folder).unwrap();
            let (all, problems) = every(folder).unwrap();
            assert!(problems.is_empty(), "{problems:?}");
            let is_on =
                |id: &str| all.iter().find(|own| own.own.known_as() == id).unwrap().off.is_none();
            assert_eq!(["a", "b", "b_in"].map(is_on), [true, false, false]);
            let on: Vec<PathBuf> = on(folder).unwrap();
            let options = options(folder, which).unwrap();
            if which == Which::Anno117 {
                assert!(is_on("infinite-money-ubi") && !is_on("hot-reload-ubi"));
                assert_eq!(on.len(), 2, "no new ones: {on:?}");
                assert_eq!(options, [("a.x".to_string(), "false".to_string())]);
            } else {
                assert!(on.contains(&theirs.join("Anno 1800").join("mods").join("a")));
                assert!(options.is_empty());
            }
        }
        documents_are(None);
        std::fs::remove_dir_all(&theirs).unwrap();
    }

    #[test]
    #[ignore = "needs the games, ANNO_DOCUMENTS and what they wrote in ANNO_LOGS"]
    fn those_are_on_that_the_games_load() {
        let [games, logs, theirs] =
            ["ANNO_GAMES", "ANNO_LOGS", "ANNO_DOCUMENTS"].map(|own| std::env::var(own).unwrap());
        documents_are(Some(theirs.into()));
        for (folder, log) in games.split(';').zip(logs.split(';')) {
            let log = std::fs::read_to_string(log).unwrap();
            let (all, problems) = every(Path::new(folder)).unwrap();
            assert!(problems.is_empty(), "{problems:?}");
            let shipped =
                all.iter().filter(|own| own.own.folder.to_string_lossy().contains(".ubi"));
            assert_eq!(shipped.count(), if folder.contains("117") { 4 } else { 0 });
            assert!(all.iter().any(|own| own.off.is_none()));
            for own in all {
                let id = own.own.known_as();
                let is_loaded = [format!(", {id}) from "), format!(" {id}@")].iter().any(|own| {
                    log.lines().any(|line| line.contains("] Load ") && line.contains(own))
                });
                println!("{id}: {}", own.off.as_deref().unwrap_or("on"));
                assert_eq!(own.off.is_none(), is_loaded, "{id}");
            }
        }
        documents_are(None);
    }
}
