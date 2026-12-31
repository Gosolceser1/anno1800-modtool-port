//! What modders make: a folder that is laid over the files of the game by path.
//!
//! The mods come in the order of the game (`patch/order.rs`), and their lists of changes (`<ModOps>`)
//! are made in the game's own files (`patch/`). This is the half of the viewer's `mods.rs` that
//! finds the installed mods; the half that serves the viewer's own windows is left there.
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::disk::{self, sorted};
use crate::inside;
use crate::json::Json;

/// Where both games have the mods that the player installed, beside `maindata`.
const FOLDER: &str = "mods";
/// The part of a mod that lies over the files of the game.
const DATA: &str = "data";
/// What a mod says of itself; the ones that come with Anno 117 have the second, with remarks in it.
const ABOUT: [&str; 2] = ["modinfo.json", "modinfo.jsonc"];
/// The first element of a list of changes to a file of the game.
const CHANGES: &str = "<ModOps";
/// What stands for another file (Anno 1800).
const LINK: &str = ".lnk";

/// A file of a mod: its name in the game, and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct Mod {
    pub folder: PathBuf,
    /// `ModID`, `ModName` in English and `Version`, as far as it says them.
    pub id: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    /// All that its `modinfo.json` says.
    pub about: Option<Json>,
    /// What lies over the game, by name.
    pub files: Vec<Own>,
    /// The lists of changes: they are no files of their own.
    pub changes: Vec<Own>,
    /// Whether it lies as the games look for a mod: a folder of its own with a `data` or a
    /// `modinfo.json`, and no loose files.
    pub is_whole: bool,
    /// Where it was laid, when it does not say that itself: the path and what speaks for it.
    pub laid: Option<String>,
    /// What could not be read of it.
    pub problems: Vec<String>,
}

fn is_named(path: &Path, name: &str) -> bool {
    path.file_name()
        .is_some_and(|own| own.eq_ignore_ascii_case(name))
}

/// *text* without its remarks, which JSON does not know: `// ...` and `/* ... */`.
pub(crate) fn without_remarks(text: &str) -> String {
    let (mut found, mut rest) = (String::with_capacity(text.len()), text);
    let mut is_quoted = false;
    while let Some(letter) = rest.chars().next() {
        let remark = match rest {
            _ if is_quoted => None,
            own if own.starts_with("//") => Some(own.find('\n').unwrap_or(own.len())),
            own if own.starts_with("/*") => Some(own.find("*/").map_or(own.len(), |at| at + 2)),
            _ => None,
        };
        let mut takes = letter.len_utf8();
        if let Some(size) = remark {
            rest = &rest[size..];
            continue;
        }
        if is_quoted && letter == '\\' {
            takes += rest[takes..].chars().next().map_or(0, char::len_utf8);
        } else if letter == '"' {
            is_quoted = !is_quoted;
        }
        found.push_str(&rest[..takes]);
        rest = &rest[takes..];
    }
    found
}

/// The links of the *mods* of Anno 1800: `x.dds.lnk` is a text with the name of another file, and
/// whoever asks for `x.dds` gets that one (`0x1400a3ac0`). They are told, and not followed: whether
/// a file of a stranger may stand for another one is the user's to say.
pub fn links(mods: &[Mod]) -> Vec<String> {
    let all = mods
        .iter()
        .flat_map(|own| own.files.iter().map(move |file| (own, &file.name)));
    let all = all.filter(|own| own.1.ends_with(LINK));
    all.map(|(own, name)| {
        format!(
            "{}: {name}: stands for another file, not followed",
            own.title()
        )
    })
    .collect()
}

/// Whether *path*, which lies in the folder *root*, is a link that is not followed, and why: it
/// leads out, or to a folder, which could be the one around it.
fn unfollowed(root: &Path, path: &Path) -> Option<String> {
    if !inside::is_link(path) {
        return None;
    }
    let name = path.strip_prefix(root).unwrap_or(path).display();
    if !inside::is_real(root, path) {
        return Some(format!("{}: {name}: a link leads out", inside::REFUSED));
    }
    path.is_dir()
        .then(|| format!("{name}: a link to a folder is not followed"))
}

/// What a folder is called; a .zip without its ending, which is the folder that was packed.
pub(crate) fn called(folder: &Path) -> String {
    let own = if disk::is_zip(folder) {
        folder.file_stem()
    } else {
        folder.file_name()
    };
    own.unwrap_or_default().to_string_lossy().into_owned()
}

impl Mod {
    fn says(&mut self, file: &Path) {
        if let Some(why) = unfollowed(&self.folder, file) {
            return self.problems.push(why);
        }
        let text = disk::read(file).map(|own| String::from_utf8_lossy(&own).into_owned());
        let about = text.and_then(|text| {
            Json::read(&without_remarks(&text)).ok_or_else(|| "it is damaged".into())
        });
        match about {
            Ok(own) => {
                let text = |path: &[&str]| own.at(path).and_then(Json::text).map(String::from);
                self.id = text(&["ModID"]);
                self.name = text(&["ModName", "English"]);
                self.version = text(&["Version"]);
                self.about = Some(own);
            }
            Err(why) => self.problems.push(format!("{}: {why}", file.display())),
        }
    }

