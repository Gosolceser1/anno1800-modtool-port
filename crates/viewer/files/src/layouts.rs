//! Farms with their fields, as the games ship them: where a building stands with its modules, in
//! the makers' own arrangement. Nothing is laid out here.
//!
//! Three sources, counted 2026-12-28:
//! - Anno 1800, the stamps every player starts with (`data/config/defaultstamp`): `BuildingInfo`
//!   has a building in each entry, those of one farm with the same `ComplexOwnerID`; 0 names none.
//! - Anno 117, the three saved cities of its own benchmark (`.a8s`).
//! - Anno 1800, the finished islands of the scenarios (`gamedata.data` in a map).
//!
//! In a city and on an island each object has a number (`ID`). A building tells its modules in
//! `ModuleOwner/BinArray`: whole numbers of 8 bytes, the first as it is, each further one as the
//! step from the one before, less 1; the last is not a module. This was read from the data: so
//! taken, each of the 612 modules of `scenario03_l_04` and of the 1353 of the three cities is
//! named by a building, and no number leads nowhere. The fields of Anno 117 with a drawn border
//! are the other way round: each names its building (`Polygons/ModuleOwner/ObjectID`).
//!
//! `Direction` turns against the quaternion beside it: `Mesh/Orientation` is (0, -sin(d/2), 0,
//! cos(d/2)). That holds for every upright object of the maps that has both, in each game on its
//! own (the test counts them). The stamps have `Dir` alone, which turns the same way: Anno 1800
//! 0x140b45af0 to 0x140b45bc1 (read 2026-12-28) puts down what a stamp holds, with a = the turn it
//! is laid with: place (x cos a - z sin a, x sin a + z cos a) + the stamp's own + 0.5 of a tile,
//! turn a + `Dir`, brought to the next quarter: floor((turn + pi/4) / (pi/2)) pi/2. All that a
//! farm of the stamps has stands by quarters already (the test looks), so we round nothing.
//! Found again by the tag `Dir`.
//!
//! `Variation` is the place in the list of looks of the asset, from 0. Who asks an asset for its
//! look takes that entry, and with a number past the end the rest of dividing by their count: Anno
//! 1800 0x140ca60e0, Anno 117 0x143794ac0 (read 2026-12-28), without a sign. A
//! skin has a list of its own; there we do not know it.
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use crate::archive::inside;
use crate::filedb::{Entry, Held, Met, bytes, child, read, visit};
use crate::game::{Game, Which};
use crate::inflate::inflate_all;
use crate::modules::{Owner, Owners};

const STAMPS: &str = "data/config/defaultstamp/";
const MAP: &str = ".a7m";
const MAP_DATA: &str = "gamedata.data";
const CITY: &str = ".a8s";
const CITY_DATA: &str = "data.a7s";
/// So many bits of the grid of a drawn field are one tile, side by side: a tile has four parts.
/// Each field says its own border too, and is only taken if that fits.
const PARTS: f32 = 4.0;
/// The lists of what stands on a map.
const OBJECTS: &str = "objects";
const POLYGONS: &str = "Polygons";
/// How a document ends that lies in the bytes of another.
const DOCUMENT: [u8; 8] = [8, 0, 0, 0, 0xfd, 0xff, 0xff, 0xff];

/// A module where it was put.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placed {
    pub guid: i64,
    /// Which of its looks: the place in `Module::looks`.
    pub variation: usize,
    /// From the building to it, in the directions of the map. Stamps have no height: 0.
    pub place: [f32; 3],
    /// Its `Direction` on the map, in radians.
    pub turn: f32,
}

/// Anno 117: a field with a drawn border, as the grid that says which parts of which tiles it
/// covers. What the game puts on it is not in the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    pub guid: i64,
    /// From the building to the first corner of the grid, x and z of the map.
    pub corner: [f32; 2],
    /// Parts in a row (four for each tile) and rows (one for each).
    pub size: [usize; 2],
    pub covers: Vec<bool>,
    /// The fence around the pastures of a building (`Blocking/GroundPolygonAsset` of its modules),
    /// and no module itself.
    pub is_fence: bool,
    /// Anno 117: its rows were laid slantwise (`IsDiagonal`, read into +0x79 at 0x142c760e1).
    pub is_diagonal: bool,
}

