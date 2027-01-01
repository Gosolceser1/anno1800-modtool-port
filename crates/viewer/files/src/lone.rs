//! What a mesh file wears that is looked at on its own (app/mesh_own_material.py, `_lone_mesh_materials`).
//!
//! The games never draw one by itself: its materials are in the .cfg or .prp that names it. The nearest of these
//! counts, a .cfg before a .prp. A mesh that nothing names is never drawn, and only the table in its own file says
//! which texture the artist had on it (Anno 1800 reads that table at 0x144287560 and does not use it). It then
//! gets a shipped material with the same texture, best one on a mesh with the same kind of vertices, else the texture
//! alone. That is the viewer's own choice, so the text beside it says where the materials come from.
use std::collections::{HashMap, HashSet};

use crate::cfg::{Node, resolved};
use crate::game::Game;
use crate::links;
use crate::material::{self, Material};
use crate::mesh_levels;
use crate::parts::gather;
use crate::rdm::{self, Element, Model};
use crate::shaders::Class;

pub struct Dressed {
    /// In the order of the slots.
    pub materials: Vec<Material>,
    /// Where they come from, for whoever looks at the mesh.
    pub from: String,
}

/// Which .cfg and .prp files name a mesh or a texture, by the last part of its name.
#[derive(Default)]
pub struct Users {
    files: Vec<String>,
    meshes: HashMap<String, Vec<u32>>,
    textures: HashMap<String, Vec<u32>>,
}

/// `wall` for `data/x/rdm/wall_lod2.rdm`, with the folder when *whole*.
fn stem(path: &str, whole: bool) -> String {
    let path = path.trim().replace('\\', "/").to_lowercase();
    let name = path.rsplit('/').next().unwrap_or("").len();
    let own = if whole { &path[..] } else { &path[path.len() - name..] };
    let own = own.rsplit_once('.').map_or(own, |own| own.0);
    let is_level = |own: &str| matches!(own.as_bytes(), [b'0'..=b'4']);
    own.rsplit_once("_lod").filter(|own| is_level(own.1)).map_or(own, |own| own.0).into()
}

/// `wall_diff` for `wall_diff.psd` and for `wall_diff_0.dds`.
fn texture_key(path: &str) -> String {
    let own = path.trim().replace('\\', "/").to_lowercase();
    let own = own.rsplit('/').next().unwrap_or("");
    let (name, ending) = own.rsplit_once('.').unwrap_or((own, ""));
    let digits = name.trim_end_matches(|own: char| own.is_ascii_digit());
    let part = digits.strip_suffix('_').filter(|_| ending == "dds" && digits != name);
    part.unwrap_or(name).into()
}

impl Users {
    /// Every .cfg and .prp of the *game*. Those under shared/ are copies.
    pub fn read(game: &Game) -> Self {
        let is_wanted = |name: &str| {
            (name.ends_with(".cfg") || name.ends_with(".prp")) && !name.starts_with("shared/")
        };
        let mut all = game.all(is_wanted);
        all.sort_by(|one, other| one.0.cmp(&other.0));
        let mut own = Self::default();
        for (name, bytes) in all {
            let Ok(bytes) = bytes else { continue };
            own.add(name, &String::from_utf8_lossy(&bytes));
        }
        own
    }

    fn add(&mut self, file: String, text: &str) {
        let number = self.files.len() as u32;
        let mut seen = HashSet::new();
        for (tag, value) in text.split('<').filter_map(|own| own.split_once('>')) {
            let tag = tag.to_ascii_lowercase();
            let (key, all) = match &tag[..] {
                "filename" | "meshfilename" => {
                    let ending = value.trim().rsplit('.').next().unwrap_or("");
                    if !["rdm", "fbx"].iter().any(|own| ending.eq_ignore_ascii_case(own)) {
                        continue;
                    }
                    (stem(value, false), &mut self.meshes)
                }
                own if material::DIFFUSE.contains(&own) => (texture_key(value), &mut self.textures),
                _ => continue,
            };
            if !key.is_empty() && seen.insert((tag, key.clone())) {
                all.entry(key).or_default().push(number);
            }
        }
        self.files.push(file);
    }

    /// The files with these numbers, those first that share most folders with *home*.
    fn nearest(&self, numbers: Option<&Vec<u32>>, home: &str) -> Vec<&str> {
        let shared = |own: &str| {
            own.split('/').zip(home.split('/')).take_while(|(own, home)| own == home).count()
        };
        let mut own: Vec<&str> =
            numbers.into_iter().flatten().map(|&own| &self.files[own as usize][..]).collect();
        own.sort_by_key(|own| std::cmp::Reverse(shared(own)));
        own
    }
}

