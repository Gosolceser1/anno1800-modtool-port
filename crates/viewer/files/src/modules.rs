//! What belongs to a building besides itself: the fields of a farm, the wings of the Palace, the
//! enclosures of a zoo, silos and tractors. Both games, each by its own assets.xml.
//!
//! An asset with `ModuleOwner` lists what a player may build for it (`ConstructionOptions`), one
//! more (`AdditionalModule`) and, in Anno 1800, one for fertilizer (`FertilizerModuleData`). Each
//! of these has a kind (`BuildingModule/ModuleType`), and the owner a limit for each kind
//! (`ModuleLimits/<kind>/Limit`). What nobody says stands in the template, then in properties.xml:
//! there the kind is `Main` and the limit of the last two is 1.
//!
//! In Anno 1800 an item for a zoo, museum or garden puts a filled enclosure where an empty one was
//! (`CultureUpgrade/ChangeModule`); the filled one names the empty one (`Building/PickingAsset`), all
//! 145 of them, counted 2026-12-28. Which item fits into which building is not looked up.
//!
//! Not said by the data, so told as such: how many wings a palace may have.
use std::collections::{HashMap, HashSet};

use crate::catalogue::sources;
use crate::cfg::{Node, resolved};
use crate::field_looks::Built;
use crate::game::{Game, Which};
use crate::inherited::{Assets, default, defaults, usual};
use crate::plans::memmem;
use crate::ships::{down, merged};

const OWNER: &str = "moduleowner";
const MODULE: &str = "buildingmodule";
const KIND: &str = "moduletype";
/// Anno 1800, "BuildmodeFeature": its `GuidVariationLists`.
const BUILD_MODE: i64 = 142_880;
const CHANGES: &str = "<ChangeModule>";

/// Something that is built for another building.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Module {
    pub guid: i64,
    /// What assets.xml calls it; what the game shows is in the catalogue, if it has it.
    pub name: String,
    /// Which limit of the owner counts it.
    pub kind: String,
    /// All looks that its asset names, in its order: a variation is a place in here.
    pub looks: Vec<String>,
    /// Those that are shipped: of these the game takes one for each.
    pub files: Vec<String>,
    /// Looks that its asset names and no archive has, and folders in which no piece is.
    pub lost: Vec<String>,
    /// Anno 117: its asset names a folder of pieces instead (`Polygon/Path`); `files` are those.
    pub folder: Option<String>,
    /// Anno 117: those pieces lie along a direction (`Polygon/IsDirected`, 0x14276f3c0): rows, a pattern of stones. The
    /// game then goes by its table for them, which asks for a file of its own where it else turns another one (0x142637b0a),
    /// and by a second folder for slantwise. 7 assets say so: fields of grapes and of lavender, and grounds.
    pub is_directed: bool,
    /// Anno 117: its pieces when its rows were laid slantwise (`Polygon/PathDiagonal`), in the order of their names. Only
    /// with `is_directed`: the game asks for them then alone (0x1438c8126), and else takes the others.
    pub diagonal: Vec<String>,
    /// Anno 1800: what an item can make of it, by number: `Owners::filled`.
    pub becomes: Vec<i64>,
    /// It is not among those that are chosen to be built (`ConstructionOptions`): it is added once.
    pub is_added: bool,
    /// How it is built, for its looks and turns (`field_looks`).
    pub built: Built,
}

/// A building that has modules.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Owner {
    pub guid: i64,
    pub name: String,
    pub files: Vec<String>,
    /// By the kind of the module, in small letters.
    pub limits: HashMap<String, u32>,
    /// In the order of assets.xml: what is built for it, then what is added once.
    pub modules: Vec<Module>,
    /// `ModuleBuildRadius`, in tiles, as it stands there; 0 sets none. How each game counts it:
    /// `placement`. None: not said.
    pub radius: Option<f64>,
}

impl Owner {
    /// The modules by their limit, those of one kind together. None: the data names no limit.
    pub fn by_limit(&self) -> Vec<(Option<u32>, Vec<&Module>)> {
        let mut found: Vec<(&str, Vec<&Module>)> = Vec::new();
        for own in &self.modules {
            match found.iter_mut().find(|known| known.0 == own.kind) {
                Some(known) => known.1.push(own),
                None => found.push((&own.kind, vec![own])),
            }
        }
        found.into_iter().map(|(kind, all)| (self.limits.get(kind).copied(), all)).collect()
    }
}

