//! A file of the game with what the open mods change in it. It is made when somebody first reads
//! it, and only what is new is kept: the rest is taken from the game's own file each time.
use super::ops::{self, Around, Told};
use super::tree::{self, Piece, Tree};
use crate::archive::{self, Archive, Entry, Live, Loose};
use crate::game::{Game, Which};
use crate::json::Json;
use crate::mods::{Mod, Own};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// Such a list is only read when another one names it.
const INCLUDED: &str = ".include.xml";
/// The endings behind which a list means the file without its ".xml": `0x1400a7310` of Anno 1800
/// and `0x140407750` of Anno 117.
const DOUBLE: [&str; 3] = [".cfg.xml", ".fc.xml", BINARY];
/// This one is no text: what a mod changes in it is not done.
const BINARY: &str = "export.bin.xml";

/// What every list may ask for.
#[derive(Debug)]
struct All {
    which: Which,
    ids: HashSet<String>,
    options: HashMap<String, String>,
}

/// One mod's list for this file.
#[derive(Clone, Debug)]
struct List {
    title: String,
    id: String,
    folder: PathBuf,
    path: PathBuf,
}

#[derive(Clone, Debug)]
struct Made {
    /// How large the game's file was then.
    size: usize,
    pieces: Vec<Piece>,
    told: Vec<(String, Told)>,
}

pub struct Changed {
    /// The file as it is without them, and where it lies.
    entry: Entry,
    archive: Archive,
    lists: Vec<List>,
    all: Arc<All>,
    made: OnceLock<Result<Made, String>>,
}

/// The name in the game of what a list changes. None: it is for others.
fn target(name: &str) -> Option<&str> {
    if name.ends_with(INCLUDED) {
        return None;
    }
    let is_double = DOUBLE.iter().any(|own| name.ends_with(own));
    if is_double { name.strip_suffix(".xml") } else { Some(name) }
}

/// The options of a mod with what they are at first, by `<ModID>.<option>`.
fn options(id: &str, about: Option<&Json>) -> Vec<(String, String)> {
    let Some(Json::Object(all)) = about.and_then(|own| own.at(&["Options"])) else {
        return Vec::new();
    };
    let one = |(name, own): &(String, Json)| {
        let value = match own.at(&["default"])? {
            Json::Text(own) => own.clone(),
            Json::Number(own) => own.to_string(),
            Json::Is(own) => own.to_string(),
            _ => return None,
        };
        Some((format!("{id}.{name}"), value))
    };
    all.iter().filter_map(one).collect()
}

impl Changed {
    pub fn name(&self) -> &str {
        &self.entry.name
    }

    fn first(&self) -> Result<Vec<u8>, String> {
        archive::bytes(&Live { archive: &self.archive, entry: &self.entry })
    }

    fn makes(&self) -> Result<Made, String> {
        let first = self.first()?;
        let size = first.len();
        let mut tree = Tree::read(first)?;
        let one = |own: &List| {
            let around = Around {
                which: self.all.which,
                ids: &self.all.ids,
                options: &self.all.options,
                id: &own.id,
                folder: &own.folder,
            };
            (own.title.clone(), ops::make(&mut tree, &own.path, &around))
        };
        let told = self.lists.iter().map(one).collect();
        Ok(Made { size, pieces: tree.pieces(), told })
    }

    fn made(&self) -> Result<&Made, String> {
        self.made.get_or_init(|| self.makes()).as_ref().map_err(Clone::clone)
    }

    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        let made = self.made()?;
        let first = self.first()?;
        (first.len() == made.size)
            .then(|| tree::together(&first, &made.pieces))
            .flatten()
            .ok_or_else(|| "it is another file now: open the game anew".into())
    }

    /// What became of each mod's list, by the name of the mod.
    pub fn told(&self) -> Result<&[(String, Told)], String> {
        Ok(&self.made()?.told)
    }
}

