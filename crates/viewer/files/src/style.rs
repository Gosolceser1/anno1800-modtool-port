//! How what a modder made differs from the game's own buildings: what no building of the game has
//! at all, or hardly any. Everything here is measured in the files of the game that is open; the
//! viewer has no opinion of its own.
//!
//! A `Trait` is something that a file or an object has, as "picture of diffuse in x.fx", and its
//! value. Compared is the share: of its own meshes so many have one level, and so many of the
//! game's buildings have as large a share or a larger one. Told is what none of them has at all
//! (`Odd::is_nowhere`), and what few of them have so much of (`Odd::is_rare`), where at least
//! `ENOUGH` of them have the trait. How sharp a rule is, is measured with the game's own
//! (`Odd::alarms`).
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use crate::cfg::{Node, resolved};
use crate::footprints::Ground;
use crate::game::Game;
use crate::material::{self, DIFFUSE, METALLIC, Material, NORMAL};
use crate::mesh_levels;
use crate::rdm::{self, semantic};
use crate::shaders::Class;
use crate::style_kept::keeps;
use crate::style_looks::Paint;
use crate::style_work::{Failed, each};

/// Fewer buildings than this say nothing. Our own choice.
const ENOUGH: usize = 10;
/// A state that so many of ten of the game's buildings have is expected. Our own choice.
const MOST_OF_TEN: usize = 9;
/// A .cfg can name itself by a detour.
const DEEPEST: usize = 12;

/// What so few of a hundred buildings have is rare. Our own choice: so many of the game's own
/// buildings are rare in each trait, too.
const RARE: usize = 5;
/// What a material has that names no picture of a kind.
pub const NONE: &str = "names none";
/// Fewer of its kind than this set no rule of what each of them plays. Our own choice.
const KIND: usize = 20;

/// How often an object has each value of each trait.
type Counts = BTreeMap<String, BTreeMap<String, usize>>;

/// What one .cfg has: the traits of its own parts with the file that has each, and the .cfg files
/// that it names.
#[derive(Clone, Default)]
pub(crate) struct Sheet {
    /// The pictures of each material that has one of colours.
    paints: Vec<Paint>,
    traits: Vec<(String, String, String)>,
    names: Vec<String>,
    states: BTreeSet<i64>,
    glows: bool,
}
keeps!(Sheet { paints, traits, names, states, glows });

/// How much of the mod has a value, beside the game's buildings.
#[derive(Clone, Debug, PartialEq)]
pub struct Odd {
    pub what: String,
    pub value: String,
    /// So many of the mod's have it, of so many that have the trait, and the files with it.
    pub count: [usize; 2],
    pub files: Vec<String>,
    /// How many of the game's buildings have the trait.
    pub of: usize,
    /// How many of them have the value at all, and how many in as large a share or a larger one.
    pub has: usize,
    pub as_much: usize,
    /// What most of them have.
    pub usual: String,
    /// How many of them would stand out by the same rule: how sharp it is.
    pub alarms: usize,
}

impl Odd {
    /// No building of the game has it.
    pub fn is_nowhere(&self) -> bool {
        self.of >= ENOUGH && self.has == 0
    }