/// All buildings that have modules, and what is in the enclosures.
#[derive(Clone, Debug, Default)]
pub struct Owners {
    pub all: Vec<Owner>,
    /// Anno 1800: the filled enclosures by their numbers.
    pub filled: HashMap<i64, Module>,
    /// Anno 117: the pieces of the fence around a drawn field or around pastures (`Polygon/FencePath`,
    /// 0x14276f3c0), by the number of what is drawn. Not there: it has none.
    pub fences: HashMap<i64, Vec<String>>,
    by_file: HashMap<String, usize>,
}

/// The numbers that stand under *name* in *node*, however deep, without 0.
pub(crate) fn numbers(node: Option<&Node>, name: &str) -> Vec<i64> {
    let mut found = Vec::new();
    if let Some(node) = node {
        crate::parts::gather(node, name, &mut found);
    }
    found.iter().filter_map(|own| own.text.trim().parse().ok()).filter(|own| *own != 0).collect()
}

/// What the assets say in one part of them, with what templates and properties.xml add.
pub(crate) struct Part {
    path: &'static str,
    pub usual: HashMap<String, Node>,
    default: Option<Node>,
}

impl Part {
    pub fn new(path: &'static str, game: &Game, all: &Node) -> Result<Self, String> {
        let usual = usual(game, &[path]).ok_or("the templates are not readable")?;
        Ok(Self { path, usual, default: default(all, "defaultvalues", path).cloned() })
    }

    pub fn of(&self, assets: &mut Assets, line: &[i64]) -> Option<Node> {
        let own = assets.whole(line, &[self.path], &self.usual);
        merged(self.default.as_ref(), own.as_ref())
    }
}

pub(crate) fn name(assets: &mut Assets, guid: i64) -> String {
    let own = assets.node(guid).and_then(|own| down(own, &["values", "standard", "name"]));
    own.map(|own| own.text.trim().to_owned()).unwrap_or_default()
}

/// The pieces that lie in the *folder* itself.
fn pieces_in(folder: &str, game: &Game) -> Vec<String> {
    let is_piece = |own: &&str| {
        let rest = own.strip_prefix(folder);
        rest.is_some_and(|own| own.ends_with(".cfg") && !own.contains('/'))
    };
    let mut found: Vec<String> = game.names().filter(is_piece).map(String::from).collect();
    found.sort_unstable();
    found
}

/// What is asked of every module.
struct Says {
    module: Part,
    building: Part,
    /// Anno 1800: the lists of what a player goes through with the key for the next look.
    lists: Vec<Vec<i64>>,
}

impl Says {
    fn new(game: &Game, all: &Node, assets: &mut Assets) -> Result<Self, String> {
        let module = Part::new(MODULE, game, all)?;
        let building = Part::new("building", game, all)?;
        if game.which != Which::Anno1800 {
            return Ok(Self { module, building, lists: Vec::new() });
        }
        let lists = assets.node(BUILD_MODE).and_then(|own| {
            let own = down(own, &["values", "buildmodefeature", "guidvariationlists"])?;
            Some(own.children.iter().map(|own| numbers(Some(own), "guid")).collect())
        });
        let lists = lists.ok_or("the lists of what is built instead are not readable")?;
        Ok(Self { module, building, lists })
    }
}

fn module(assets: &mut Assets, guid: i64, says: &Says, game: &Game) -> Module {
    let line = assets.line(guid);
    let own = says.module.of(assets, &line);
    let kind = own.as_ref().map(|own| own.value(KIND).trim().to_lowercase());
    let building = says.building.of(assets, &line);
    let built = Built::of(game.which, building.as_ref(), own.as_ref(), &says.lists, guid);
    let looks = assets.looks(&line).into_iter().next().unwrap_or_default();
    let named = looks.iter().filter(|own| !own.is_empty()).cloned();
    let (mut files, mut lost): (Vec<_>, Vec<_>) = named.partition(|own| game.has(own));
    let path = |own: &Node| {
        let own = down(own, &["values", "polygon", "path"]).map(|own| own.text.trim());
        own.filter(|own| !own.is_empty()).map(|own| resolved("", own)).into_iter().collect()
    };
    let folder = assets.first(&line, path).into_iter().next();
    let directed = |own: &Node| {
        let own = down(own, &["values", "polygon", "isdirected"]).map(|own| own.text.trim());
        own.filter(|own| !own.is_empty()).map(|own| own.to_owned()).into_iter().collect()
    };
    let is_directed = assets.first(&line, directed).first().is_some_and(|own| own == "1");
    let slantwise = |own: &Node| {
        let own = down(own, &["values", "polygon", "pathdiagonal"]).map(|own| own.text.trim());
        own.filter(|own| !own.is_empty()).map(|own| resolved("", own)).into_iter().collect()
    };
    let slantwise = assets.first(&line, slantwise).into_iter().next().filter(|_| is_directed);
    let mut all = |folder: &Option<String>| {
        let Some(folder) = folder else { return Vec::new() };
        let found = pieces_in(&format!("{}/", folder.trim_end_matches('/')), game);
        if found.is_empty() {
            lost.push(folder.clone());
        }
        found
    };
    let diagonal = all(&slantwise);
    files.extend(all(&folder));
    let (name, kind) = (name(assets, guid), kind.unwrap_or_default());
    Module {
        guid,
        name,
        kind,
        looks,
        files,
        lost,
        folder,
        is_directed,
        diagonal,
        built,
        ..Module::default()
    }
}

