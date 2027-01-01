//! Which material each part of a mesh level has: `MaterialLODInfos` of a MODEL.
//!
//! A part of a level is what its mesh file calls the number of the material (Anno 117 0x14242a9b7,
//! Anno 1800 0x141ed4f9f). The table has one list for each level, and the part takes the material
//! that stands at its place in it (0x142627f33, 0x141cab68c). Only as many parts are drawn as the
//! list is long (0x142627ef7, 0x141cab795), and in Anno 117 none whose material is not there
//! (0x142627f51). An empty list is that of the finest level (0x14a4b26ba, 0x141c99e97). Without a
//! table part 0 has material 0, and so on (0x142627f3a, 0x141cab693).
use crate::cfg::Node;
use crate::material::{Alpha, Material};
use crate::mesh_levels::LEVELS;

/// What covers the simpler meshes of a MODEL. The game draws no part, also of the finest mesh, that
/// has no material.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Covers {
    /// Of each simpler mesh the number of the material of each part: one of those of the finest
    /// mesh, and behind them one of `more`. None, or no place in it: the part is not drawn.
    pub parts: [Vec<Option<u32>>; LEVELS],
    /// What only simpler meshes are covered with.
    pub more: Vec<Material>,
}

impl Covers {
    /// Of an *entry* that names *all* of these materials, whose finest mesh has those with the
    /// numbers *finest*. *has*: whether the simpler mesh of a level is shipped.
    pub fn new(
        entry: &Node,
        all: &[Material],
        finest: &[Option<usize>],
        has: impl Fn(usize) -> bool,
    ) -> Self {
        let mut more: Vec<usize> = Vec::new();
        let mut find = |number: usize| {
            let is_it = |own: usize| own == number || is_alike(&all[own], &all[number]);
            if let Some(at) = finest.iter().position(|own| own.is_some_and(is_it)) {
                return at as u32;
            }
            let at = more.iter().position(|&own| is_it(own)).unwrap_or_else(|| {
                more.push(number);
                more.len() - 1
            });
            (finest.len() + at) as u32
        };
        let parts = std::array::from_fn(|at| {
            let own = if has(at + 1) { numbers(entry, at + 1, all.len()) } else { Vec::new() };
            own.into_iter().map(|own| own.map(&mut find)).collect()
        });
        Self { parts, more: more.into_iter().map(|own| all[own].clone()).collect() }
    }

    /// The number of the material of a *part* of that *level*, from 1 on.
    pub fn of(&self, level: usize, part: u32) -> Option<u32> {
        self.parts.get(level.checked_sub(1)?)?.get(part as usize).copied().flatten()
    }

    /// Whether it says anything of that *level*, from 1 on: a mesh that is no level for the game
    /// has no list.
    pub fn knows(&self, level: usize) -> bool {
        level.checked_sub(1).and_then(|at| self.parts.get(at)).is_some_and(|own| !own.is_empty())
    }

    /// The materials of the parts of that *level*, from 1 on, whose finest mesh has the materials
    /// *finest*.
    pub fn at(&self, level: usize, finest: &[Material]) -> Vec<Material> {
        let parts = level.checked_sub(1).and_then(|at| self.parts.get(at)).into_iter().flatten();
        let find =
            |own: &Option<u32>| finest.iter().chain(&self.more).nth((*own)? as usize).cloned();
        parts.map(|own| find(own).unwrap_or_else(none)).collect()
    }
}

/// Whether nobody can tell the two apart. Many files have the same material again for their simpler
/// meshes.
fn is_alike(one: &Material, other: &Material) -> bool {
    let first = |own: &Material| (own.shader, own.color, own.opacity, own.alpha);
    first(one) == first(other)
        && one.diffuse == other.diffuse
        && Material { name: other.name.clone(), ..one.clone() } == *other
}

/// The numbers of the materials of the parts of an *entry* at that *level*, of the *count* that it
/// names.
pub fn numbers(entry: &Node, level: usize, count: usize) -> Vec<Option<usize>> {
    let row = |at: usize| {
        let mut rows =
            entry.child("materiallodinfos")?.children.iter().filter(|one| one.name == "i");
        let own = rows.nth(at)?.child("indices");
        let all = own.into_iter().flat_map(|own| &own.children).filter(|one| !one.text.is_empty());
        let number = |one: &Node| one.text.parse().ok().filter(|&own: &usize| own < count);
        Some(all.map(number).collect::<Vec<_>>())
    };
    let own = row(level).unwrap_or_else(|| (0..count).map(Some).collect());
    if own.is_empty() { row(0).unwrap_or(own) } else { own }
}

/// The materials with these *numbers* of *all*.
pub fn chosen(numbers: &[Option<usize>], all: &[Material]) -> Vec<Material> {
    let own = |(group, number): (usize, &Option<usize>)| {
        let mut own = number.map_or_else(none, |own| all[own].clone());
        own.origin.written.group = Some(group);
        own
    };
    numbers.iter().enumerate().map(own).collect()
}