/// The files that *mods* change, as one more archive over the others, and what cannot be changed.
/// *chosen*: the options as the player set them.
pub(crate) fn archive(
    which: Which,
    mods: &[Mod],
    archives: &[Archive],
    files: &HashMap<String, (usize, usize)>,
    chosen: Vec<(String, String)>,
) -> (Option<Archive>, Vec<String>) {
    let id = |own: &Mod| own.id.clone().unwrap_or_default();
    // Anno 117 has each mod itself for an option too, and lays what the player chose over what the
    // mods say (`0x14040d410`).
    let itself = mods.iter().filter(|_| which == Which::Anno117).filter_map(|own| own.id.clone());
    let options = itself
        .map(|own| (own, "true".into()))
        .chain(mods.iter().flat_map(|own| options(&id(own), own.about.as_ref())))
        .chain(chosen);
    let all = Arc::new(All {
        which,
        ids: mods.iter().filter_map(|own| own.id.clone()).collect(),
        options: options.collect(),
    });
    let mut problems = Vec::new();
    let mut found: Vec<(&str, Vec<List>)> = Vec::new();
    for (own, Own { name, path }) in
        mods.iter().flat_map(|own| own.changes.iter().map(move |list| (own, list)))
    {
        let Some(name) = target(name) else { continue };
        let list = List {
            title: own.title(),
            id: id(own),
            folder: own.folder.clone(),
            path: path.clone(),
        };
        if path.to_string_lossy().to_lowercase().ends_with(BINARY) {
            problems.push(format!("{}: {name} is no text, its changes are not made", list.title));
        } else if !files.contains_key(name) {
            problems.push(format!("{}: there is no {name} to change", list.title));
        } else if let Some(known) = found.iter_mut().find(|own| own.0 == name) {
            known.1.push(list);
        } else {
            found.push((name, vec![list]));
        }
    }
    let one = |(name, lists): (&str, Vec<List>)| {
        let (archive, entry) = files[name];
        let from = &archives[archive];
        let entry = from.entries[entry].clone();
        // The loose files of a mod are known by their numbers.
        let loose = from.loose.iter().map(|own| match own {
            Loose::File(own) => Loose::File(own.clone()),
            Loose::Changed(_) => unreachable!("there is only one of them, and this makes it"),
        });
        let archive = Archive {
            name: from.name.clone(),
            path: from.path.clone(),
            entries: Vec::new(),
            loose: loose.collect(),
        };
        Changed { entry, archive, lists, all: all.clone(), made: OnceLock::new() }
    };
    let changed: Vec<Changed> = found.into_iter().map(one).collect();
    if changed.is_empty() {
        return (None, problems);
    }
    let entries = changed.iter().enumerate().map(|(at, own)| {
        Entry::loose(own.name().to_lowercase(), at, own.entry.size, own.entry.time)
    });
    let archive = Archive {
        name: "changed by mods".into(),
        path: PathBuf::new(),
        entries: entries.collect(),
        loose: changed.into_iter().map(|own| Loose::Changed(Box::new(own))).collect(),
    };
    (Some(archive), problems)
}