/// One building with what was built for it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub owner: i64,
    /// The file of the game it is from.
    pub from: String,
    /// Where the building stands on its map; in a stamp, from the middle of the stamp.
    pub stands: [f32; 3],
    /// The `Direction` of the building itself.
    pub turn: f32,
    pub placed: Vec<Placed>,
    pub drawn: Vec<Drawn>,
}

impl Layout {
    /// The .cfg of a module. None: that look is not shipped.
    pub fn file<'a>(&self, owners: &'a Owners, own: &Placed) -> Option<&'a str> {
        let known = owners.numbered(self.owner)?.modules.iter().find(|one| one.guid == own.guid);
        let known = known.or_else(|| owners.filled.get(&own.guid))?;
        let look = known.looks.get(own.variation.checked_rem(known.looks.len())?)?;
        known.files.contains(look).then_some(look)
    }

    /// A place beside the building as the building itself sees it: for a view that shows the
    /// building unturned.
    pub fn seen(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let (sin, cos) = self.turn.sin_cos();
        [x * cos + z * sin, y, z * cos - x * sin]
    }

    /// The place and `Direction` of a module for such a view.
    pub fn beside(&self, own: &Placed) -> ([f32; 3], f32) {
        (self.seen(own.place), (own.turn - self.turn).rem_euclid(std::f32::consts::TAU))
    }
}

/// All layouts of a game, each source read when it is first asked for.
#[derive(Debug, Default)]
pub struct Layouts {
    sources: [OnceLock<Vec<Layout>>; 3],
}

impl Layouts {
    /// The layouts of the buildings that show the file *cfg*, from the first source that has any.
    /// Takes up to 2 seconds the first time: the cities are 100 MB each.
    pub fn of(&self, game: &Game, owners: &Owners, cfg: &str) -> Vec<&Layout> {
        let Some(first) = owners.of(cfg) else { return Vec::new() };
        // A scenario has buildings of its own that look like those of the game.
        let shows = |own: &&Owner| own.files.iter().any(|own| first.files.contains(own));
        let same: Vec<i64> = owners.all.iter().filter(shows).map(|own| own.guid).collect();
        let read = [stamps, cities, islands];
        let own = self.sources.iter().zip(read).map(|(own, read)| {
            let all = own.get_or_init(|| read(game, owners));
            all.iter().filter(|own| same.contains(&own.owner)).collect::<Vec<_>>()
        });
        own.into_iter().find(|own| !own.is_empty()).unwrap_or_default()
    }
}

fn number(raw: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(raw.try_into().ok()?))
}

fn guid(node: &[Entry], name: &str) -> Option<i64> {
    Some(u32::from_le_bytes(bytes(node, name)?.try_into().ok()?).into())
}

/// The format leaves out what is 0.
fn small(node: &[Entry], name: &str) -> usize {
    guid(node, name).and_then(|own| own.try_into().ok()).unwrap_or(0)
}

fn floats<const N: usize>(node: &[Entry], name: &str) -> Option<[f32; N]> {
    let raw = bytes(node, name)?;
    let mut all = raw.as_chunks().0.iter().map(|own| f32::from_le_bytes(*own));
    let found = std::array::from_fn(|_| all.next().unwrap_or(f32::NAN));
    (raw.len() == 4 * N).then_some(found)
}

/// Whole tiles of the map.
fn tiles<const N: usize>(node: &[Entry], name: &str) -> Option<[f32; N]> {
    let raw = bytes(node, name)?.as_chunks().0.iter();
    let all = raw.map(|own| i32::from_le_bytes(*own) as f32);
    all.collect::<Vec<_>>().try_into().ok()
}

fn turn(node: &[Entry], name: &str) -> f32 {
    floats::<1>(node, name).map_or(0.0, |[own]| own)
}

/// The entries of a list.
fn entries<'t, 'a>(node: &'t [Entry<'a>]) -> impl Iterator<Item = &'t [Entry<'a>]> {
    node.iter().filter_map(|own| match &own.held {
        Held::Nodes(own) => Some(&own[..]),
        Held::Bytes(_) => None,
    })
}