/// The building or module *guid* by itself, and after it those that the key for the next look goes on to
/// (`Built::instead`), in the order of the game. Reads assets.xml: slow, never while somebody waits.
pub fn pieces(game: &Game, guid: i64) -> Result<Vec<Module>, String> {
    let from = sources(game.which);
    let text = game.bytes(from.assets)?;
    let fails = |path: &str| format!("{path}: not readable");
    let mut assets =
        Assets::read(&text, b"<ModuleOwner>\n<ModuleOwner />").ok_or_else(|| fails(from.assets))?;
    let all = defaults(game).ok_or_else(|| fails(from.properties))?;
    let says = Says::new(game, &all, &mut assets)?;
    let first = module(&mut assets, guid, &says, game);
    let mut after = first.built.instead.clone();
    let at = after.iter().position(|own| *own == guid);
    after.rotate_left(at.unwrap_or(0));
    after.retain(|own| *own != guid);
    let rest = after.into_iter().map(|own| module(&mut assets, own, &says, game));
    Ok(std::iter::once(first).chain(rest.collect::<Vec<_>>()).collect())
}

/// The fences of a *module*: its own, and that of the ground it stands on (`Blocking/GroundPolygonAsset`).
fn fences(assets: &mut Assets, module: i64, game: &Game) -> Vec<(i64, Vec<String>)> {
    let line = assets.line(module);
    let ground = |own: &Node| numbers(own.child("values"), "groundpolygonasset");
    let ground = assets.first(&line, ground).first().copied();
    let path = |own: &Node| {
        let own = down(own, &["values", "polygon", "fencepath"]).map(|own| own.text.trim());
        own.filter(|own| !own.is_empty()).map(|own| resolved("", own)).into_iter().collect()
    };
    let mut found = Vec::new();
    for own in [Some(module), ground].into_iter().flatten() {
        let line = assets.line(own);
        if let Some(folder) = assets.first(&line, path).into_iter().next() {
            found.push((own, pieces_in(&format!("{}/", folder.trim_end_matches('/')), game)));
        }
    }
    found
}

/// What items make of enclosures, in the order of the *text* of assets.xml, each once.
fn changed(text: &[u8]) -> Vec<i64> {
    let (mut found, mut rest) = (Vec::new(), text);
    while let Some(at) = memmem(rest, CHANGES.as_bytes()) {
        rest = &rest[at + CHANGES.len()..];
        let digits = rest.iter().take_while(|own| own.is_ascii_digit()).count();
        let own = std::str::from_utf8(&rest[..digits]).ok().and_then(|own| own.parse().ok());
        found.extend(own.filter(|own| *own != 0 && !found.contains(own)));
    }
    found
}