    /// Everything in *folder*, which is *name* in the game.
    fn lays(&mut self, folder: &Path, name: &str) {
        let all = sorted(folder).unwrap_or_else(|why| {
            self.problems.push(why);
            Vec::new()
        });
        for path in all {
            if let Some(why) = unfollowed(&self.folder, &path) {
                self.problems.push(why);
                continue;
            }
            let Some(last) = path.file_name().and_then(OsStr::to_str) else {
                self.problems
                    .push(format!("{}: no name for the game", path.display()));
                continue;
            };
            let name = format!("{name}/{last}").to_lowercase();
            if disk::is_dir(&path) {
                self.lays(&path, &name);
                continue;
            }
            let is_list = name.ends_with(".xml")
                && disk::read(&path)
                    .is_ok_and(|own| String::from_utf8_lossy(&own).contains(CHANGES));
            if is_list {
                self.changes.push(Own { name, path });
            } else if name.ends_with(".xml") {
                // Both games take an .xml for a list whatever stands in it, and never lay it over
                // their own: 0x1400a85a0 of Anno 1800, 0x140402d7a of Anno 117.
                self.problems
                    .push(format!("{name}: an .xml, but no list of changes"));
            } else {
                self.files.push(Own { name, path });
            }
        }
    }

    /// What it is called: its name, else that of its folder.
    pub fn title(&self) -> String {
        let folder = || called(&self.folder);
        self.name
            .clone()
            .filter(|own| !own.is_empty())
            .unwrap_or_else(folder)
    }

    /// By what the lists of the player name it: its `ModID`, else its folder (Anno 1800,
    /// `0x1400b7cfb`).
    pub fn known_as(&self) -> String {
        self.id
            .clone()
            .filter(|own| !own.is_empty())
            .unwrap_or_else(|| called(&self.folder))
    }

    /// The mods that it says it cannot do without, by their `ModID`: `ModDependencies` in Anno 1800,
    /// `Dependencies/Require` in Anno 117.
    pub fn needs(&self) -> impl Iterator<Item = &str> {
        let paths: [&[&str]; 2] = [&["ModDependencies"], &["Dependencies", "Require"]];
        let all = paths
            .into_iter()
            .filter_map(|own| self.about.as_ref()?.at(own));
        all.flat_map(|own| {
            if let Json::List(own) = own {
                &own[..]
            } else {
                &[]
            }
        })
        .filter_map(Json::text)
    }
}

/// The mods in the player's own *folder* of mods, by path. A link in it is the player's doing, and
/// followed; one in a mod is not (`unfollowed`).
pub fn players(folder: &Path) -> Result<Vec<Mod>, String> {
    let mut refused = Vec::new();
    let mut found = Vec::new();
    for own in sorted(folder)?
        .iter()
        .filter(|own| disk::is_dir(own) && !is_off(own))
    {
        found.extend(inside(own, own, &mut refused)?);
        if let Some(own) = found.last_mut() {
            own.problems.append(&mut refused);
        }
    }
    Ok(found)
}

/// The player switches a mod off with a sign before its name: 0x1400a57fa of Anno 1800,
/// 0x140405d09 of Anno 117.
fn is_off(own: &Path) -> bool {
    own.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .starts_with(['-', '.'])
}

/// The mods in *folder*, itself or below it, by path: each folder that says of itself that it is one,
/// or that has a `data`. One can hold others. Nothing is looked at that is not in *root*; the links
/// that were met are told in *refused*.
fn inside(folder: &Path, root: &Path, refused: &mut Vec<String>) -> Result<Vec<Mod>, String> {
    let mut all = sorted(folder)?;
    all.retain(|own| match unfollowed(root, own) {
        Some(why) => {
            refused.push(why);
            false
        }
        None => true,
    });
    let about = ABOUT
        .iter()
        .find_map(|name| all.iter().find(|own| is_named(own, name)));
    let data = all
        .iter()
        .find(|own| is_named(own, DATA) && disk::is_dir(own));
    let mut found = Vec::new();
    if about.is_some() || data.is_some() {
        let mut own = Mod {
            folder: folder.into(),
            is_whole: true,
            ..Mod::default()
        };
        about.into_iter().for_each(|file| own.says(file));
        data.into_iter().for_each(|data| own.lays(data, DATA));
        found.push(own);
    }
    let is_around = found.is_empty();
    for below in all
        .iter()
        .filter(|own| disk::is_dir(own) && Some(*own) != data)
    {
        if !(is_around && is_off(below)) {
            found.extend(inside(below, root, refused)?);
        }
    }
    Ok(found)
}

/// Where the player's mods lie in the game in *folder*.
pub fn place(folder: &Path) -> PathBuf {
    folder.join(FOLDER)
}

/// The mods that the player installed in the game in *folder*. None there: the list is empty.
pub fn installed(folder: &Path) -> Result<Vec<Mod>, String> {
    let own = place(folder);
    if disk::is_dir(&own) {
        players(&own)
    } else {
        Ok(Vec::new())
    }
}