    /// At most `RARE` of a hundred of them have so much of it.
    pub fn is_rare(&self) -> bool {
        self.of >= ENOUGH && self.as_much * 100 <= self.of * RARE
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compared {
    /// How many .cfg files of the object belong to the mod, how many there are, and all of them.
    pub own: usize,
    pub all: usize,
    pub files: BTreeSet<String>,
    /// Whether it says which tiles it takes, as every building does; units and props do not.
    pub has_ground: bool,
    /// The game's buildings that it was compared with.
    pub buildings: usize,
    /// Those of its kind among which its states and its light were looked for.
    pub kind: usize,
    /// All that was compared.
    pub odd: Vec<Odd>,
    /// States that most of them have and this lacks: the number, and how many have it.
    pub states: Vec<(i64, usize)>,
    /// How many of them have windows or lamps that glow at night, and whether this has.
    pub glowing: usize,
    pub glows: bool,
}

/// The format of a .dds and whether it has every smaller size, as its head says.
fn picture(file: &[u8]) -> Option<(String, String)> {
    let number = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    if !file.starts_with(b"DDS ") {
        return None;
    }
    let (down, across, sizes) = (number(12)?, number(16)?, number(28)?.max(1));
    let name = file.get(84..88)?;
    let format = match name {
        b"DX10" => match number(128)? {
            // The names that programs for pictures use.
            71 => "BC1 (DXT1)".into(),
            72 => "BC1 (DXT1), sRGB".into(),
            77 => "BC3 (DXT5)".into(),
            78 => "BC3 (DXT5), sRGB".into(),
            80 => "BC4".into(),
            83 => "BC5".into(),
            98 => "BC7".into(),
            99 => "BC7, sRGB".into(),
            own => format!("DXGI {own}"),
        },
        b"DXT1" => "BC1 (DXT1)".into(),
        b"DXT5" => "BC3 (DXT5)".into(),
        b"\0\0\0\0" => format!("{} bits", number(88)?),
        own => String::from_utf8_lossy(own).into_owned(),
    };
    // The last sizes of a picture in blocks of 4 are often left out.
    let whole = 32 - across.max(down).leading_zeros();
    let sizes = if sizes + 2 >= whole { "all smaller sizes" } else { "smaller sizes are missing" };
    Some((format, sizes.into()))
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn layout(format: &[rdm::Element]) -> String {
    let one = |own: &rdm::Element| {
        let name = match own.semantic {
            semantic::POSITION => "position",
            semantic::NORMAL => "normal",
            semantic::TANGENT => "tangent",
            semantic::BITANGENT => "bitangent",
            semantic::TEXCOORD => "uv",
            semantic::COLOR => "colour",
            semantic::WEIGHT => "weights",
            semantic::JOINT => "joints",
            _ => "unknown",
        };
        format!("{name} {}x{} bytes", own.count, own.size() / own.count.max(1))
    };
    format.iter().map(one).collect::<Vec<_>>().join(", ")
}

fn of_material(
    own: &Material,
    node: &Node,
    (game, heads): (&Game, &Heads),
    into: &mut Sheet,
    cfg: &str,
) {
    let effect = last(&own.effect).to_owned();
    if effect.is_empty() {
        let number = node.value("shaderid").to_owned();
        into.traits.push((
            "the shader of a material".into(),
            format!("unknown: {number}"),
            cfg.into(),
        ));
        return;
    }
    into.traits.push(("the shader of a material".into(), "known".into(), cfg.into()));
    into.paints.extend(Paint::of(own));
    let roles = [
        ("colour", DIFFUSE, &own.diffuse),
        ("normals", NORMAL, &own.normal),
        ("metal", METALLIC, &own.metallic),
    ];
    for (role, names, file) in roles {
        let is_named = names.iter().any(|own| !node.value(own).is_empty());
        let says = if is_named { "names a picture" } else { NONE };
        into.traits.push((format!("{role} of a material with {effect}"), says.into(), cfg.into()));
        let Some(file) = file else { continue };
        let Some((format, sizes)) =
            once(&heads.pictures, file, || picture(&game.bytes(file).ok()?))
        else {
            continue;
        };
        into.traits.push((format!("format of the {role} for {effect}"), format, file.clone()));
        into.traits.push((format!("sizes of the {role}"), sizes, file.clone()));
    }
}

fn sheet(cfg: &str, game: &Game, heads: &Heads) -> Option<Sheet> {
    let bytes = game.bytes(cfg).ok()?;
    let root = Node::read(&String::from_utf8_lossy(&bytes));
    let mut found = Sheet::default();
    for (section, kind, class) in
        [("models", "MODEL", Class::Model), ("clothes", "CLOTH", Class::Cloth)]
    {
        for entry in root.entries(section, kind) {
            let all = material::listed(&root, entry, class, cfg, game);
            let list = entry.child("materials").or_else(|| root.find("materials"));
            let nodes = list.into_iter().flat_map(|own| &own.children);
            let nodes: Vec<&Node> = nodes.filter(|own| own.name == "config").collect();
            for (own, node) in all.iter().zip(&nodes) {
                of_material(own, node, (game, heads), &mut found, cfg);
                found.glows |= own.night_glow.is_some();
            }
            let named = resolved(cfg, entry.value("filename"));
            let Some(mesh) = game.pick(&named) else { continue };
            let levels = mesh_levels::shipped(&mesh, |own| game.has(own)).len();
            let levels = if levels > 1 { "several levels" } else { "one level" };
            if class == Class::Model {
                found.traits.push(("detail of a mesh".into(), levels.into(), mesh.clone()));
            }
            let layouts = once(&heads.meshes, &mesh, || {
                let read = game.bytes(&mesh).ok().and_then(|own| rdm::read(&own, false).ok());
                read.iter().flat_map(|own| &own.meshes).map(|own| layout(&own.format)).collect()
            });
            for own in layouts {
                let effect = all.first().map_or("", |own| last(&own.effect));
                found.traits.push((format!("vertices of a mesh for {effect}"), own, mesh.clone()));
            }
        }
    }
    for entry in root.entries("decals", "DECAL") {
        let Some(own) = material::of_decal(entry, cfg, game) else { continue };
        let list = entry.find("materials").into_iter().flat_map(|own| &own.children);
        let node = list.into_iter().find(|own| own.name == "config").unwrap_or(entry);
        of_material(&own, node, (game, heads), &mut found, cfg);
    }
    let files = root.entries("files", "FILE").map(|own| resolved(cfg, own.value("filename")));
    found.names =
        files.filter_map(|own| game.pick(&own)).filter(|own| own.ends_with(".cfg")).collect();
    let states = root.entries("sequences", "SEQUENCE");
    found.states = states.filter_map(|own| own.value("sequenceid").parse().ok()).collect();
    Some(found)
}

/// What was read of the pictures and meshes, each once: many materials share one.
#[derive(Default)]
struct Heads {
    pictures: Mutex<HashMap<String, Option<(String, String)>>>,
    meshes: Mutex<HashMap<String, Vec<String>>>,
}

fn once<T: Clone>(kept: &Mutex<HashMap<String, T>>, file: &str, read: impl FnOnce() -> T) -> T {
    let known = kept.lock().unwrap_or_else(PoisonError::into_inner).get(file).cloned();
    known.unwrap_or_else(|| {
        let own = read();
        kept.lock().unwrap_or_else(PoisonError::into_inner).insert(file.into(), own.clone());
        own
    })
}

/// The files of a game that were read, each once for all objects that have it.
pub struct Sheets<'a> {
    game: &'a Game,
    read: HashMap<String, Option<Arc<Sheet>>>,
    heads: Heads,
    pub(crate) failed: Failed,
}

impl<'a> Sheets<'a> {
    /// *kept*: what was read of the same game before.
    pub(crate) fn new(game: &'a Game, kept: Vec<(String, Sheet)>) -> Self {
        let read = kept.into_iter().map(|(name, own)| (name, Some(Arc::new(own)))).collect();
        Self { game, read, heads: Heads::default(), failed: Failed::new() }
    }

    /// How many were read, and all that is worth to be kept.
    pub(crate) fn count(&self) -> usize {
        self.read.values().flatten().count()
    }

    pub(crate) fn kept(&self) -> Vec<(String, Sheet)> {
        let all = self.read.iter();
        all.filter_map(|(name, own)| Some((name.clone(), (**own.as_ref()?).clone()))).collect()
    }

    /// Read these files and all that they name, on all cores.
    fn reads(&mut self, all: &[String]) {
        let game = self.game;
        let mut left: Vec<String> = all.to_vec();
        loop {
            left.retain(|own| !self.read.contains_key(own));
            left.sort();
            left.dedup();
            if left.is_empty() {
                return;
            }
            let of = |own: &str| sheet(own, game, &self.heads).map(Arc::new);
            let found = each(&left.iter().collect(), usize::MAX, of, &mut self.failed);
            left.clear();
            left.extend(
                found.iter().filter_map(|own| own.1.as_ref()).flat_map(|own| own.names.clone()),
            );
            self.read.extend(found);
        }
    }

    /// The materials of these objects; with *only_mods* those whose colours are of a mod.
    pub fn paints(&mut self, all: &[String], only_mods: bool) -> BTreeSet<Paint> {
        let game = self.game;
        let mut found = BTreeSet::new();
        for own in all.iter().flat_map(|own| self.object(own)) {
            let its = own.1.paints.iter().filter(|own| !only_mods || game.is_modded(&own.diffuse));
            found.extend(its.cloned());
        }
        found
    }

    /// The object *cfg*: all .cfg files that it is made of.
    fn object(&mut self, cfg: &str) -> Vec<(String, Arc<Sheet>)> {
        self.reads(&[cfg.to_owned()]);
        let mut found = Vec::new();
        let mut known = HashSet::from([cfg.to_owned()]);
        let mut left = vec![(cfg.to_owned(), 0)];
        while let Some((own, depth)) = left.pop() {
            let Some(read) = self.read.get(&own).cloned().flatten() else { continue };
            if depth < DEEPEST {
                let new = read.names.iter().filter(|own| known.insert((*own).clone()));
                left.extend(new.map(|own| (own.clone(), depth + 1)));
            }
            found.push((own, read));
        }
        found
    }
}

/// The traits of these files of an object. A picture or a mesh counts once, however many use it.
fn counts<'a>(all: impl Iterator<Item = (&'a str, &'a Sheet)>) -> Counts {
    let mut found = Counts::new();
    let mut known = HashSet::new();
    for (cfg, sheet) in all {
        for (what, value, file) in &sheet.traits {
            if file == cfg || known.insert((what, file)) {
                *found.entry(what.clone()).or_default().entry(value.clone()).or_default() += 1;
            }
        }
    }
    found
}

/// In how many of the *others* a value has as large a share as `count` of `all`, or a larger one.
fn as_much(others: &[&BTreeMap<String, usize>], value: &str, [count, all]: [usize; 2]) -> usize {
    // Compared as fractions, with no rounding.
    let is_it = |own: &&&BTreeMap<String, usize>| {
        let its = own.get(value).copied().unwrap_or(0);
        its > 0 && its * all >= count * own.values().sum::<usize>()
    };
    others.iter().filter(is_it).count()
}

/// How many of the *others* have a value of which few of the rest have as much.
fn alarms(others: &[&BTreeMap<String, usize>]) -> usize {
    let stands_out = |own: &&&BTreeMap<String, usize>| {
        let all = own.values().sum();
        // It has as much as itself.
        own.iter().any(|(value, &count)| {
            let rest = as_much(others, value, [count, all]) - 1;
            rest * 100 <= (others.len() - 1) * RARE
        })
    };
    others.iter().filter(stands_out).count()
}

/// What stands out of the *own* values beside those of the *buildings*.
fn measured(own: &Counts, buildings: &[Counts]) -> Vec<Odd> {
    let mut found = Vec::new();
    for (what, values) in own {
        let others: Vec<_> = buildings.iter().filter_map(|own| own.get(what)).collect();
        let all: usize = values.values().sum();
        let mut usual: BTreeMap<&str, usize> = BTreeMap::new();
        others
            .iter()
            .flat_map(|own| own.keys())
            .for_each(|own| *usual.entry(own).or_default() += 1);
        let most = usual.iter().max_by_key(|own| own.1).map_or("", |own| own.0);
        let alarms = alarms(&others);
        for (value, &count) in values {
            found.push(Odd {
                what: what.clone(),
                value: value.clone(),
                count: [count, all],
                files: Vec::new(),
                of: others.len(),
                has: usual.get(value.as_str()).copied().unwrap_or(0),
                as_much: as_much(&others, value, [count, all]),
                usual: most.into(),
                alarms,
            });
        }
    }
    found
}

/// Compare the object *cfg* of an open mod with the *buildings* of the game, and its states and
/// its light at night with those of its *kind*. *its*: what is read of the mod; *games*: of the game.
pub fn compared(
    cfg: &str,
    (buildings, kind): (&[String], &[String]),
    its: &mut Sheets,
    games: &mut Sheets,
) -> Compared {
    let game = its.game;
    let mut states: BTreeMap<i64, usize> = BTreeMap::new();
    let mut found =
        Compared { buildings: buildings.len(), kind: kind.len(), ..Compared::default() };
    let all: Vec<String> = buildings.iter().chain(kind).cloned().collect();
    games.reads(&all);
    let mut usual = Vec::new();
    for one in buildings {
        let object = games.object(one);
        usual.push(counts(object.iter().map(|own| (own.0.as_str(), &*own.1))));
    }
    for one in kind {
        let object = games.object(one);
        let its = object.first().map(|own| own.1.states.clone()).unwrap_or_default();
        its.into_iter().for_each(|own| *states.entry(own).or_default() += 1);
        found.glowing += usize::from(object.iter().any(|own| own.1.glows));
    }
    let object = its.object(cfg);
    found.all = object.len();
    found.files = object.iter().map(|own| own.0.clone()).collect();
    found.has_ground = Ground::read(cfg, game).is_some_and(|own| !own.tiles.is_empty());
    let is_own = |own: &&(String, Arc<Sheet>)| game.is_modded(&own.0) || !game.is_modded(cfg);
    found.own = object.iter().filter(is_own).count();
    found.glows = object.iter().any(|own| own.1.glows);
    // The pieces of the game that a mod borrows are as they are.
    let own: Vec<(&str, Sheet)> = object
        .iter()
        .filter(is_own)
        .map(|(name, own)| {
            let traits = own.traits.iter();
            let traits = traits.filter(|own| !game.is_modded(name) || game.is_modded(&own.2));
            (name.as_str(), Sheet { traits: traits.cloned().collect(), ..Sheet::default() })
        })
        .collect();
    let its = counts(own.iter().map(|own| (own.0, &own.1)));
    found.odd = measured(&its, &usual);
    for one in &mut found.odd {
        let traits = own.iter().flat_map(|own| &own.1.traits);
        let files = traits.filter(|own| own.0 == one.what && own.1 == one.value);
        let files: BTreeSet<&String> = files.map(|own| &own.2).collect();
        one.files = files.into_iter().cloned().collect();
    }
    let its = object.first().map(|own| own.1.states.clone()).unwrap_or_default();
    let is_expected = |own: &(i64, usize)| {
        kind.len() >= KIND && own.1 * 10 >= kind.len() * MOST_OF_TEN && !its.contains(&own.0)
    };
    found.states = states.into_iter().filter(is_expected).collect();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_of_a_picture_tells_its_format_and_sizes() {
        let head = |sizes: u32, name: &[u8; 4]| {
            let mut own = vec![0_u8; 148];
            own[..4].copy_from_slice(b"DDS ");
            own[12..16].copy_from_slice(&1024_u32.to_le_bytes());
            own[16..20].copy_from_slice(&512_u32.to_le_bytes());
            own[28..32].copy_from_slice(&sizes.to_le_bytes());
            own[84..88].copy_from_slice(name);
            own[128..132].copy_from_slice(&98_u32.to_le_bytes());
            own
        };
        let says = |own: Vec<u8>| picture(&own).unwrap();
        assert_eq!(says(head(11, b"DX10")), ("BC7".into(), "all smaller sizes".into()));
        assert_eq!(says(head(9, b"DXT1")), ("BC1 (DXT1)".into(), "all smaller sizes".into()));
        assert_eq!(
            says(head(1, b"DXT5")),
            ("BC3 (DXT5)".into(), "smaller sizes are missing".into())
        );
        assert!(picture(b"no picture").is_none());
    }

    #[test]
    fn shares_are_compared_building_by_building() {
        let one = |all: &[(&str, usize)]| -> Counts {
            let all = all.iter().map(|own| (own.0.to_string(), own.1)).collect();
            [("x".to_string(), all)].into()
        };
        let mut others = vec![one(&[("a", 9), ("b", 1)]); 39];
        others.push(one(&[("b", 4)]));
        let found = measured(&one(&[("b", 3), ("c", 1)]), &others);
        let [b, c] = &found[..] else { panic!("{found:?}") };
        assert_eq!((b.has, b.as_much, b.of, b.count, &*b.usual), (40, 1, 40, [3, 4], "b"));
        // The one of only b stands out among the others, and nobody else.
        assert_eq!(b.alarms, 1);
        assert!(b.is_rare() && !b.is_nowhere() && c.is_nowhere());
        let few = measured(&one(&[("c", 1)]), &others[..ENOUGH - 1]);
        assert!(!few[0].is_rare() && !few[0].is_nowhere());
    }
}
