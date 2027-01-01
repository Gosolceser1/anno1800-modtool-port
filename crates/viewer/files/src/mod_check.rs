//! What a modder wants to know of a mod before it is published: what its files name and nobody has,
//! what lies in it for nothing, and which models would stay away. Only what the files themselves
//! say, and what is in the game that is open: no rule of a mod loader is in here.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::cfg::{Node, resolved};
use crate::disk;
use crate::game::{Game, PICTURES};
use crate::interface_117::Folders;
use crate::mesh_levels;
use crate::mods::{self, Own, is_of, named};

/// Files that name others. What only bears the name of a .cfg belongs to it.
const TEXTS: [&str; 4] = ["cfg", "prp", "fc", "ifo"];
const DATA: &str = "data/";
/// What the materials of a MODEL stand in, and its mesh.
const MODELS: &str = "models";
const MODEL: &str = "MODEL";
const MATERIALS: &str = "materials";
const MESH: &str = "filename";

/// A file that is named and is nowhere.
#[derive(Clone, Debug, PartialEq)]
pub struct Missing {
    /// As it would be there: a picture `x.psd` is `x_0.dds`.
    pub name: String,
    /// The files of the mod that name it.
    pub by: Vec<String>,
    /// None: it would be one of the mod's own. Else it is a path of a game, and this is how far
    /// this game has it: its deepest folder that is there, "" for none.
    pub game_has: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checked {
    /// The mods in it: what each is called, and whether it has a modinfo.json.
    pub mods: Vec<(String, bool)>,
    /// Where it was laid when it does not say that itself, and what could not be read.
    pub laid: Vec<String>,
    pub problems: Vec<String>,
    pub files: usize,
    pub lists: usize,
    /// How many of its files lie over one of the game's.
    pub over: usize,
    /// Of the files that it names: how many it has, and how many the game has.
    pub own: usize,
    pub games: usize,
    pub missing: Vec<Missing>,
    /// Pictures that are there as the artist has them, and not as the game reads them: the file,
    /// and the one that is missing.
    pub unmade: Vec<(String, String)>,
    /// What is wrong with a model: the .cfg, and what.
    pub models: Vec<(String, String)>,
    /// The .cfg files that no other names: what one builds or places.
    pub wholes: Vec<String>,
    /// All other files that nothing names.
    pub unnamed: Vec<String>,
}

fn stem(name: &str) -> &str {
    let (folder, last) = name.rsplit_once('/').unwrap_or(("", name));
    let own = last.rfind('.').unwrap_or(last.len());
    let folder = if folder.is_empty() { 0 } else { folder.len() + 1 };
    &name[..folder + own]
}

fn ending(name: &str) -> &str {
    let last = name.rsplit_once('/').map_or(name, |own| own.1);
    last.rsplit_once('.').map_or("", |own| own.1)
}

/// The picture that the games read for one that is named.
fn read_for(name: &str) -> String {
    let is_picture = PICTURES.contains(&ending(name)) && ending(name) != "dds";
    if is_picture { format!("{}_0.dds", stem(name)) } else { name.into() }
}

/// Files that name others by where they lie; the rest says whole paths, among other words.
const NEAR: [&str; 2] = ["cfg", "prp"];
/// The longest ending that the games' files have, as `.include`.
const LONGEST: usize = 7;

/// Whether *own* is the whole path of a file, and no sentence with a path in it.
fn is_path(own: &str) -> bool {
    let is_ending = |own: &str| {
        (1..=LONGEST).contains(&own.len()) && own.bytes().all(|own| own.is_ascii_alphanumeric())
    };
    let start = own.get(..DATA.len()).is_some_and(|own| own.eq_ignore_ascii_case(DATA));
    start && is_ending(ending(own)) && !own.contains(['\n', '[', '"', '&', '\0'])
}

/// What *text*, the file *from*, names: files, and folders of which all counts.
fn names(from: &str, text: &str) -> (Vec<String>, Vec<String>) {
    let is_near = NEAR.contains(&ending(from));
    let says = || text.split('<').filter_map(|own| own.split_once('>')).map(|own| own.1.trim());
    let whole = |own: &&str| is_near || is_path(&own.replace('\\', "/"));
    let files = named(text).filter(whole).map(|own| resolved(from, own)).collect();
    let is_folder = |own: &&str| own.starts_with(DATA) && own.ends_with('/');
    (files, says().filter(is_folder).map(str::to_lowercase).collect())
}

/// The file for one that is *named*, as `Game::pick` finds it; a picture of the menus also where
/// Anno 117 looks for it, and with no number.
fn found(game: &Game, folders: Option<&Folders>, named: &str) -> Option<String> {
    let picture = || {
        let asked = folders.map_or_else(|| named.to_owned(), |own| own.asked(named));
        let bare = format!("{}.dds", stem(&asked));
        game.pick(&asked).or_else(|| Some(bare).filter(|own| game.has(own)))
    };
    let is_picture = PICTURES.contains(&ending(named));
    game.pick(named).or_else(|| is_picture.then(picture).flatten())
}

/// What is wrong with the models of a .cfg.
fn models(game: &Game, name: &str, root: &Node) -> Vec<String> {
    let mut found = BTreeSet::new();
    for own in root.entries(MODELS, MODEL) {
        let mesh = own.value(MESH);
        let title = Some(own.value("name")).filter(|own| !own.is_empty()).unwrap_or("a model");
        if mesh.is_empty() {
            found.insert(format!("{title}: it names no mesh"));
        } else if game.pick(&resolved(name, mesh)).is_none() {
            found.insert(format!("{title}: its mesh is nowhere: {}", resolved(name, mesh)));
        }
        if own.child(MATERIALS).is_none_or(|own| own.children.is_empty()) {
            found.insert(format!("{title}: it has no material"));
        }
    }
    found.into_iter().collect()
}

/// The folders of the *game* itself, without what lies over it.
fn folders(game: &Game) -> HashSet<&str> {
    let mut found = HashSet::new();
    for entry in
        game.archives().iter().filter(|own| own.loose.is_empty()).flat_map(|own| &own.entries)
    {
        let mut name = entry.name.as_str();
        while let Some((folder, _)) = name.rsplit_once('/') {
            if !found.insert(folder) {
                break;
            }
            name = folder;
        }
    }
    found
}

/// The mods that lie over *game*, which was opened with them (`Game::open_with`).
pub fn checked(game: &Game) -> Checked {
    let mods = game.mods();
    let files: Vec<&Own> = mods.iter().flat_map(|own| &own.files).collect();
    let mut found = Checked {
        mods: mods.iter().map(|own| (own.title(), own.about.is_some())).collect(),
        laid: mods.iter().filter_map(|own| own.laid.clone()).collect(),
        problems: mods.iter().flat_map(|own| own.problems.clone()).collect(),
        files: files.len(),
        lists: mods.iter().map(|own| own.changes.len()).sum(),
        wholes: mods::wholes(mods),
        ..Checked::default()
    };
    let plain: HashSet<&str> = {
        let own: HashSet<&str> = files.iter().map(|own| own.name.as_str()).collect();
        let packed = game.archives().iter().filter(|own| own.loose.is_empty());
        let all = packed.flat_map(|own| &own.entries).map(|own| own.name.as_str());
        all.filter(|name| own.contains(name)).collect()
    };
    found.over = plain.len();

    let mut named_by: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    let mut whole_folders = Vec::new();
    let lists = mods.iter().flat_map(|own| &own.changes);
    for (file, is_list) in files.iter().map(|own| (*own, false)).chain(lists.map(|own| (own, true)))
    {
        if !is_list && !TEXTS.contains(&ending(&file.name)) {
            continue;
        }
        // What a mod is told of here is counted there: what cannot be read is no text either.
        let Ok(bytes) = disk::read(&file.path) else { continue };
        let text = String::from_utf8_lossy(&bytes);
        let (all, below) = names(&file.name, &text);
        whole_folders.extend(below);
        for own in all {
            named_by.entry(own).or_default().insert(&file.name);
        }
        if !is_list && ending(&file.name) == "cfg" {
            let root = Node::read(&text);
            // The game asks for these by a name that it makes itself.
            for own in game.shaders().details_of(&file.name, &root) {
                named_by.entry(own).or_default().insert(&file.name);
            }
            let told = models(game, &file.name, &root);
            found.models.extend(told.into_iter().map(|own| (file.name.clone(), own)));
        }
    }

    let below = |name: &str| whole_folders.iter().any(|own| name.starts_with(own.as_str()));
    found.wholes.retain(|own| !below(own));
    // Where the rule cannot be read, more is told as missing: said among the problems.
    let of_menus = Folders::read(game).unwrap_or_else(|why| {
        found.problems.push(format!("NOT FOUND: {why}"));
        None
    });
    let folders = folders(game);
    // Below these the game has nothing: they are the mod's own.
    let top = |name: &str| name.match_indices('/').nth(1).map(|own| name[..own.0].to_owned());
    let tops: HashSet<String> = files
        .iter()
        .filter_map(|own| top(&own.name))
        .filter(|own| !folders.contains(own.as_str()))
        .collect();
    for (name, by) in &named_by {
        match self::found(game, of_menus.as_ref(), name) {
            Some(own) if game.is_modded(&own) => found.own += 1,
            Some(_) => found.games += 1,
            None => {
                let is_own = top(name).is_some_and(|own| tops.contains(&own));
                let deepest = || {
                    let mut own = name.as_str();
                    while let Some((folder, _)) = own.rsplit_once('/') {
                        if folders.contains(folder) {
                            return folder.to_owned();
                        }
                        own = folder;
                    }
                    String::new()
                };
                found.missing.push(Missing {
                    name: read_for(name),
                    by: by.iter().map(|own| own.to_string()).collect(),
                    game_has: (!is_own).then(deepest),
                });
            }
        }
    }

    // By folder, the names without what stands behind their last point.
    let mut stems: HashMap<&str, Vec<&str>> = HashMap::new();
    for name in named_by.keys() {
        let (folder, last) = stem(name).rsplit_once('/').unwrap_or(("", stem(name)));
        stems.entry(folder).or_default().push(last);
    }
    // A mesh is named by its finest level; the games find the others by it.
    let levels: HashSet<String> = named_by
        .keys()
        .filter(|own| ending(own) == "rdm")
        .flat_map(|own| (1..=mesh_levels::LEVELS).map(|level| mesh_levels::file(own, level)))
        .collect();
    let texts: HashSet<&str> = files
        .iter()
        .map(|own| own.name.as_str())
        .filter(|own| ["cfg", "prp"].contains(&ending(own)))
        .map(stem)
        .collect();
    let names: HashSet<&str> = files.iter().map(|own| own.name.as_str()).collect();
    for own in files.iter().map(|own| own.name.as_str()) {
        let (folder, last) = own.rsplit_once('/').unwrap_or(("", own));
        let is_named =
            stems.get(folder).is_some_and(|all| all.iter().any(|stem| is_of(last, stem)));
        let made = read_for(own);
        if made != own && is_named && !names.contains(made.as_str()) && !game.has(&made) {
            found.unmade.push((own.into(), made));
        }
        let is_known = is_named
            || levels.contains(own)
            || plain.contains(own)
            || texts.contains(stem(own))
            || below(own);
        if !is_known {
            found.unnamed.push(own.into());
        }
    }
    found.unnamed.sort();
    found.unmade.sort();
    found.models.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn names_are_taken_apart() {
        assert_eq!((stem("a.b/c.d.psd"), ending("a.b/c.d.psd")), ("a.b/c.d", "psd"));
        assert_eq!((stem("a.b/c"), ending("a.b/c"), stem("c.x")), ("a.b/c", "", "c"));
        assert_eq!(read_for("m/x_diff.psd"), "m/x_diff_0.dds");
        assert_eq!(read_for("m/x_0.dds"), "m/x_0.dds");
        let own = names("data/a/x.cfg", "<A>data/b/y.rdm</A><Path>data/Tops/</Path><B>no/</B>");
        assert_eq!(own, (vec!["data/b/y.rdm".into()], vec!["data/tops/".into()]));
        // Lists have sentences and numbers, too.
        let text = "<A>data\\B\\y.rdm</A><B>see data/x.log.</B><C>data/x [a].b</C><D>1/2.5</D>";
        assert_eq!(names("data/a/x.xml", text).0, ["data/b/y.rdm"]);
    }

    /// A folder that goes with the test.
    struct Place(PathBuf);

    impl Drop for Place {
        fn drop(&mut self) {
            _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    #[ignore = "needs the games"]
    fn each_fault_of_a_mod_is_found() {
        let place = Place(std::env::temp_dir().join(format!("anno-check-{}", std::process::id())));
        let has = |name: &str, text: &str| {
            let own = place.0.join(name);
            std::fs::create_dir_all(own.parent().unwrap()).unwrap();
            std::fs::write(own, text).unwrap();
        };
        let model = |name: &str, mesh: &str, more: &str| {
            format!(
                "<Config><ConfigType>MODEL</ConfigType><Name>{name}</Name><FileName>{mesh}\
                    </FileName><Materials>{more}</Materials></Config>"
            )
        };
        let skin = |name: &str| format!("<Config><cModelDiffTex>{name}</cModelDiffTex></Config>");
        let all = [
            model("good", "data/me/inn/rdm/a.rdm", &skin("data/me/inn/maps/a_diff.psd")),
            model("bare", "data/me/inn/rdm/a.rdm", ""),
            model("lost", "data/me/inn/rdm/b.rdm", &skin("data/me/inn/maps/b_diff.psd")),
            model("far", "data/me/other/c.rdm", &skin("data/nobody/x/d.psd")),
        ];
        has("data/me/inn/inn.cfg", &format!("<Config><Models>{}</Models></Config>", all.concat()));
        for name in ["inn.fc", "rdm/a_lod1.rdm", "maps/a_diff_0.dds", "maps/b_diff.psd", "old.rdm"]
        {
            has(&format!("data/me/inn/{name}"), "");
        }
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open_with(Path::new(folder), std::slice::from_ref(&place.0)).unwrap();
            let own = checked(&game);
            assert_eq!((own.files, own.over, own.mods.len(), own.mods[0].1), (6, 0, 1, false));
            assert_eq!(own.wholes, ["data/me/inn/inn.cfg"]);
            assert_eq!(own.unnamed, ["data/me/inn/old.rdm"]);
            let unmade = ["data/me/inn/maps/b_diff.psd", "data/me/inn/maps/b_diff_0.dds"];
            assert_eq!(own.unmade, [(unmade[0].into(), unmade[1].into())]);
            let missing: Vec<(&str, Option<&str>)> = own
                .missing
                .iter()
                .map(|own| (own.name.as_str(), own.game_has.as_deref()))
                .collect();
            let wanted = [
                ("data/me/inn/rdm/b.rdm", None),
                ("data/me/other/c.rdm", None),
                ("data/nobody/x/d_0.dds", Some("data")),
            ];
            assert_eq!(missing, wanted);
            let models: Vec<&str> = own.models.iter().map(|own| own.1.as_str()).collect();
            let wanted = [
                "bare: it has no material",
                "far: its mesh is nowhere: data/me/other/c.rdm",
                "lost: its mesh is nowhere: data/me/inn/rdm/b.rdm",
            ];
            assert_eq!(models, wanted);
        }
    }

    /// Whether what counts as a fault of a model is one: how often the games' own files have it.
    #[test]
    #[ignore = "needs the games"]
    fn the_games_own_models() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            let all = game.all(|name| name.ends_with(".cfg"));
            let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
            for (name, bytes) in &all {
                let Ok(bytes) = bytes else { continue };
                let told = models(&game, name, &Node::read(&String::from_utf8_lossy(bytes)));
                for own in told {
                    let kind = ["names no mesh", "is nowhere", "no material"];
                    let kind = kind.into_iter().find(|kind| own.contains(kind)).unwrap();
                    *kinds.entry(kind).or_default() += 1;
                }
            }
            println!("{folder}: {} .cfg files: {kinds:?}", all.len());
        }
    }
}