/// The numbers of the modules in a `BinArray`.
fn steps(raw: &[u8]) -> Vec<u64> {
    let mut all = raw.as_chunks().0.iter().map(|own| u64::from_le_bytes(*own));
    let mut found: Vec<u64> = all.next().into_iter().collect();
    for step in all {
        let last = found[found.len() - 1];
        found.push(last.wrapping_add(1).wrapping_add(step));
    }
    found.pop();
    found
}

/// An object of a map, with what is needed of it.
#[derive(Debug)]
struct Object {
    guid: i64,
    variation: usize,
    place: [f32; 3],
    turn: f32,
    modules: Vec<u64>,
}

/// What stands on a map, however deep its documents lie in each other.
#[derive(Debug, Default)]
struct Standing {
    objects: HashMap<u64, Object>,
    /// Numbers that a second object has too; then nobody can say who is meant.
    double: usize,
    /// The building of each field with a drawn border; its corner is that of the map.
    drawn: Vec<(u64, Drawn)>,
    /// `Direction` and `Mesh/Orientation` of the objects that have both.
    #[cfg(test)]
    turned: Vec<(f32, [f32; 4])>,
}

impl Standing {
    /// None: *data* is no such document.
    fn visit(&mut self, data: &[u8]) -> Option<()> {
        visit(data, &[OBJECTS, POLYGONS], |met| match met {
            Met::One(OBJECTS, own) => self.object(own),
            Met::One(_, own) => self.polygon(own),
            Met::Bytes(own) if own.len() > 16 && own.ends_with(&DOCUMENT) => _ = self.visit(own),
            Met::Bytes(_) => {}
        })
    }

    fn object(&mut self, node: &[Entry]) {
        let id = bytes(node, "ID").and_then(number);
        let (Some(guid), Some(id), Some(place)) =
            (guid(node, "guid"), id, floats::<3>(node, "Position"))
        else {
            return;
        };
        let modules = child(node, "ModuleOwner").and_then(|own| bytes(own, "BinArray"));
        let turn = turn(node, "Direction");
        #[cfg(test)]
        if let Some(own) = child(node, "Mesh").and_then(|own| floats::<4>(own, "Orientation")) {
            self.turned.push((turn, own));
        }
        let modules = modules.map(steps).unwrap_or_default();
        let variation = small(node, "Variation");
        let own = Object { guid, variation, place, turn, modules };
        self.double += usize::from(self.objects.insert(id, own).is_some());
    }

    fn polygon(&mut self, node: &[Entry]) {
        let owner = || child(node, "ModuleOwner").and_then(|own| number(bytes(own, "ObjectID")?));
        let found = || {
            let (grid, guid) = (child(node, "SubTilesGrid")?, guid(node, "GUID")?);
            let [x, z] = tiles(grid, "GridOriginWS")?;
            let grid = child(child(grid, "Grid")?, "grid")?;
            let size = [small(grid, "x"), small(grid, "y")];
            let bits = bytes(grid, "bits")?;
            // Each row begins with a new number of 64 bits.
            let row = size[0].div_ceil(64) * 8;
            if row * size[1] != bits.len() {
                return None;
            }
            let bit = |x: usize, z: usize| bits[z * row + x / 8] >> (x % 8) & 1 == 1;
            let row = |z: usize| (0..size[0]).map(move |x| bit(x, z));
            let covers: Vec<bool> = (0..size[1]).flat_map(row).collect();
            // The file says both in another way too.
            let ends = [x + size[0] as f32 / PARTS, z + size[1] as f32];
            let count = covers.iter().filter(|own| **own).count();
            let fits = tiles(node, "BoundingRectWS")? == [x, z, ends[0], ends[1]]
                && count == small(node, "SubTileCount");
            let is_diagonal = bytes(node, "IsDiagonal")
                .is_some_and(|own| own.first().is_some_and(|own| *own != 0));
            let own = Drawn { guid, corner: [x, z], size, covers, is_fence: false, is_diagonal };
            fits.then_some(own)
        };
        if let Some(owner) = owner()
            && let Some(own) = found()
        {
            self.drawn.push((owner, own));
        }
    }