/// Every mesh that a file names, as it is shipped, with the materials of its parts at the level of
/// *opened*.
fn worn(
    file: &str,
    game: &Game,
    opened: &str,
    is_wanted: impl Fn(&str) -> bool,
) -> Vec<(String, Vec<Material>)> {
    let Ok(bytes) = game.bytes(file) else { return Vec::new() };
    let mut root = Node::read(&String::from_utf8_lossy(&bytes));
    let mesh = |named: &str| {
        let (found, _) = mesh_levels::finest(game, &resolved(file, named))?;
        is_wanted(&found).then_some(found)
    };
    if file.ends_with(".prp") {
        let mut props = Vec::new();
        gather(&root, "prop", &mut props);
        let of = |prop: &Node| {
            let meshes = prop.children.iter().filter(|own| own.name == "meshfilename");
            let meshes: Vec<String> = meshes.filter_map(|own| mesh(&own.text)).collect();
            let all =
                if meshes.is_empty() { Vec::new() } else { material::of_prop(prop, file, game) };
            meshes.into_iter().map(move |own| (own, all.clone()))
        };
        return props.into_iter().flat_map(of).collect();
    }
    links::follow(&mut root, game.which);
    [("models", "MODEL", Class::Model), ("clothes", "CLOTH", Class::Cloth)]
        .into_iter()
        .flat_map(|(section, kind, class)| root.entries(section, kind).map(move |own| (own, class)))
        .filter_map(|(entry, class)| {
            let mesh = mesh(entry.value("filename"))?;
            let own = material::materials(&root, entry, class, file, opened, game);
            Some((mesh, own))
        })
        .collect()
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// What the mesh file *name* wears, which is *own*; None: nothing in the game says it.
pub fn dressed(name: &str, own: &Model, game: &Game) -> Option<Dressed> {
    let name = name.to_lowercase();
    let users = game.users();
    let folderless = |own: &str| own.split_once('/').map_or(String::new(), |own| stem(own.1, true));
    let wanted = folderless(&name);
    let mut files = users.nearest(users.meshes.get(&stem(&name, false)), &name);
    files.sort_by_key(|own| own.ends_with(".prp"));
    // Anno 117 ships meshes that it made out of a whole object, beside the .cfg that wears them: `shared/x/a.cfg` for
    // `shared/x/rdm/a_lod2.rdm`. `Users` has no file of that folder.
    let baked = format!("{}.cfg", stem(&name, true).replace("/rdm/", "/"));
    let baked = Some(&baked[..]).filter(|own| own.starts_with("shared/") && game.has(own));
    for file in baked.into_iter().chain(files) {
        let found = worn(file, game, &name, |mesh| folderless(mesh) == wanted);
        let Some((_, materials)) = found.into_iter().find(|own| !own.1.is_empty()) else {
            continue;
        };
        return Some(Dressed { materials, from: format!("materials from {}", last(file)) });
    }
    of_its_table(&name, own, game, users)
}

/// By the textures that its own file names.
fn of_its_table(name: &str, own: &Model, game: &Game, users: &Users) -> Option<Dressed> {
    let formats: Vec<&[Element]> = own.meshes.iter().map(|own| &own.format[..]).collect();
    let mut donors: Vec<String> = Vec::new();
    let mut is_dressed = false;
    let materials = own
        .materials
        .iter()
        .map(|slot| {
            let Some(texture) = texture_of(name, &slot.texture, game) else {
                return material::plain_of(&slot.name, "", name, game);
            };
            is_dressed = true;
            match donor(name, &texture, &formats, game, users) {
                Some((file, material)) => {
                    donors.push(last(&file).into());
                    material
                }
                None => material::plain_of(&slot.name, &texture, name, game),
            }
        })
        .collect();
    let from = match &donors[..] {
        [] => "texture named by the mesh file itself; no shipped material uses it".into(),
        [first, ..] => {
            let more = donors.iter().collect::<HashSet<_>>().len() - 1;
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            format!(
                "texture named by the mesh file itself, material settings from {first}{more}, \
                 which uses the same texture"
            )
        }
    };
    is_dressed.then_some(Dressed { materials, from })
}

/// The shipped file of a *texture* that a mesh file names. The studio moved some out of the artist's folder: the only
/// one of that name is it.
fn texture_of(mesh: &str, texture: &str, game: &Game) -> Option<String> {
    if texture.trim().is_empty() {
        return None;
    }
    let found = game.pick(&resolved(mesh, texture)).filter(|own| own.ends_with(".dds"));
    found.or_else(|| {
        let wanted = format!("/{}_0.dds", texture_key(texture));
        let mut all = game.names().filter(|own| own.ends_with(&wanted));
        let first = all.next()?;
        all.next().is_none().then(|| first.to_owned())
    })
}

/// The material of the nearest file that uses the *texture*, props first.
fn donor(
    name: &str,
    texture: &str,
    formats: &[&[Element]],
    game: &Game,
    users: &Users,
) -> Option<(String, Material)> {
    let mut files = users.nearest(users.textures.get(&texture_key(texture)), name);
    files.sort_by_key(|own| !own.ends_with(".prp"));
    let is_alike = |mesh: &str| {
        let own = game.bytes(mesh).ok().and_then(|own| rdm::read(&own, false).ok());
        own.is_some_and(|own| own.meshes.iter().any(|own| formats.contains(&&own.format[..])))
    };
    let mut nearest = None;
    for file in files {
        for (mesh, materials) in worn(file, game, name, |_| true) {
            let uses = |own: &Material| own.diffuse.as_deref() == Some(texture);
            let Some(found) = materials.into_iter().find(uses) else { continue };
            if is_alike(&mesh) {
                return Some((file.into(), found));
            }
            nearest.get_or_insert_with(|| (file.to_owned(), found));
        }
    }
    nearest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_the_same_in_each_level_and_ending() {
        let own = [r"data\x\rdm\Wall_lod2.rdm", "wall.fbx", "a/wall_lod.rdm", "a/wall_12.rdm"];
        assert_eq!(own.map(|own| stem(own, false)), ["wall", "wall", "wall_lod", "wall_12"]);
        // Anno 1800 ships these two: the first is a finest mesh, the second a simpler one of it.
        let own = ["a/quay_01_lod001.rdm", "a/quay_01_lod001_lod2.rdm"];
        assert_eq!(own.map(|own| stem(own, false)), ["quay_01_lod001"; 2]);
        assert_eq!(stem("data/x/a.b/wall_lod0.rdm", true), "data/x/a.b/wall");
        let own = ["A/x_diff_0.dds", "x_diff.psd", "x_2.tga", "x_2_1.dds"];
        assert_eq!(own.map(texture_key), ["x_diff", "x_diff", "x_2", "x_2"]);
    }

    #[test]
    fn the_nearest_file_comes_first() {
        let mut own = Users::default();
        let text =
            "<FileName>data/a/b/rdm/wall_lod0.rdm</FileName><cModelDiffTex>a.psd</cModelDiffTex>";
        for file in ["data/a/x.cfg", "data/a/b/y.cfg", "data/z.cfg"] {
            own.add(file.into(), text);
        }
        let found = own.nearest(own.meshes.get("wall"), "data/a/b/rdm/wall_lod0.rdm");
        assert_eq!(found, ["data/a/b/y.cfg", "data/a/x.cfg", "data/z.cfg"]);
        assert_eq!(own.textures["a"], [0, 1, 2]);
    }

    /// ANNO_GAMES: folders of games, `;` between them. Every so many meshes of each are dressed and counted.
    #[test]
    #[ignore]
    fn the_meshes_of_a_game_are_dressed() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let mut names: Vec<&str> = game.names().filter(|own| own.ends_with(".rdm")).collect();
            names.sort_unstable();
            let mut found: HashMap<&str, usize> = HashMap::new();
            let began = std::time::Instant::now();
            for name in names.iter().step_by(names.len() / 300) {
                let Ok(own) = rdm::read(&game.bytes(name).unwrap(), false) else { continue };
                if own.meshes.is_empty() {
                    continue;
                }
                let dressed = dressed(name, &own, &game);
                let kind = match &dressed {
                    None => "nothing",
                    Some(own) if own.from.ends_with(".prp") => "prop",
                    Some(own) if own.from.ends_with(".cfg") => "cfg",
                    Some(own) if own.from.ends_with("uses it") => "texture alone",
                    Some(_) => "like another",
                };
                *found.entry(kind).or_default() += 1;
                println!("{name}\t{}", dressed.map_or(String::new(), |own| own.from));
            }
            println!("== {folder}: {found:?} in {:?}", began.elapsed());
        }
    }
}