/// Of a part that is not drawn.
pub fn none() -> Material {
    Material { alpha: Alpha::Cut, ..Material::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Game, Which};
    use crate::parts::gather;
    use crate::shaders::Class;
    use crate::{cfg, links, material, mesh_levels, rdm};
    use std::collections::{BTreeMap, BTreeSet, HashMap};

    fn read(text: &str) -> Node {
        Node::read(&format!("<MODEL><MaterialLODInfos>{text}</MaterialLODInfos></MODEL>"))
    }

    fn named(name: &str, texture: &str) -> Material {
        Material { name: name.into(), diffuse: Some(texture.into()), ..Material::default() }
    }

    #[test]
    fn a_level_has_its_own_list_and_an_empty_one_is_that_of_the_finest() {
        let own = read(
            "<i><Indices><i>2</i><i>0</i></Indices></i><i><Indices/></i>\
             <i><Indices><i>9</i></Indices></i>",
        );
        let own = own.find("model").unwrap_or(&own);
        assert_eq!(numbers(own, 0, 3), [Some(2), Some(0)]);
        assert_eq!(numbers(own, 1, 3), [Some(2), Some(0)]);
        assert_eq!(numbers(own, 2, 3), [None]);
        let none = Node::read("<MODEL/>");
        assert_eq!(numbers(&none, 3, 2), [Some(0), Some(1)]);
    }

    #[test]
    fn what_only_a_simpler_mesh_is_covered_with_stands_behind_those_of_the_finest() {
        let rows = "<i><Indices><i>0</i><i>1</i></Indices></i>\
            <i><Indices><i>2</i><i>1</i></Indices></i>\
            <i><Indices><i>3</i><i>7</i><i>3</i></Indices></i>";
        let own = read(rows);
        let own = own.find("model").unwrap_or(&own);
        let all =
            [named("a", "a.dds"), named("b", "b.dds"), named("c", "a.dds"), named("d", "d.dds")];
        let finest = numbers(own, 0, all.len());
        let covers = Covers::new(own, &all, &finest, |level| level < 3);
        assert_eq!(Covers::new(own, &all, &finest, |_| false), Covers::default());
        assert_eq!(covers.parts[0], [Some(0), Some(1)], "the third is the first with another name");
        assert_eq!(covers.parts[1], [Some(2), None, Some(2)]);
        assert_eq!(covers.more, [all[3].clone()]);
        assert_eq!((covers.of(2, 0), covers.of(2, 1), covers.of(2, 3)), (Some(2), None, None));
        assert_eq!((covers.of(0, 0), covers.of(5, 0)), (None, None));
        let known = [0, 1, 2, 3, 9].map(|level| covers.knows(level));
        assert_eq!(known, [false, true, true, false, false]);
        let own = covers.at(2, &chosen(&finest, &all));
        assert_eq!(own, [all[3].clone(), none(), all[3].clone()]);
    }

    /// Of a mesh file the numbers of its parts, and whether it has bones.
    fn parts(bytes: &[u8]) -> Option<(BTreeSet<u32>, bool)> {
        let own = rdm::read(bytes, false).ok()?;
        let all = own.meshes.iter().flat_map(|own| &own.groups).map(|own| own.material);
        Some((all.collect(), own.is_skinned))
    }

    #[derive(Default)]
    struct Told(BTreeMap<String, (usize, BTreeSet<String>, Vec<String>)>);

    impl Told {
        fn add(&mut self, what: &str, mesh: &str, who: &str) {
            let own = self.0.entry(what.into()).or_default();
            own.0 += 1;
            if own.1.insert(mesh.into()) && own.2.len() < 60 {
                own.2.push(format!("{mesh} in {who}"));
            }
        }
    }

    /// Of every .cfg that is loaded and every .prp: which meshes have which levels, and what covers
    /// them.
    #[test]
    #[ignore = "needs the games"]
    fn the_levels_of_the_games() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let is_mesh = |name: &str| name.ends_with(".rdm");
            let meshes: HashMap<String, Option<(BTreeSet<u32>, bool)>> = game
                .each(is_mesh, |_, bytes| parts(bytes))
                .into_iter()
                .map(|(name, own)| (name, own.ok().flatten()))
                .collect();
            let mut told = Told::default();
            // How a mesh was found, and the level that it is.
            let of = |file: &str, named: &str| {
                let target = cfg::resolved(file, named);
                let (mesh, first) = mesh_levels::finest(&game, &target)?;
                let has = |at| at > first && game.has(&mesh_levels::beside(&mesh, first, at));
                let others = (1..=LEVELS).filter(|&at| has(at)).count();
                let mut how = Vec::new();
                if first > 0 {
                    how.push(format!("2: the finest is not shipped, {first} stands in for it"));
                }
                if others > 0 && !mesh.ends_with("_lod0.rdm") {
                    how.push("3: no _lod0 in the name, and it has simpler ones".into());
                }
                if named.contains("_lod0") != named.to_lowercase().contains("_lod0") {
                    how.push("4: _LOD0 in large letters".into());
                }
                Some((mesh, first, how))
            };
            let does = |name: &str, bytes: &[u8]| {
                let mut root = Node::read(&String::from_utf8_lossy(bytes));
                links::follow(&mut root, game.which);
                let mut found = Vec::new();
                let models = root.entries("models", "MODEL").map(|own| (own, Class::Model));
                let cloths = root.entries("clothes", "CLOTH").map(|own| (own, Class::Cloth));
                for (entry, class) in models.chain(cloths) {
                    let Some(how) = of(name, entry.value("filename")) else { continue };
                    let all = material::listed(&root, entry, class, name, &game);
                    let rows: Vec<_> =
                        (0..=LEVELS).map(|at| numbers(entry, at, all.len())).collect();
                    let is_there =
                        |at| at > how.1 && game.has(&mesh_levels::beside(&how.0, how.1, at));
                    let covers = Covers::new(entry, &all, &rows[how.1], is_there);
                    found.push((how, class == Class::Cloth, all.len(), rows, covers));
                }
                found
            };
            let is_loaded = |name: &str| name.ends_with(".cfg") && game.loaded_cfg(name) == name;
            for (cfg, all) in game.each(is_loaded, does) {
                for ((mesh, first, how), is_cloth, count, rows, covers) in all.unwrap_or_default() {
                    let kind = if is_cloth { "cloth" } else { "model" };
                    how.iter().for_each(|own| told.add(&format!("{kind} {own}"), &mesh, &cfg));
                    told.add(&format!("{kind}: all"), &mesh, &cfg);
                    let row = &rows[first];
                    if count == 0 || row.is_empty() {
                        told.add(
                            &format!("{kind} 5: {count} materials, and its list is empty"),
                            &mesh,
                            &cfg,
                        );
                    }
                    let Some(Some((finest, is_skinned))) = meshes.get(&mesh) else { continue };
                    if finest.iter().any(|&own| row.get(own as usize).copied().flatten().is_none())
                    {
                        told.add(
                            &format!("{kind} 6: a part of the finest has no material"),
                            &mesh,
                            &cfg,
                        );
                    }
                    if is_cloth && row.iter().enumerate().any(|own| *own.1 != Some(own.0)) {
                        told.add("cloth 7: its list is not 0, 1, 2", &mesh, &cfg);
                    }
                    let kind = if *is_skinned { "bones" } else { kind };
                    for at in first + 1..=LEVELS {
                        let path = mesh_levels::beside(&mesh, first, at);
                        let Some(Some((own, _))) = meshes.get(&path) else { continue };
                        let theirs: Vec<_> = own.iter().map(|&part| covers.of(at, part)).collect();
                        let what = if theirs.contains(&None) {
                            "a part has no material"
                        } else if theirs.iter().flatten().any(|&one| one as usize >= row.len()) {
                            "has a material of its own"
                        } else if own.iter().zip(&theirs).all(|own| Some(*own.0) == *own.1) {
                            "as the finest"
                        } else {
                            "others of the finest"
                        };
                        told.add(&format!("{kind} 8: a level {what}"), &path, &cfg);
                    }
                }
            }
            let prop = |file: &str, bytes: &[u8]| {
                let root = Node::read(&String::from_utf8_lossy(bytes));
                let mut props = Vec::new();
                gather(&root, "prop", &mut props);
                let names = props.iter().flat_map(|own| &own.children);
                let names = names.filter(|one| one.name == "meshfilename");
                names.filter_map(|own| of(file, &own.text)).collect::<Vec<_>>()
            };
            for (file, all) in game.each(|name| name.ends_with(".prp"), prop) {
                for (mesh, first, how) in all.unwrap_or_default() {
                    how.iter().for_each(|own| told.add(&format!("prop {own}"), &mesh, &file));
                    told.add("prop: all", &mesh, &file);
                    let Some(Some((finest, _))) = meshes.get(&mesh) else { continue };
                    for at in first + 1..=LEVELS {
                        let path = mesh_levels::beside(&mesh, first, at);
                        let Some(Some((own, _))) = meshes.get(&path) else { continue };
                        let fits = own.is_subset(finest);
                        let what =
                            if fits { "as the finest" } else { "other parts than the finest" };
                        told.add(&format!("prop 8: a level has {what}"), &path, &file);
                    }
                }
            }
            println!("== {:?}, {} meshes", game.which, meshes.len());
            for (what, (count, meshes, names)) in &told.0 {
                println!("{what}: {count}, {} meshes", meshes.len());
                let few = if what.contains(" 2: ") { 60 } else { 3 };
                names.iter().take(few).for_each(|own| println!("      {own}"));
            }
            assert!(matches!(game.which, Which::Anno1800 | Which::Anno117));
        }
    }
}