    /// The buildings of *owners* that have at least one module here.
    fn layouts(self, from: &str, owners: &Owners) -> Vec<Layout> {
        let mut drawn: HashMap<u64, Vec<Drawn>> = HashMap::new();
        for (owner, own) in self.drawn {
            drawn.entry(owner).or_default().push(own);
        }
        let mut found = Vec::new();
        for (id, own) in &self.objects {
            let Some(owner) = owners.numbered(own.guid) else { continue };
            let [x, y, z] = own.place;
            let its = own.modules.iter().filter_map(|one| self.objects.get(one));
            let placed = its.map(|one| Placed {
                guid: one.guid,
                variation: one.variation,
                place: [one.place[0] - x, one.place[1] - y, one.place[2] - z],
                turn: one.turn,
            });
            let placed: Vec<Placed> = placed.collect();
            let mut drawn = drawn.remove(id).unwrap_or_default();
            for one in &mut drawn {
                one.corner = [one.corner[0] - x, one.corner[1] - z];
                one.is_fence = !owner.modules.iter().any(|own| own.guid == one.guid);
            }
            if !placed.is_empty() || !drawn.is_empty() {
                let (owner, from) = (own.guid, from.to_owned());
                let (stands, turn) = (own.place, own.turn);
                found.push((*id, Layout { owner, from, stands, turn, placed, drawn }));
            }
        }
        found.sort_unstable_by_key(|own| own.0);
        found.into_iter().map(|own| own.1).collect()
    }
}

/// One stamp: all its buildings that have modules.
fn stamp(data: &[u8], from: &str, owners: &Owners) -> Option<Vec<Layout>> {
    let data = inflate_all(data)?;
    let tree = read(&data)?;
    // What lies at 0, 0 has no `Pos`: the format leaves out what is 0.
    let place = |own: &[Entry]| match bytes(own, "Pos") {
        Some(_) => floats::<2>(own, "Pos"),
        None => Some([0.0; 2]),
    };
    let all: Vec<_> = entries(child(&tree, "BuildingInfo")?)
        .filter_map(|own| Some((own, guid(own, "GUID")?, place(own)?)))
        .collect();
    // 0: nobody. The stamp `schnaps` has four farms and 288 fields, all with 0.
    let of = |own: &[Entry]| bytes(own, "ComplexOwnerID").and_then(number).filter(|own| *own != 0);
    let mut found = Vec::new();
    for (own, owner, [x, z]) in &all {
        let Some(known) = owners.numbered(*owner) else { continue };
        let Some(id) = of(own) else { continue };
        let is_its = |one: &i64| known.modules.iter().any(|own| own.guid == *one);
        let its = all.iter().filter(|(own, guid, _)| of(own) == Some(id) && is_its(guid));
        let placed = its.map(|(own, guid, place)| Placed {
            guid: *guid,
            variation: small(own, "Variation"),
            place: [place[0] - x, 0.0, place[1] - z],
            turn: turn(own, "Dir"),
        });
        let (turn, placed) = (turn(own, "Dir"), placed.collect::<Vec<_>>());
        if !placed.is_empty() {
            let (owner, from) = (*owner, from.to_owned());
            let stands = [*x, 0.0, *z];
            found.push(Layout { owner, from, stands, turn, placed, drawn: Vec::new() });
        }
    }
    Some(found)
}

/// Anno 1800: the farms of the stamps.
pub fn stamps(game: &Game, owners: &Owners) -> Vec<Layout> {
    let mut files: Vec<&str> = game.names().filter(|own| own.starts_with(STAMPS)).collect();
    files.sort_unstable();
    let own = |file: &&str| stamp(&game.bytes(file).ok()?, file, owners);
    files.iter().filter_map(own).flatten().collect()
}

fn standing(data: &[u8]) -> Option<Standing> {
    let mut found = Standing::default();
    found.visit(data)?;
    Some(found)
}

fn member(map: &[u8], name: &str) -> Option<Vec<u8>> {
    inside(map, |own| own.to_lowercase().rsplit('/').next() == Some(name)).ok()?
}