impl Owners {
    pub fn read(game: &Game) -> Result<Self, String> {
        let from = sources(game.which);
        let text = game.bytes(from.assets)?;
        let fails = || format!("{}: not readable", from.assets);
        let mut assets =
            Assets::read(&text, b"<ModuleOwner>\n<ModuleOwner />").ok_or_else(fails)?;
        let all = defaults(game).ok_or_else(|| format!("{}: not readable", from.properties))?;
        let (owner, own) = (Part::new(OWNER, game, &all)?, Says::new(game, &all, &mut assets)?);
        let mut known: HashMap<i64, Module> = HashMap::new();
        let mut found = Self::default();
        let mut becomes: HashMap<i64, Vec<i64>> = HashMap::new();
        let changed = if game.which == Which::Anno1800 { changed(&text) } else { Vec::new() };
        for guid in changed {
            let line = assets.line(guid);
            let empty = |own: &Node| numbers(own.child("values"), "pickingasset");
            if let Some(&empty) = assets.first(&line, empty).first() {
                becomes.entry(empty).or_default().push(guid);
                found.filled.insert(guid, module(&mut assets, guid, &own, game));
            }
        }
        for line in assets.with_tag() {
            let Some(says) = owner.of(&mut assets, &line) else { continue };
            let mut seen = HashSet::new();
            let mut guids = numbers(says.child("constructionoptions"), "moduleguid");
            let chosen: HashSet<i64> = guids.iter().copied().collect();
            let once = says.children.iter().filter(|own| own.name == "additionalmodule");
            guids.extend(once.filter_map(|own| own.text.trim().parse::<i64>().ok()));
            guids.extend(numbers(says.child("fertilizermoduledata"), "module"));
            guids.retain(|own| *own != 0 && seen.insert(*own));
            let limits = says.child("modulelimits").into_iter().flat_map(|own| &own.children);
            let limit =
                |own: &Node| Some((own.name.clone(), own.value("limit").trim().parse().ok()?));
            let mut modules = Vec::new();
            for guid in guids {
                let new = || {
                    let mut own = module(&mut assets, guid, &own, game);
                    own.becomes = becomes.remove(&guid).unwrap_or_default();
                    if game.which == Which::Anno117 {
                        found.fences.extend(fences(&mut assets, guid, game));
                    }
                    own
                };
                let own = known.entry(guid).or_insert_with(new).clone();
                modules.push(Module { is_added: !chosen.contains(&guid), ..own });
            }
            if modules.is_empty() {
                continue; // settings of the game that only have such a part
            }
            let looks = assets.looks(&line).into_iter().flatten().filter(|own| game.has(own));
            let files: Vec<String> = looks.collect();
            for file in &files {
                found.by_file.entry(file.clone()).or_insert(found.all.len());
            }
            found.all.push(Owner {
                guid: line[0],
                name: name(&mut assets, line[0]),
                files,
                limits: limits.filter_map(limit).collect(),
                modules,
                radius: says.number("modulebuildradius"),
            });
        }
        Ok(found)
    }

    /// The first that shows the file *cfg*, or the file under data/ that this one is a copy of.
    pub fn of(&self, cfg: &str) -> Option<&Owner> {
        let cfg = cfg.to_lowercase();
        let from = || self.by_file.get(&format!("data/{}", cfg.strip_prefix("shared/")?));
        self.by_file.get(&cfg).or_else(from).map(|&own| &self.all[own])
    }

    /// The building with this number.
    pub fn numbered(&self, guid: i64) -> Option<&Owner> {
        self.all.iter().find(|own| own.guid == guid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Which;

    fn module_of(guid: i64, kind: &str) -> Module {
        Module { guid, kind: kind.into(), ..Module::default() }
    }

    #[test]
    fn modules_of_a_kind_share_a_limit() {
        let own = Owner {
            limits: [("main".to_owned(), 5), ("connector".to_owned(), 500)].into(),
            modules: vec![module_of(1, "main"), module_of(2, "connector"), module_of(3, "main")],
            ..Owner::default()
        };
        let guids =
            |own: (Option<u32>, Vec<&Module>)| (own.0, own.1.iter().map(|own| own.guid).collect());
        let found: Vec<(Option<u32>, Vec<i64>)> = own.by_limit().into_iter().map(guids).collect();
        assert_eq!(found, [(Some(5), vec![1, 3]), (Some(500), vec![2])]);
        let palace = Owner { modules: vec![module_of(1, "palace")], ..Owner::default() };
        assert_eq!(palace.by_limit()[0].0, None);
    }

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn every_owner_of_both_games_has_modules() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let clock = std::time::Instant::now();
            let own = Owners::read(&game).unwrap();
            println!("read in {:.2} s", clock.elapsed().as_secs_f64());
            let modules: HashMap<i64, &Module> =
                own.all.iter().flat_map(|own| &own.modules).map(|own| (own.guid, own)).collect();
            println!("{:?}: {} owners, {} modules", game.which, own.all.len(), modules.len());
            let filled: usize = modules.values().map(|own| own.becomes.len()).sum();
            assert_eq!(filled, own.filled.len());
            assert!(own.filled.values().all(|own| !own.files.is_empty()));
            println!("  {filled} filled enclosures");
            let none = own.all.iter().filter(|own| own.files.is_empty());
            none.for_each(|own| println!("  has no file itself: {} {}", own.guid, own.name));
            for own in modules.values().filter(|own| own.files.is_empty() || !own.lost.is_empty()) {
                println!(
                    "  module {} {}: {} files, lost {:?}",
                    own.guid,
                    own.name,
                    own.files.len(),
                    own.lost
                );
            }
            for own in &own.all {
                for (limit, all) in own.by_limit() {
                    let all: Vec<_> = all.iter().map(|own| (&own.name, own.files.len())).collect();
                    println!("  {} {}: {limit:?} {all:?}", own.guid, own.name);
                }
            }
            let expected = if game.which == Which::Anno1800 { 61 } else { 45 };
            assert_eq!(own.all.len(), expected);
        }
    }
}
