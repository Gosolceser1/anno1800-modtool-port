//! What modders make: a folder that is laid over the files of the game by path, as one more archive
//! behind the last. Off unless somebody asks for it (`wants`).
//!
//! The mods come in the order of the game (`patch/order.rs`), and their lists of changes (`<ModOps>`)
//! are made in the game's own files (`patch/`). What is not done, and what was found in the mods
//! themselves: docs/shared/fixes/assets-and-packages.md, "The mods that are installed here".
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::archive::{Archive, Entry, Loose};
use crate::cfg::{Node, resolved};
use crate::disk::{self, sorted};
use crate::game::Game;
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
/// Files that name others.
const TEXTS: [&str; 2] = ["cfg", "prp"];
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

type Wanted = Vec<(PathBuf, Vec<PathBuf>)>;
static WANTED: Mutex<Wanted> = Mutex::new(Vec::new());

/// From the next opening on, `Game::shared` and `Game::anew` give the game in *folder* with these
/// *mods* over it, in the game's own order: folders, or single .cfg files. None: the game as it is.
pub fn wants(folder: &Path, mods: Vec<PathBuf>) {
    let mut all = WANTED.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|own| own.0 != folder);
    all.push((folder.into(), mods));
}

pub fn wanted(folder: &Path) -> Vec<PathBuf> {
    let all = WANTED.lock().unwrap_or_else(PoisonError::into_inner);
    all.iter().find(|own| own.0 == folder).map_or_else(Vec::new, |own| own.1.clone())
}

fn is_named(path: &Path, name: &str) -> bool {
    path.file_name().is_some_and(|own| own.eq_ignore_ascii_case(name))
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
pub(crate) fn links(mods: &[Mod]) -> Vec<String> {
    let all = mods.iter().flat_map(|own| own.files.iter().map(move |file| (own, &file.name)));
    let all = all.filter(|own| own.1.ends_with(LINK));
    all.map(|(own, name)| format!("{}: {name}: stands for another file, not followed", own.title()))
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
    path.is_dir().then(|| format!("{name}: a link to a folder is not followed"))
}

/// What a folder is called; a .zip without its ending, which is the folder that was packed.
pub(crate) fn called(folder: &Path) -> String {
    let own = if disk::is_zip(folder) { folder.file_stem() } else { folder.file_name() };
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
                self.problems.push(format!("{}: no name for the game", path.display()));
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
                self.problems.push(format!("{name}: an .xml, but no list of changes"));
            } else {
                self.files.push(Own { name, path });
            }
        }
    }

    /// What it is called: its name, else that of its folder.
    pub fn title(&self) -> String {
        let folder = || called(&self.folder);
        self.name.clone().filter(|own| !own.is_empty()).unwrap_or_else(folder)
    }

    /// By what the lists of the player name it: its `ModID`, else its folder (Anno 1800,
    /// `0x1400b7cfb`).
    pub fn known_as(&self) -> String {
        self.id.clone().filter(|own| !own.is_empty()).unwrap_or_else(|| called(&self.folder))
    }

    /// The mods that it says it cannot do without, by their `ModID`: `ModDependencies` in Anno 1800,
    /// `Dependencies/Require` in Anno 117.
    pub fn needs(&self) -> impl Iterator<Item = &str> {
        let paths: [&[&str]; 2] = [&["ModDependencies"], &["Dependencies", "Require"]];
        let all = paths.into_iter().filter_map(|own| self.about.as_ref()?.at(own));
        all.flat_map(|own| if let Json::List(own) = own { &own[..] } else { &[] })
            .filter_map(Json::text)
    }

    /// As one more archive of the game, which is what the rest of the program knows.
    pub(crate) fn archive(&self) -> Archive {
        let one = |(at, own): (usize, &Own)| {
            let (size, time) = disk::about(&own.path).unwrap_or_default();
            Entry::loose(own.name.clone(), at, size, time)
        };
        Archive {
            name: format!("mod: {}", self.title()),
            path: self.folder.clone(),
            entries: self.files.iter().enumerate().map(one).collect(),
            loose: self.files.iter().map(|own| Loose::File(own.path.clone())).collect(),
        }
    }
}