/// Anno 117: the farms of the cities it measures itself with.
pub fn cities(game: &Game, owners: &Owners) -> Vec<Layout> {
    let mut files: Vec<&str> = game.names().filter(|own| own.ends_with(CITY)).collect();
    files.sort_unstable();
    let own = |file: &&str| {
        let data = inflate_all(&member(&game.bytes(file).ok()?, CITY_DATA)?)?;
        Some(standing(&data)?.layouts(file, owners))
    };
    files.iter().filter_map(own).flatten().collect()
}

/// The buildings with their modules in a saved game (`.a7s`, `.a8s`), whoever laid them. *owners*
/// are those of the game that wrote it. The file is only read, never changed.
pub fn saved(file: &Path, owners: &Owners) -> Result<Vec<Layout>, String> {
    let from = file.display().to_string();
    let told = |problem: &str| format!("{from}: {problem}");
    let packed = std::fs::read(file).map_err(|problem| told(&problem.to_string()))?;
    let data = member(&packed, CITY_DATA).ok_or_else(|| told("no saved game in it"))?;
    let data = inflate_all(&data).ok_or_else(|| told("does not unpack"))?;
    let own = standing(&data).ok_or_else(|| told("not in the form of a saved game"))?;
    Ok(own.layouts(&from, owners))
}