impl Game {
    /// The files that mods change here.
    pub fn changed(&self) -> impl Iterator<Item = &Changed> {
        self.archives().iter().flat_map(|own| &own.loose).filter_map(|own| match own {
            Loose::Changed(own) => Some(&**own),
            Loose::File(_) => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{Reading, Wanted, entries};
    use crate::build_menu::{Entries, Kind, Menu};
    use crate::catalogue::{Catalogue, Thing};
    use crate::mods;
    use std::collections::BTreeMap;
    use std::time::Instant;

    #[test]
    #[ignore = "needs the games, and mods in them"]
    fn the_installed_mods_change_what_they_say() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let folder = std::path::Path::new(folder);
            let plain = Game::open(folder).unwrap();
            let game = Game::open_with(folder, &[mods::place(folder)]).unwrap();
            game.mods().iter().for_each(|own| println!("{}", own.title()));
            game.undone().iter().for_each(|own| println!("UNDONE {own}"));
            let mut made = 0;
            for own in game.changed() {
                let start = Instant::now();
                let told = own.told().unwrap_or_else(|why| panic!("{}: {why}", own.name()));
                let count = told.iter().map(|own| own.1.made).sum::<usize>();
                let unmet = told.iter().map(|own| own.1.unmet).sum::<usize>();
                let took = start.elapsed().as_millis();
                println!("{}: {count} made, {unmet} wait, {took} ms", own.name());
                for (title, own) in told {
                    own.problems.iter().for_each(|own| println!("  {title}: {own}"));
                }
                made += count;
                let name = own.name().to_lowercase();
                let bytes = game.bytes(&name).unwrap();
                Tree::read(bytes.clone()).unwrap();
                let same = game.all(|own| own == name).pop().unwrap().1.unwrap();
                assert!(bytes == same && (count == 0 || bytes != plain.bytes(&name).unwrap()));
                if name.ends_with("/assets.xml") {
                    let count = |own: &[u8]| {
                        let wanted = Wanted::new(b"", b"").unwrap();
                        entries(own, &wanted, Reading::Bytes).unwrap().len()
                    };
                    let counts = [count(&plain.bytes(&name).unwrap()), count(&bytes)];
                    println!("  assets: {} before, {} now", counts[0], counts[1]);
                    assert!(counts[1] >= counts[0]);
                }
            }
            assert!(made > 0);
        }
    }

    /// ANNO_MODS: folders or .zip files, `;` between them, each alone over the game of ANNO_GAMES that knows
    /// more of it: what it changes, what is not understood, and what new things stand in the list then.
    #[test]
    #[ignore = "needs the games, and mods in ANNO_MODS"]
    fn what_each_mod_of_a_set_does() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        for own in std::env::var("ANNO_MODS").unwrap().split(';').map(std::path::PathBuf::from) {
            println!("== {}", own.file_name().unwrap_or_default().display());
            for folder in games.split(';').map(std::path::Path::new) {
                let game = match Game::open_with(folder, std::slice::from_ref(&own)) {
                    Ok(game) => game,
                    Err(why) => {
                        println!("  {:?}: NOT OPENED: {why}", Game::open(folder).unwrap().which);
                        continue;
                    }
                };
                let (mut made, mut unmet, mut wrong) = (0, 0, Vec::new());
                for own in game.changed() {
                    match own.told() {
                        Ok(told) => told.iter().for_each(|(_, own)| {
                            made += own.made;
                            unmet += own.unmet;
                            wrong.extend(own.problems.iter().cloned());
                        }),
                        Err(why) => wrong.push(format!("{}: {why}", own.name())),
                    }
                }
                let files: usize = game.mods().iter().map(|own| own.files.len()).sum();
                let lists: usize = game.mods().iter().map(|own| own.changes.len()).sum();
                println!(
                    "  {:?}: {} mod(s), {files} files, {lists} lists, {made} made, {unmet} wait, \
                     {} not understood",
                    game.which,
                    game.mods().len(),
                    wrong.len()
                );
                let said = game.mods().iter().flat_map(|own| &own.problems);
                said.chain(&wrong).for_each(|own| println!("    ! {own}"));
                game.undone().iter().for_each(|own| println!("    UNDONE {own}"));
                if made == 0 {
                    continue;
                }
                let guids = |game: &Game| -> BTreeMap<i64, (String, Vec<String>)> {
                    let all = Catalogue::read(game).unwrap();
                    let named = |own: crate::catalogue::Thing| {
                        let what = (format!("{} / {}", own.group, own.name), own.files);
                        own.guids.into_iter().map(move |guid| (guid, what.clone()))
                    };
                    all.things.into_iter().flat_map(named).collect()
                };
                let (had, has) = (guids(&Game::open(folder).unwrap()), guids(&game));
                let new: Vec<_> = has.iter().filter(|own| !had.contains_key(own.0)).collect();
                println!("    in the list: {} numbers, {} new", has.len(), new.len());
                for (guid, (name, files)) in new.iter().take(60) {
                    println!("      {guid} {name}: {} files, {:?}", files.len(), files.first());
                }
            }
        }
    }