/// The mods in the player's own *folder* of mods, by path. A link in it is the player's doing, and
/// followed; one in a mod is not (`unfollowed`).
pub fn players(folder: &Path) -> Result<Vec<Mod>, String> {
    let mut refused = Vec::new();
    let mut found = Vec::new();
    for own in sorted(folder)?.iter().filter(|own| disk::is_dir(own) && !is_off(own)) {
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
    own.file_name().unwrap_or_default().to_string_lossy().starts_with(['-', '.'])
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
    let about = ABOUT.iter().find_map(|name| all.iter().find(|own| is_named(own, name)));
    let data = all.iter().find(|own| is_named(own, DATA) && disk::is_dir(own));
    let mut found = Vec::new();
    if about.is_some() || data.is_some() {
        let mut own = Mod { folder: folder.into(), is_whole: true, ..Mod::default() };
        about.into_iter().for_each(|file| own.says(file));
        data.into_iter().for_each(|data| own.lays(data, DATA));
        found.push(own);
    }
    let is_around = found.is_empty();
    for below in all.iter().filter(|own| disk::is_dir(own) && Some(*own) != data) {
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
    if disk::is_dir(&own) { players(&own) } else { Ok(Vec::new()) }
}

/// The nearest folder `data` around a *file*, and what the file is called in the game when that is the
/// one of a mod. Any folder of the disk can be called so: `loose` says when this counts.
fn holder(file: &Path) -> Option<(&Path, String)> {
    let data = file.ancestors().skip(1).find(|own| is_named(own, DATA))?;
    let rest = file.strip_prefix(data).ok()?.to_str()?;
    Some((data, format!("{DATA}/{rest}").replace('\\', "/").to_lowercase()))
}

/// What to ask for (`wants`) so that a *file* on the disk is there, and what it is called then: with
/// its mod where one says of itself that it is one, else as `loose` finds it.
///
/// A folder or a .zip opens as the first whole object in it (`wholes`).
pub fn opened(file: &Path) -> Result<(PathBuf, String), String> {
    if disk::is_dir(file) {
        let first = wholes(&read(&[file.into()])?).into_iter().next();
        let first = first.ok_or_else(|| format!("{}: there is no .cfg in it", file.display()))?;
        return Ok((file.into(), first));
    }
    let known = holder(file).and_then(|(data, name)| Some((data.parent()?, name)));
    // Whether a link is a file is not asked: that alone would go where it leads.
    let is_there = |own: &Path| !inside::is_link(own) && disk::is_file(own);
    let says = |own: &Path| ABOUT.iter().any(|about| is_there(&own.join(about)));
    if let Some((folder, name)) = known.filter(|own| says(own.0)) {
        return Ok((folder.into(), name));
    }
    let own = loose(file)?;
    let found = own.files.iter().find(|own| own.path == file);
    let name = found.ok_or_else(|| format!("{}: not found", file.display()))?.name.clone();
    Ok((file.into(), name))
}

/// Whether *file* is what *stem* stands for: itself, a level of it (`_lod1`), or a size of the
/// picture (`_0`).
pub(crate) fn is_of(file: &str, stem: &str) -> bool {
    let own = file.rsplit_once('.').map_or(file, |own| own.0);
    let Some(rest) = own.strip_prefix(stem) else { return false };
    let level = rest.strip_prefix("_lod").or_else(|| rest.strip_prefix('_'));
    let is_number = |own: &str| !own.is_empty() && own.bytes().all(|own| own.is_ascii_digit());
    rest.is_empty() || level.is_some_and(is_number)
}

/// What the elements of *text* say that looks like the path of a file.
pub(crate) fn named(text: &str) -> impl Iterator<Item = &str> {
    let says = text.split('<').filter_map(|own| own.split_once('>')).map(|own| own.1.trim());
    says.filter(|own| own.contains(['/', '\\']) && own.contains('.'))
}

/// A single .cfg, whose folder is *at* in the game, with what lies beside it of the files that it
/// names: in its folder, or in a folder there that is called as in the path (`maps`, `rdm`). Nothing
/// else is looked at, as it can lie among anything, and nothing out of that folder. This is no rule
/// of a game, which knows no such files.
fn beside(file: &Path, at: &str) -> Result<Mod, String> {
    let folder = file.parent().ok_or_else(|| format!("{}: in no folder", file.display()))?;
    let mut own = Mod { folder: folder.into(), name: Some(alone_title(file)), ..Mod::default() };
    let mut lists: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    let mut looks = vec![format!("{at}/{}", alone_title(file)).to_lowercase()];
    let mut known: HashSet<String> = looks.iter().cloned().collect();
    let mut taken = HashSet::new();
    while let Some(name) = looks.pop() {
        let Some((to, last)) = name.rsplit_once('/') else { continue };
        let stem = last.rsplit_once('.').map_or(last, |own| own.0);
        // `maps/x.psd` before `x.psd`: the nearest to what is written.
        let mut below: Vec<PathBuf> = vec![folder.into()];
        let parts: Vec<&str> = to.split('/').collect();
        for at in 0..parts.len() {
            match inside::within(folder, folder, &parts[at..].join("/")) {
                Ok(own) => below.push(own),
                Err(why) if own.problems.contains(&why) => {}
                Err(why) => own.problems.push(why),
            }
        }
        for place in below.into_iter().rev() {
            let all = lists.entry(place).or_insert_with_key(|own| sorted(own).unwrap_or_default());
            let mut has_it = false;
            // A link is judged further down, before anything goes where it leads.
            for path in all.iter().filter(|own| inside::is_link(own) || disk::is_file(own)) {
                let Some(last) = path.file_name().and_then(OsStr::to_str) else { continue };
                let last = last.to_lowercase();
                if !is_of(&last, stem) {
                    continue;
                }
                if let Some(why) = unfollowed(folder, path) {
                    own.problems.push(why);
                    continue;
                }
                has_it = true;
                let called = format!("{to}/{last}");
                if !taken.insert(called.clone()) {
                    continue;
                }
                let is_text = TEXTS.iter().any(|own| last.ends_with(&format!(".{own}")));
                if let Some(bytes) = is_text.then(|| disk::read(path).ok()).flatten() {
                    let text = String::from_utf8_lossy(&bytes);
                    for path in named(&text) {
                        // A path of the studio's own drives counts from its `data`, as in the game.
                        let is_far = path.starts_with("//") || path.starts_with(r"\\");
                        let far = is_far.then(|| inside::refuses(path));
                        let path = resolved(&called, path);
                        if !known.insert(path.clone()) {
                            continue;
                        }
                        match far.flatten().or_else(|| inside::refuses(&path)) {
                            Some(why) => own.problems.push(why),
                            None => looks.push(path),
                        }
                    }
                }
                own.files.push(Own { name: called, path: path.clone() });
            }
            if has_it {
                break;
            }
        }
    }
    Ok(own)
}

/// The .cfg and .prp files in *folder* and, when *is_deep*, below it: the nearest first.
fn texts_in(folder: &Path, is_deep: bool) -> Vec<PathBuf> {
    let (mut found, mut below) = (Vec::new(), vec![folder.to_owned()]);
    while !below.is_empty() {
        let all = below.iter().flat_map(|own| sorted(own).unwrap_or_default());
        let all: Vec<PathBuf> = all.filter(|own| unfollowed(folder, own).is_none()).collect();
        let (folders, files): (Vec<_>, Vec<_>) = all.into_iter().partition(|own| disk::is_dir(own));
        found.extend(files.into_iter().filter(|own| TEXTS.iter().any(|end| ends(own, end))));
        below = if is_deep { folders } else { Vec::new() };
    }
    found
}

fn ends(path: &Path, ending: &str) -> bool {
    path.extension().is_some_and(|own| own.eq_ignore_ascii_case(ending))
}

/// Where a folder without a `data` belongs, by what *texts* in it name: such a path has the name of
/// one of the folders *around* them, and what follows it there is on the disk. The most such files
/// decide, and of folders in each other the outer one. The folder, its path in the game, and how
/// many files speak for it. None: nothing does. Err: two paths have as many.
fn belongs(
    texts: &[PathBuf],
    around: &[&Path],
) -> Result<Option<(PathBuf, String, usize)>, String> {
    let mut lists: HashMap<PathBuf, Vec<String>> = HashMap::new();
    let mut votes: HashMap<(usize, String), usize> = HashMap::new();
    let mut known = HashSet::new();
    let names: Vec<String> = around.iter().map(|own| called(own)).collect();
    for file in texts {
        let bytes = disk::read(file).map_err(|why| format!("{}: {why}", file.display()))?;
        for path in named(&String::from_utf8_lossy(&bytes)).map(|own| resolved("", own)) {
            if !path.starts_with("data/") || !known.insert(path.clone()) {
                continue;
            }
            let parts: Vec<&str> = path.split('/').collect();
            for (at, place) in around.iter().enumerate() {
                for cut in
                    (0..parts.len() - 1).filter(|&cut| names[at].eq_ignore_ascii_case(parts[cut]))
                {
                    let rest = &parts[cut + 1..];
                    let to = rest[..rest.len() - 1].join("/");
                    let Ok(folder) = inside::within(place, place, &to) else { continue };
                    let all = lists.entry(folder).or_insert_with_key(|own| {
                        let all = sorted(own).unwrap_or_default();
                        all.iter().map(|own| alone_title(own).to_lowercase()).collect()
                    });
                    let last = rest[rest.len() - 1];
                    let stem = last.rsplit_once('.').map_or(last, |own| own.0);
                    if all.iter().any(|own| is_of(own, stem)) {
                        *votes.entry((at, parts[..=cut].join("/"))).or_default() += 1;
                    }
                }
            }
        }
    }
    let Some(most) = votes.values().copied().max() else { return Ok(None) };
    // *around* begins with the innermost.
    let best = votes.iter().filter(|own| *own.1 == most).map(|own| own.0.0).max().unwrap_or(0);
    let mut paths: Vec<&String> =
        votes.iter().filter(|own| own.0.0 == best && *own.1 == most).map(|own| &own.0.1).collect();
    paths.sort();
    match paths[..] {
        [path] => Ok(Some((around[best].into(), path.clone(), most))),
        _ => Err(format!(
            "{}: it can belong at {}: put it below a folder data as it belongs",
            around[best].display(),
            paths.iter().map(|own| own.as_str()).collect::<Vec<_>>().join(" or at ")
        )),
    }
}

/// The folder with *texts* in it, of which the first is the nearest, laid where it belongs: *top*,
/// or one in it.
fn placed(texts: &[PathBuf], top: &Path) -> Result<Option<Mod>, String> {
    let Some(first) = texts.first() else { return Ok(None) };
    let around: Vec<&Path> =
        first.ancestors().skip(1).take_while(|own| own.starts_with(top)).collect();
    let Some((folder, name, files)) = belongs(texts, &around)? else { return Ok(None) };
    let mut own = Mod { laid: Some(laid(&name, files)), ..Mod::default() };
    // That of the folder around it says more than `data`.
    let holds = folder.parent().filter(|_| name == DATA);
    own.name = holds.map(called);
    own.folder = holds.filter(|own| own.starts_with(top)).unwrap_or(&folder).to_owned();
    own.lays(&folder, &name);
    Ok(Some(own))
}

fn laid(name: &str, files: usize) -> String {
    format!("{name}, as {files} of the files that it names there are in it")
}

/// A single file from anywhere, with what lies beside it, called as it says itself, or as those beside
/// it say; else as a folder `data` around it has it. Only its own folder is looked at: what lies
/// around that is not known to be of the same mod.
fn loose(file: &Path) -> Result<Mod, String> {
    let folder = file.parent().ok_or_else(|| format!("{}: in no folder", file.display()))?;
    let mut found = belongs(&[file.into()], &[folder])?;
    if found.is_none() {
        found = belongs(&texts_in(folder, false), &[folder])?;
    }
    if let Some((_, name, files)) = found {
        return Ok(Mod { laid: Some(laid(&name, files)), ..beside(file, &name)? });
    }
    let to = format!("{DATA}/{FOLDER}");
    let mut own = beside(file, &to)?;
    let to = format!("{to}/");
    if let Some((_, name)) =
        holder(file).filter(|_| own.files.iter().all(|own| own.name.starts_with(&to)))
    {
        let around = name.rsplit_once('/').map_or(DATA, |own| own.0);
        for file in &mut own.files {
            file.name = format!("{around}/{}", &file.name[to.len()..]);
        }
    }
    Ok(own)
}

/// Whether *with*, a folder or a file from outside, is meant for *game*, which is open as it is: how
/// many of the files that it names and does not bring there are, and how many of them the game has.
/// That of the two games which has the larger part of them is the one; none of either says nothing.
pub fn fits(game: &Game, with: &Path) -> Result<[usize; 2], String> {
    let mods = read(&[with.into()])?;
    let own: Vec<&Own> = mods.iter().flat_map(|own| &own.files).collect();
    let mut stems: HashMap<&str, Vec<&str>> = HashMap::new();
    for (to, last) in own.iter().filter_map(|own| own.name.rsplit_once('/')) {
        stems.entry(to).or_default().push(last);
    }
    let brings = |path: &str| {
        let (to, last) = path.rsplit_once('/').unwrap_or(("", path));
        let stem = last.rsplit_once('.').map_or(last, |own| own.0);
        stems.get(to).is_some_and(|own| own.iter().any(|own| is_of(own, stem)))
    };
    let (mut known, mut found) = (HashSet::new(), [0, 0]);
    for file in own.iter().filter(|own| TEXTS.iter().any(|end| ends(&own.path, end))) {
        let Ok(bytes) = disk::read(&file.path) else { continue };
        for path in named(&String::from_utf8_lossy(&bytes)).map(|own| resolved(&file.name, own)) {
            if !brings(&path) && known.insert(path.clone()) {
                found[0] += 1;
                found[1] += usize::from(game.pick(&path).is_some());
            }
        }
    }
    Ok(found)
}

/// The .cfg files of *mods* that no other file of theirs names, by name: the whole objects.
pub fn wholes(mods: &[Mod]) -> Vec<String> {
    let texts = || mods.iter().flat_map(|own| &own.files).filter(|own| own.name.ends_with(".cfg"));
    let mut parts = HashSet::new();
    for file in mods.iter().flat_map(|own| &own.files) {
        if !TEXTS.iter().any(|end| ends(&file.path, end)) {
            continue;
        }
        let bytes = disk::read(&file.path).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let all = named(&text).map(|own| resolved(&file.name, own));
        parts.extend(all.filter(|own| *own != file.name));
    }
    let mut found: Vec<String> =
        texts().filter(|own| !parts.contains(&own.name)).map(|own| own.name.clone()).collect();
    found.sort();
    found
}

/// Where the files are that *mods* name: with them, in the game, or nowhere (by name).
#[derive(Debug, Default, PartialEq)]
pub struct Reached {
    pub own: usize,
    pub games: usize,
    pub nowhere: Vec<String>,
}

/// For the mods of *game*, each file that they name counted once.
pub fn reached(game: &Game) -> Reached {
    let mut found = Reached::default();
    let mut known = HashSet::new();
    let texts = game.mods().iter().flat_map(|own| &own.files);
    for file in texts.filter(|own| TEXTS.iter().any(|end| ends(&own.path, end))) {
        let Ok(bytes) = game.bytes(&file.name) else { continue };
        let text = String::from_utf8_lossy(&bytes);
        let grown = if ends(&file.path, "cfg") {
            game.shaders().details_of(&file.name, &Node::read(&text))
        } else {
            Vec::new()
        };
        for path in named(&text).map(|own| resolved(&file.name, own)).chain(grown) {
            if !known.insert(path.clone()) {
                continue;
            }
            match game.pick(&path) {
                Some(own) if game.is_modded(&own) => found.own += 1,
                Some(_) => found.games += 1,
                None => found.nowhere.push(path),
            }
        }
    }
    found.nowhere.sort();
    found
}

fn alone_title(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// The mods of what is *wanted*, in that order, each once.
pub fn read(wanted: &[PathBuf]) -> Result<Vec<Mod>, String> {
    let mut found: Vec<Mod> = Vec::new();
    for own in wanted {
        if disk::is_dir(own) {
            let mut refused = Vec::new();
            let mut all = inside(own, own, &mut refused)?;
            if all.is_empty() {
                all.extend(placed(&texts_in(own, true), own)?);
                // The links in it are known already.
                all.iter_mut()
                    .for_each(|own| own.problems.retain(|own| !own.contains(": a link ")));
            }
            let Some(first) = all.first_mut() else {
                refused.insert(0, format!("{}: there is no mod in it", own.display()));
                return Err(refused.join("; "));
            };
            first.problems.append(&mut refused);
            first.problems.extend(disk::refused(own));
            found.retain(|own| all.iter().all(|new| new.folder != own.folder));
            found.extend(all);
        } else if disk::is_file(own) {
            found.push(loose(own)?);
        } else {
            return Err(format!("{}: there is no such file or folder", own.display()));
        }
    }
    Ok(found)
}

/// What the *mods* need and none of them is: the title of the one that says so, and the `ModID`.
pub fn lacking(mods: &[Mod]) -> Vec<(String, String)> {
    let is_there = |id: &str| {
        mods.iter().any(|own| own.id.as_deref().is_some_and(|own| own.eq_ignore_ascii_case(id)))
    };
    let of = |own: &Mod| -> Vec<_> {
        let lacks = own.needs().filter(|id| !is_there(id));
        lacks.map(|id| (own.title(), id.to_owned())).collect()
    };
    mods.iter().flat_map(of).collect()
}

/// The files that several of *mods* bring, with their titles: the last one counts here.
pub fn twice(mods: &[Mod]) -> Vec<(String, Vec<String>)> {
    let mut by_name: HashMap<&str, Vec<String>> = HashMap::new();
    for own in mods {
        own.files.iter().for_each(|file| by_name.entry(&file.name).or_default().push(own.title()));
    }
    let several = by_name.into_iter().filter(|own| own.1.len() > 1);
    let mut found: Vec<_> = several.map(|(name, own)| (name.to_owned(), own)).collect();
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn what_a_mod_needs_is_told_when_it_is_not_there() {
        let one = |id: &str, about: &str| Mod {
            id: Some(id.into()),
            name: Some(id.into()),
            about: Json::read(about),
            ..Mod::default()
        };
        let old = one("a", r#"{"ModDependencies": ["B", "c"]}"#);
        let new = one("b", r#"{"Dependencies": {"Require": ["d"], "Optional": ["e"]}}"#);
        let none = one("f", r#"{"ModDependencies": null, "Dependencies": []}"#);
        let told = |from: &str, id: &str| (from.to_owned(), id.to_owned());
        assert_eq!(lacking(&[old, new, none]), [told("a", "c"), told("b", "d")]);
    }

    /// A folder that goes with the test.
    struct Place(PathBuf);

    impl Place {
        fn new(name: &str) -> Self {
            let own = format!("anno-mods-{name}-{}", std::process::id());
            let own = std::env::temp_dir().join(own);
            _ = fs::remove_dir_all(&own);
            fs::create_dir_all(&own).unwrap();
            Self(own)
        }

        fn has(&self, name: &str, text: &str) -> PathBuf {
            let own = self.0.join(name);
            fs::create_dir_all(own.parent().unwrap()).unwrap();
            fs::write(&own, text).unwrap();
            own
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            _ = fs::remove_dir_all(&self.0);
        }
    }

    fn called(file: &Path) -> Result<String, String> {
        opened(file).map(|own| own.1)
    }

    fn names(own: &Mod) -> Vec<&str> {
        own.files.iter().map(|own| own.name.as_str()).collect()
    }

    #[test]
    fn remarks_go_and_texts_stay() {
        let text = r#"{ // one
            "a": "http://x \" // y", /* two
            */ "b": 1 }"#;
        let own = Json::read(&without_remarks(text)).unwrap();
        assert_eq!(own.get("a").and_then(Json::text), Some(r#"http://x " // y"#));
        assert_eq!(own.get("b").and_then(Json::number), Some(1.0));
    }

    #[test]
    fn a_folder_of_mods_is_read_with_those_in_it() {
        let place = Place::new("inside");
        place.has("One/modinfo.json", r#"{"ModID": "one", "ModName": {"English": "First"}}"#);
        place.has("One/data/g/House.cfg", "<Config></Config>");
        place.has("One/data/config/assets.xml", "<!-- x --><ModOps></ModOps>");
        place.has("One/data/config/whole.xml", "<Other/>");
        place.has("One/readme.md", "");
        place.has("One/shared/Two/data/g/house.cfg", "");
        place.has("-Off/data/g/house.cfg", "");
        place.has("nothing/readme.md", "");
        let all = read(std::slice::from_ref(&place.0)).unwrap();
        let titles: Vec<String> = all.iter().map(Mod::title).collect();
        assert_eq!(titles, ["First", "Two"]);
        assert_eq!(names(&all[0]), ["data/g/house.cfg"]);
        assert_eq!(all[0].changes.len(), 1);
        assert_eq!(all[0].problems, ["data/config/whole.xml: an .xml, but no list of changes"]);
        assert_eq!(names(&all[1]), ["data/g/house.cfg"]);
        let both = vec!["First".to_string(), "Two".to_string()];
        assert_eq!(twice(&all), [("data/g/house.cfg".to_string(), both)]);
        let house = place.0.join("One/data/g/House.cfg");
        let named = (place.0.join("One"), "data/g/house.cfg".to_string());
        assert_eq!(opened(&house).unwrap(), named);
        assert!(read(&[place.0.join("nothing")]).is_err() && read(&[place.0.join("no")]).is_err());
    }

    #[test]
    fn a_cfg_alone_brings_what_lies_beside_it() {
        let place = Place::new("beside");
        let text = "<A>data/g/rdm/x.rdm</A><B>data/g/maps/x_diff.psd</B><C>data/g/y.cfg</C>\
            <D>data/g/maps/not_here.psd</D>";
        let cfg = place.has("X.cfg", text);
        place.has("x.ifo", "");
        place.has("rdm/x_lod1.rdm", "");
        place.has("x_diff_0.dds", "");
        place.has("x_diffuse_0.dds", "");
        place.has("y.cfg", "<A>data/h/z.rdm</A>");
        place.has("z.rdm", "");
        place.has("unnamed.rdm", "");
        let mut own = read(std::slice::from_ref(&cfg)).unwrap().remove(0);
        own.files.sort_by(|one, next| one.name.cmp(&next.name));
        let wanted = [
            "data/g/maps/x_diff_0.dds",
            "data/g/rdm/x_lod1.rdm",
            "data/g/y.cfg",
            "data/h/z.rdm",
            "data/mods/x.cfg",
            "data/mods/x.ifo",
        ];
        assert_eq!(names(&own), wanted);
        assert_eq!(called(&cfg).unwrap(), "data/mods/x.cfg");
        // Also in a folder that is called data and is none of a mod.
        for name in ["X.cfg", "x_diff_0.dds"] {
            place.has(&format!("data/some/{name}"), text);
        }
        assert_eq!(called(&place.0.join("data/some/X.cfg")).unwrap(), "data/mods/x.cfg");
        // And in one that is, as nothing else is known of it.
        let bare = place.has("data/g/bare.cfg", "<A>data/base/b.rdm</A>");
        assert_eq!(called(&bare).unwrap(), "data/g/bare.cfg");
    }

    /// A place with files outside of the mod in it, which nothing may bring.
    fn with_secrets(name: &str) -> Place {
        let place = Place::new(name);
        for own in
            ["secret.psd", "private/secret.psd", "private/secret.cfg", "private/modinfo.json"]
        {
            place.has(own, r#"{"ModID": "secret"}"#);
        }
        place
    }

    fn brings_no_secret(own: &Mod) {
        let is_out = |own: &Own| {
            own.name.contains("secret") || own.path.to_string_lossy().contains("private")
        };
        assert!(!own.files.iter().chain(&own.changes).any(is_out), "{:?}", own.files);
        assert_ne!(own.id.as_deref(), Some("secret"));
    }

    #[test]
    fn a_cfg_alone_reaches_nothing_outside_its_folder() {
        let place = with_secrets("alone-out");
        let far = place.0.to_str().unwrap().to_owned();
        let ways = [
            "../../secret.psd".to_string(),
            "../../../../private/secret.psd".into(),
            "data/../../../../private/secret.psd".into(),
            "..\\..\\..\\private\\secret.psd".into(),
            format!("{far}/secret.psd"),
            format!("{far}\\private\\secret.psd"),
            format!("\\\\?\\{far}\\secret.psd"),
            "\\\\server\\share\\secret.psd".into(),
            "//server/share/secret.psd".into(),
            "out/secret.psd".into(),
            "data/mods/out/secret.psd".into(),
            "data/private/secret.psd".into(),
            "maps/nul.psd".into(),
        ];
        let text: String = ways.iter().map(|own| format!("<A>{own}</A>")).collect();
        let text = format!("{text}<A>maps/own.psd</A>");
        let cfg = place.has("lone/a/house.cfg", &text);
        place.has("lone/a/maps/own.psd", "");
        crate::inside::tests::link(&place.0.join("lone/a/out"), &place.0.join("private"));
        // One that is called like a file that the .cfg names is judged, too.
        crate::inside::tests::link(
            &place.0.join("lone/a/maps/own_0.psd"),
            &place.0.join("private"),
        );
        let zipped = [("a/house.cfg", text.as_bytes(), 0), ("a/maps/own.psd", &b""[..], 0)];
        fs::write(place.0.join("lone.zip"), disk::tests::packed(&zipped)).unwrap();
        for cfg in [cfg, place.0.join("lone.zip/a/house.cfg")] {
            let own = read(std::slice::from_ref(&cfg)).unwrap().remove(0);
            brings_no_secret(&own);
            assert_eq!(own.files.len(), 2, "{:?}", own.files);
            let told = own.problems.iter().filter(|own| own.starts_with(inside::REFUSED)).count();
            assert!(told >= 7, "{:#?}", own.problems);
        }
        // Nor does the name of a folder around it make that one a part of the mod.
        let around = place.0.file_name().unwrap().to_str().unwrap();
        let cfg =
            place.has("lone/b/house.cfg", &format!("<A>data/{around}/private/secret.psd</A>"));
        brings_no_secret(&read(&[cfg]).unwrap()[0]);
        let named = read(&[place.0.join("lone/a/house.cfg")]).unwrap().remove(0);
        assert!(named.problems.iter().any(|own| own.contains("own_0.psd: a link leads out")));
        fs::remove_dir(place.0.join("lone/a/out")).unwrap();
        fs::remove_dir(place.0.join("lone/a/maps/own_0.psd")).unwrap();
        assert!(place.0.join("private/secret.psd").is_file());
    }

    #[test]
    fn no_link_in_a_folder_brings_what_lies_outside() {
        use crate::inside::tests::link;
        let place = with_secrets("links-out");
        let private = place.0.join("private");
        place.has("mod/modinfo.json", "{}");
        place.has("mod/data/own.cfg", "");
        place.has("other/shared/own.txt", "");
        place.has("loose/me/own.cfg", "<A>data/me/own.rdm</A>");
        place.has("loose/me/own.rdm", "");
        // The ending makes no difference.
        let links = [
            "mod/data/out",
            "mod/more",
            "mod/data/x.zip",
            "other/data",
            "loose/me/out",
            "loose/out",
        ];
        links.iter().for_each(|own| link(&place.0.join(own), &private));
        // One to the folder around it would have no end.
        link(&place.0.join("mod/data/round"), &place.0.join("mod"));
        for (own, told, out) in [("mod", 4, 3), ("loose", 2, 2)] {
            let found = read(&[place.0.join(own)]).unwrap();
            assert_eq!(found.len(), 1);
            brings_no_secret(&found[0]);
            assert!(!found[0].files.is_empty());
            let problems = &found[0].problems;
            assert_eq!(problems.len(), told, "{problems:#?}");
            let count = problems.iter().filter(|own| own.starts_with(inside::REFUSED)).count();
            assert_eq!(count, out, "{problems:#?}");
        }
        assert!(read(&[place.0.join("other")]).unwrap_err().contains(inside::REFUSED));
        // In the player's own folder of mods a link is their own doing, but not one in a mod there.
        link(&place.0.join("mods"), &place.0.join("other"));
        fs::create_dir_all(place.0.join("game/mods")).unwrap();
        link(&place.0.join("game/mods/linked"), &place.0.join("mod"));
        let found = installed(&place.0.join("game")).unwrap();
        assert_eq!(found.len(), 1);
        brings_no_secret(&found[0]);
        let made = ["mod/data/round", "mods", "game/mods/linked"];
        for own in links.iter().chain(&made) {
            fs::remove_dir(place.0.join(own)).unwrap();
        }
        assert!(private.join("secret.psd").is_file());
    }

    /// A single file that is a link: Windows lets only some people make one.
    #[test]
    fn a_linked_file_is_not_read() {
        let place = with_secrets("file-out");
        place.has("mod/data/own.cfg", "");
        let made = [("mod/data/a.psd", "secret.psd"), ("mod/modinfo.json", "private/modinfo.json")];
        for (at, to) in made {
            if let Err(why) = std::os::windows::fs::symlink_file(place.0.join(to), place.0.join(at))
            {
                return println!("NOT TRIED: {why}");
            }
        }
        let own = read(&[place.0.join("mod")]).unwrap().remove(0);
        brings_no_secret(&own);
        assert_eq!((own.files.len(), own.problems.len()), (1, 2), "{:?}", own.problems);
    }

    #[test]
    fn a_folder_without_data_is_laid_where_its_own_files_say() {
        let around = Place::new("loose");
        // A folder of that name which is none of a mod.
        let place = Place(around.0.join("data/of_mine"));
        let own = "data/me/graphics/inn";
        let text = format!("<A>{own}/props/a.cfg</A><B>{own}/maps/x.psd</B><C>data/base/b.cfg</C>");
        let main = place.has("inn/inn.cfg", &text);
        let part = place.has("inn/props/a.cfg", &format!("<A>{own}/props/rdm/a.fbx</A>"));
        let bare = place.has("inn/props/bare.cfg", "<A>data/base/b.rdm</A>");
        place.has("inn/props/rdm/a.rdm", "");
        place.has("inn/maps/x_0.dds", "");
        assert_eq!(called(&main).unwrap(), format!("{own}/inn.cfg"));
        assert_eq!(called(&part).unwrap(), format!("{own}/props/a.cfg"));
        assert_eq!(called(&bare).unwrap(), format!("{own}/props/bare.cfg"));
        // The same by the folder, and by the one around it.
        for folder in [place.0.join("inn"), place.0.clone()] {
            let found = read(&[folder]).unwrap().remove(0);
            assert_eq!((found.folder.clone(), found.files.len()), (place.0.join("inn"), 5));
            assert!(found.laid.unwrap().starts_with(own));
        }
        // As it lies in a tree of its own.
        let tree = place.has(&format!("tree/{own}/inn.cfg"), &text);
        place.has(&format!("tree/{own}/maps/x_0.dds"), "");
        assert_eq!(called(&tree).unwrap(), format!("{own}/inn.cfg"));
        // Two paths with as much for them.
        place.has("inn/inn.cfg", &text.replace(&format!("{own}/maps"), "data/you/inn/maps"));
        assert!(called(&main).unwrap_err().contains("data/you/inn"));
    }

    /// A folder as a modder sends it: ANNO_LOOSE, for Anno 117.
    #[test]
    #[ignore = "needs a modder's folder"]
    fn a_modders_folder_reaches_its_files() {
        let folder = PathBuf::from(std::env::var("ANNO_LOOSE").unwrap());
        let games = std::env::var("ANNO_GAMES").unwrap();
        let game = games.split(';').find(|own| own.contains("117")).unwrap();
        let game = Game::open_with(game.as_ref(), &[folder]).unwrap();
        println!("{:?}", game.mods()[0].laid);
        let own = reached(&game);
        println!("{} own, {} the game's, nowhere: {:#?}", own.own, own.games, own.nowhere);
        assert!(own.own > 0 && own.games > 0);
        let wholes = wholes(game.mods());
        println!("whole: {wholes:#?}");
        assert!(!wholes.is_empty());
        let folder = PathBuf::from(std::env::var("ANNO_LOOSE").unwrap());
        for own in games.split(';') {
            println!("{own}: {:?} named, there", fits(&Game::open(own.as_ref()).unwrap(), &folder));
        }
    }

    /// The mods that are installed here, each alone and all together over their game.
    #[test]
    #[ignore = "needs the games and their mods"]
    fn installed_mods_lie_over_their_game() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let folder = Path::new(folder);
            let all = installed(folder).unwrap();
            assert!(!all.is_empty());
            all.iter().for_each(|own| assert!(own.problems.is_empty(), "{:?}", own.problems));
            assert!(twice(&all).is_empty());
            let plain = Game::open(folder).unwrap();
            assert!(plain.mods().is_empty());
            let game = Game::open_with(folder, &[folder.join(FOLDER)]).unwrap();
            let (mut over, mut new) = (0, 0);
            for own in all.iter().flat_map(|own| &own.files) {
                if plain.has(&own.name) {
                    over += 1
                } else {
                    new += 1
                }
                assert!(game.is_modded(&own.name) && !plain.is_modded(&own.name));
                assert_eq!(game.bytes(&own.name).unwrap(), fs::read(&own.path).unwrap());
            }
            // The same by the way that reads many at once, and nothing else is another file.
            // The files that a list changes are of no mod: `patch/changed.rs` tries those.
            let is_changed = |name: &str| game.changed().any(|own| own.name() == name);
            let brought = game.all(|name| game.is_modded(name) && !is_changed(name));
            assert!(brought.iter().all(|own| own.1.is_ok()) && brought.len() == over + new);
            assert_eq!(game.names().count(), plain.names().count() + new);
            let has_all = plain.names().all(|name| {
                game.is_modded(name) || game.archive_of(name) == plain.archive_of(name)
            });
            assert!(has_all);
            let lists: usize = all.iter().map(|own| own.changes.len()).sum();
            println!(
                "{}: {} mods, {over} over, {new} new, {lists} lists",
                folder.display(),
                all.len()
            );
        }
    }

    #[test]
    #[ignore = "needs the games and their mods"]
    fn the_game_that_all_share_has_what_was_asked_for() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let folder = Path::new(folder);
            let plain = Game::shared(folder).unwrap();
            wants(folder, vec![folder.join(FOLDER)]);
            let game = Game::shared(folder).unwrap();
            assert!(plain.mods().is_empty() && !game.mods().is_empty());
            assert!(std::sync::Arc::ptr_eq(&game, &Game::shared(folder).unwrap()));
            wants(folder, Vec::new());
            assert!(Game::shared(folder).unwrap().mods().is_empty());
        }
    }
}