/// Anno 1800: the farms of the finished islands. No map of Anno 117 has one.
pub fn islands(game: &Game, owners: &Owners) -> Vec<Layout> {
    if game.which != Which::Anno1800 {
        return Vec::new();
    }
    let own = |file: &str, map: &[u8]| {
        Some(standing(&member(map, MAP_DATA)?)?.layouts(&file.to_lowercase(), owners))
    };
    let mut found = game.each(|own| own.ends_with(MAP), own);
    found.sort_unstable_by(|one, next| one.0.cmp(&next.0));
    found.into_iter().filter_map(|own| own.1.ok().flatten()).flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::Module;
    use std::collections::HashSet;
    use std::time::Instant;

    #[test]
    fn a_step_leads_from_one_number_to_the_next() {
        // The first cattle farm of scenario03_l_04.
        let raw = [0x214_i64, 0, 18, -19, 0, 0, 0].map(i64::to_le_bytes).concat();
        assert_eq!(steps(&raw), [0x214, 0x215, 0x228, 0x216, 0x217, 0x218]);
        assert!(steps(&[]).is_empty());
    }

    #[test]
    fn a_building_sees_its_modules_unturned() {
        let turn = std::f32::consts::FRAC_PI_2;
        let own = Layout { turn, ..Layout::default() };
        let one = Placed { place: [0.0, 1.0, 3.0], turn: 0.0, ..Placed::default() };
        let (place, turned) = own.beside(&one);
        assert!((place[0] - 3.0).abs() < 1e-6 && place[1] == 1.0 && place[2].abs() < 1e-6);
        assert!((turned - 3.0 * turn).abs() < 1e-6);
    }

    #[test]
    fn a_look_that_is_not_shipped_moves_no_other() {
        let looks = ["a", "b", "c"].map(String::from).to_vec();
        let (files, lost) = (vec!["a".into(), "c".into()], vec!["b".into()]);
        let module = Module { guid: 7, looks, files, lost, ..Module::default() };
        let owner = Owner { guid: 1, modules: vec![module], ..Owner::default() };
        let mut owners = Owners::default();
        owners.all.push(owner);
        let layout = Layout { owner: 1, ..Layout::default() };
        let file = |variation| {
            let own = Placed { guid: 7, variation, ..Placed::default() };
            layout.file(&owners, &own).map(String::from)
        };
        assert_eq!([0, 1, 2].map(file), [Some("a".into()), None, Some("c".into())]);
        // Past the end it begins anew.
        assert_eq!([3, 4, 5].map(file), [0, 1, 2].map(file));
    }

    /// What the layouts lean on, for one source.
    fn check(owners: &Owners, all: &[Layout], what: &str, took: Instant) -> HashSet<i64> {
        let took = took.elapsed().as_secs_f64();
        let kinds: HashSet<i64> = all.iter().map(|own| own.owner).collect();
        let placed: Vec<(&Layout, &Placed)> =
            all.iter().flat_map(|one| one.placed.iter().map(move |own| (one, own))).collect();
        let drawn: Vec<&Drawn> = all.iter().flat_map(|own| &own.drawn).collect();
        let fences = drawn.iter().filter(|own| own.is_fence).count();
        let far = placed.iter().map(|own| own.1.place[0].hypot(own.1.place[2])).fold(0.0, f32::max);
        println!("  {what}: {} buildings of {} kinds in {took:.2} s", all.len(), kinds.len());
        println!("    {} modules, the farthest {far:.1} away", placed.len());
        println!("    {} drawn fields and {fences} fences", drawn.len() - fences);
        let past = placed.iter().filter(|(one, own)| {
            let modules = &owners.numbered(one.owner).unwrap().modules;
            let known = modules.iter().find(|one| one.guid == own.guid);
            known.or_else(|| owners.filled.get(&own.guid)).unwrap().looks.len() <= own.variation
        });
        let quarters = placed.iter().filter(|(one, own)| {
            let turned = one.beside(own).1 / std::f32::consts::FRAC_PI_2;
            (turned - turned.round()).abs() < 1e-3
        });
        let quarters = quarters.count();
        println!("    {} looks past the end, {quarters} turned by quarters", past.count());
        assert!(what != "stamps" || quarters == placed.len());
        assert!(placed.iter().all(|(one, own)| one.file(owners, own).is_some()));
        assert!(drawn.iter().all(|own| own.covers.contains(&true)));
        kinds
    }

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn the_games_ship_farms_with_their_fields() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let owners = Owners::read(&game).unwrap();
            println!("{:?}", game.which);
            let mut kinds = HashSet::new();
            type Reads = fn(&Game, &Owners) -> Vec<Layout>;
            let sources: [(&str, Reads); 3] =
                [("stamps", stamps), ("cities", cities), ("islands", islands)];
            for (what, read) in sources {
                let clock = Instant::now();
                let own = read(&game, &owners);
                let drawn: Vec<_> =
                    own.iter().flat_map(|own| &own.drawn).filter(|own| !own.is_fence).collect();
                let slant: Vec<_> =
                    drawn.iter().filter(|own| own.is_diagonal).map(|own| own.guid).collect();
                println!(
                    "  {what}: {} drawn fields, laid slantwise {}: {slant:?}",
                    drawn.len(),
                    slant.len()
                );
                kinds.extend(check(&owners, &own, what, clock));
            }
            println!("  {} of {} owners have a layout of their own", kinds.len(), owners.all.len());
            let layouts = Layouts::default();
            let has = |own: &&Owner| {
                own.files.first().is_some_and(|cfg| !layouts.of(&game, &owners, cfg).is_empty())
            };
            let (with, without): (Vec<_>, Vec<_>) = owners.all.iter().partition(has);
            println!("  {} have one with those that look the same", with.len());
            with.iter().for_each(|own| println!("    with: {} {}", own.guid, own.name));
            without.iter().for_each(|own| println!("    without: {} {}", own.guid, own.name));
            let expected = if game.which == Which::Anno1800 { 8 } else { 21 };
            assert_eq!(kinds.len(), expected);
        }
    }

    /// Told are numbers and kinds, never where the files lie or what they are called.
    #[test]
    #[ignore = "needs the games: ANNO_GAMES, and saved games of the same order: ANNO_SAVES"]
    fn saved_games_have_what_their_player_laid() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let saves = std::env::var("ANNO_SAVES").unwrap();
        for (folder, saves) in games.split(';').zip(saves.split(';')) {
            let game = Game::open(Path::new(folder)).unwrap();
            let owners = Owners::read(&game).unwrap();
            println!("{:?}", game.which);
            let mut kinds = HashSet::new();
            for (at, file) in saves.split('|').enumerate() {
                let clock = Instant::now();
                match saved(Path::new(file), &owners) {
                    Ok(own) => kinds.extend(check(&owners, &own, &format!("save {at}"), clock)),
                    Err(_) => println!("  save {at}: not read"),
                }
                let packed = std::fs::read(file).unwrap();
                let data = inflate_all(&member(&packed, CITY_DATA).unwrap()).unwrap();
                let own = standing(&data).unwrap();
                let named = || own.objects.values().flat_map(|own| &own.modules);
                let lost = named().filter(|one| !own.objects.contains_key(one)).count();
                println!(
                    "    {} objects, {} numbers twice, {} modules named, {lost} of them lost",
                    own.objects.len(),
                    own.double,
                    named().count()
                );
            }
            let name = |own: &&Owner| kinds.contains(&own.guid);
            owners.all.iter().filter(name).for_each(|own| println!("  {} {}", own.guid, own.name));
        }
    }

    /// Every module is named by a building, and `Direction` turns against `Orientation`.
    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn the_numbers_of_modules_lead_to_modules() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let maps = game.each(
                |own| own.ends_with(MAP) || own.ends_with(CITY),
                |_, map| {
                    let city = || inflate_all(&member(map, CITY_DATA)?);
                    standing(&member(map, MAP_DATA).or_else(city)?)
                },
            );
            let (mut named, mut upright, mut others) = (0, 0, 0);
            for own in maps.into_iter().filter_map(|own| own.1.unwrap()) {
                assert_eq!(own.double, 0);
                for one in own.objects.values().flat_map(|own| &own.modules) {
                    assert!(own.objects.contains_key(one));
                    named += 1;
                }
                for (turn, [x, y, z, w]) in own.turned {
                    if x.abs().max(z.abs()) > 1e-3 {
                        continue; // it leans, so there is more to it than one turn
                    }
                    let (sin, cos) = (turn / 2.0).sin_cos();
                    let size = y.hypot(w);
                    upright += 1;
                    others += usize::from(((w * cos - y * sin) / size).abs() < 0.9999);
                }
            }
            println!("{:?}: {named} modules named, {upright} objects upright", game.which);
            assert_eq!(others, 0);
        }
    }

    /// MB of this process: now in memory, now promised to it, and the most of each so far.
    #[cfg(windows)]
    fn memory() -> [usize; 4] {
        #[repr(C)]
        struct Counters {
            size: u32,
            faults: u32,
            numbers: [usize; 8],
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut std::ffi::c_void;
            fn K32GetProcessMemoryInfo(
                process: *mut std::ffi::c_void,
                counters: *mut Counters,
                size: u32,
            ) -> i32;
        }
        let size = size_of::<Counters>() as u32;
        let mut own = Counters { size, faults: 0, numbers: [0; 8] };
        // SAFETY: *own* lives until the call is over and is as long as *size* says; the handle is the one of this process,
        // which is always valid.
        assert!(unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut own, size) } != 0);
        [1, 6, 0, 7].map(|at| own.numbers[at] >> 20)
    }

    /// Run it alone: other tests of the same process need memory too.
    #[test]
    #[cfg(windows)]
    #[ignore = "needs a game: ANNO_GAMES, the first; a saved game of it instead: ANNO_SAVE"]
    fn reading_layouts_leaves_no_memory_behind() {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let games = std::env::var("ANNO_GAMES").unwrap();
        let game = Game::open(Path::new(games.split(';').next().unwrap())).unwrap();
        let owners = Owners::read(&game).unwrap();
        let before = memory();
        let clock = Instant::now();
        let all = match std::env::var("ANNO_SAVE") {
            Ok(own) => vec![saved(Path::new(&own), &owners).unwrap()],
            Err(_) => [stamps, cities, islands].map(|read| read(&game, &owners)).to_vec(),
        };
        let took = clock.elapsed().as_secs_f64();
        let after = memory();
        let mut print = DefaultHasher::new();
        all.iter().flatten().for_each(|own| format!("{own:?}").hash(&mut print));
        let (many, print) = (all.iter().flatten().count(), print.finish());
        println!("MEMORY {:?}: {many} buildings, print {print:016x}, {took:.2} s", game.which);
        println!("MEMORY   in memory, promised, most of both: {before:?} before, {after:?} after");
        assert!(after[1] <= before[1] + 50, "it keeps more than 50 MB");
    }

    /// All buildings of the maps against each other, turned as `Ground::turned` does and the other
    /// way round: only those count that do not look the same after half a turn.
    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn buildings_that_are_lopsided_say_which_way_they_turn() {
        use crate::footprints::{Ground, Rules};
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            let from = crate::catalogue::sources(game.which);
            let text = game.bytes(from.assets).unwrap();
            let mut assets = crate::inherited::Assets::read(&text, b"<Building>").unwrap();
            let rules = Rules::read(&game).unwrap();
            let mut maps = Vec::new();
            if game.which == Which::Anno1800 {
                let own = |_: &str, map: &[u8]| standing(&member(map, MAP_DATA)?);
                maps.extend(
                    game.each(|own| own.ends_with(MAP), own)
                        .into_iter()
                        .filter_map(|own| own.1.ok()?),
                );
            } else {
                for file in game.names().filter(|own| own.ends_with(CITY)) {
                    let data = member(&game.bytes(file).unwrap(), CITY_DATA).unwrap();
                    maps.push(standing(&inflate_all(&data).unwrap()).unwrap());
                }
            }
            let mut grounds: HashMap<(i64, usize), Option<Ground>> = HashMap::new();
            let (mut many, mut lopsided, mut over, mut doubled) = (0, 0, [0; 2], 0);
            for map in &maps {
                let mut own = Vec::new();
                for one in map.objects.values() {
                    if !rules.of(one.guid).is_some_and(|own| own.blocks) {
                        continue;
                    }
                    let ground = grounds.entry((one.guid, one.variation)).or_insert_with(|| {
                        let line = assets.line(one.guid);
                        let looks = assets.looks(&line).into_iter().next()?;
                        Ground::read(looks.get(one.variation)?, &game)
                    });
                    let quarters = one.turn / std::f32::consts::FRAC_PI_2;
                    if let Some(ground) = ground
                        && (quarters - quarters.round()).abs() < 1e-3
                    {
                        own.push((one, ground.clone(), quarters.round() as i32));
                    }
                }
                many += own.len();
                // Some maps have two buildings in one place. Left out: as we turn them each stands on
                // the other, but turned the other way their own tiles are excused (`is_free`), so only
                // one of the two numbers would count them.
                let mut places: HashMap<[i64; 2], usize> = HashMap::new();
                let at = |one: &Object| [0, 2].map(|axis| (one.place[axis] * 100.0).round() as i64);
                own.iter().for_each(|own| *places.entry(at(own.0)).or_default() += 1);
                own.retain(|own| places[&at(own.0)] == 1);
                doubled += places.values().filter(|own| **own > 1).sum::<usize>();
                let tiles = |ground: &Ground, one: &Object, quarters: i32| -> HashSet<[i64; 2]> {
                    let of = |own: f64, at: f32| (own + f64::from(at)).floor() as i64;
                    let own = ground.turned(quarters).tiles;
                    own.iter()
                        .map(|own| [of(own[0], one.place[0]), of(own[1], one.place[2])])
                        .collect()
                };
                let mut taken: HashMap<[i64; 2], usize> = HashMap::new();
                for (one, ground, quarters) in &own {
                    for tile in tiles(ground, one, *quarters) {
                        *taken.entry(tile).or_default() += 1;
                    }
                }
                for (one, ground, quarters) in &own {
                    let right = tiles(ground, one, *quarters);
                    let wrong = tiles(ground, one, -quarters);
                    if right == wrong {
                        continue;
                    }
                    lopsided += 1;
                    over[0] += usize::from(right.iter().any(|own| taken[own] > 1));
                    let is_free = |own: &[i64; 2]| right.contains(own) || !taken.contains_key(own);
                    over[1] += usize::from(!wrong.iter().all(is_free));
                }
            }
            println!(
                "TURN {:?}: {} maps, {many} buildings ({doubled} in one place with another), \
                 {lopsided} lopsided, on another: {over:?} (as we turn them, the other way)",
                game.which,
                maps.len()
            );
            assert!(lopsided > 100 && 2 * over[0] < over[1]);
        }
    }
}