    /// A building that a mod brings: made after one of the game's, with its own number,
    /// name and .cfg.
    #[test]
    #[ignore = "needs the games"]
    fn a_new_building_has_a_name_and_a_place() {
        let folder = |which: Which| {
            let games = std::env::var("ANNO_GAMES").unwrap();
            let is_it = |own: &&str| crate::which::which(own.as_ref()) == Some(which);
            PathBuf::from(games.split(';').find(is_it).unwrap())
        };
        for which in [Which::Anno1800, Which::Anno117] {
            let folder = folder(which);
            let plain = Game::open(&folder).unwrap();
            let known = Catalogue::read(&plain).unwrap();
            let sources = crate::catalogue::sources(which);
            let assets = plain.bytes(sources.assets).unwrap();
            let wanted = Wanted::new(b"", b"<Building>\n<Cost>").unwrap();
            // The first building that shows one .cfg.
            let (own, thing) = entries(&assets, &wanted, Reading::Bytes)
                .unwrap()
                .into_iter()
                .filter(|own| own.tags == 3)
                .find_map(|own| {
                    let is_it =
                        |thing: &&Thing| thing.guids == [own.guid] && thing.files.len() == 1;
                    known.things.iter().find(is_it).map(|thing| (own, thing))
                })
                .unwrap();
            let text = String::from_utf8_lossy(&assets[own.start as usize..own.end as usize]);
            let number = own.guid.to_string();
            let made = text
                .replacen(&format!("<GUID>{number}<"), "<GUID>1999999999<", 1)
                .replace(&thing.files[0], "data/tried/hut.cfg");
            assert!(text != made && made.contains("data/tried/hut.cfg"), "{}", thing.name);
            let place = std::env::temp_dir().join(format!("anno_new_{}", std::process::id()));
            let writes = |name: &str, bytes: &[u8]| {
                let to = place.join(name);
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::write(to, bytes).unwrap();
            };
            writes("modinfo.json", b"{\"ModID\": \"tried\"}");
            writes("data/tried/hut.cfg", &plain.bytes(&thing.files[0]).unwrap());
            let (asset, name) = match which {
                Which::Anno1800 => (
                    format!(
                        "<ModOp Type='addNextSibling' GUID='{number}'><Asset>{made}</Asset></ModOp>\
                        <ModOp Type='merge' GUID='1999999999' Path='/Values/Text'><Text>\
                        <TextOverride>1999999998</TextOverride></Text></ModOp>"
                    ),
                    "<ModOp Type='add' Path='/TextExport/Texts'><Text><GUID>1999999998</GUID>\
                        <Text>Tried Hut</Text></Text></ModOp>",
                ),
                Which::Anno117 => (
                    format!(
                        "<Asset>{made}</Asset><ModOp GUID='1999999999' Merge='Text'><Text>\
                        <OasisId>1999999998</OasisId></Text></ModOp>"
                    ),
                    "<ModOp Add='/TextExport/Texts'><Text><LineId>1999999998</LineId>\
                        <Text>Tried Hut</Text></Text></ModOp>",
                ),
            };
            let list = |text: &str| format!("<ModOps>{text}</ModOps>").into_bytes();
            writes(sources.assets, &list(&asset));
            writes(sources.texts, &list(name));
            let game = Game::open_with(&folder, std::slice::from_ref(&place)).unwrap();
            let all = Catalogue::read(&game).unwrap();
            std::fs::remove_dir_all(&place).unwrap();
            for own in game.changed() {
                println!("{}: {:?}", own.name(), own.told().unwrap());
            }
            assert_eq!(all.assets_of("data/tried/hut.cfg"), [1_999_999_999]);
            let found = all.find("Tried Hut");
            println!("{which:?}: {} -> {found:?}", thing.name);
            assert!(found.iter().any(|own| own.guids.contains(&1_999_999_999)));
            assert_eq!(all.things.len(), known.things.len() + 1);
        }
    }

    fn adds(to: &mut BTreeMap<(String, i64), String>, region: &str, own: &Entries) {
        to.insert((region.into(), own.own.guid), own.own.name.clone());
        if let Kind::Category(below) = &own.kind {
            below.iter().for_each(|own| adds(to, region, own));
        }
    }

    #[test]
    #[ignore = "needs the games, and mods in them"]
    fn what_the_installed_mods_bring_has_names() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let folder = std::path::Path::new(folder);
            let known = Catalogue::read(&Game::open(folder).unwrap()).unwrap();
            let game = Game::open_with(folder, &[mods::place(folder)]).unwrap();
            let all = Catalogue::read(&game).unwrap();
            let had: HashSet<(&str, &str)> =
                known.things.iter().map(|own| (own.name.as_str(), own.group.as_str())).collect();
            println!(
                "{}: {} things, {} now",
                folder.display(),
                known.things.len(),
                all.things.len()
            );
            for own in all.things.iter().filter(|own| !had.contains(&(&own.name, &own.group))) {
                println!("  {} / {}: {:?} {:?}", own.group, own.name, own.guids, own.files);
            }
            let menu = |game: &Game| {
                let menu = Menu::read(game).unwrap();
                let mut all = BTreeMap::new();
                for region in &menu.regions {
                    let places = region.lists.iter().flat_map(|own| &own.entries);
                    places.for_each(|own| adds(&mut all, &region.name, own));
                }
                (all, menu.lost)
            };
            let (had, had_lost) = menu(&Game::open(folder).unwrap());
            let (has, lost) = menu(&game);
            println!(
                "menu: {} places, {} now; lost {had_lost:?}, now {lost:?}",
                had.len(),
                has.len()
            );
            for (place, name) in has.iter().filter(|own| !had.contains_key(own.0)) {
                println!("  {place:?} {name}");
            }
        }
    }
}
