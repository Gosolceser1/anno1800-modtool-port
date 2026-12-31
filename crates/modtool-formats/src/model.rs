//! 3D models of the game as the Model Viewer shows them: a `.cfg` lists the
//! meshes (`.rdm`), ground pictures and further `.cfg` files of an object.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::rc::Rc;

use image_dds::image::RgbaImage;
use roxmltree::{Document, Node};

/// Column-major matrix, as OpenGL wants it.
pub type Matrix = [f32; 16];

const IDENTITY: Matrix = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Files inside each other: a `.cfg` may name itself.
const MAX_DEPTH: usize = 8;

/// Corner of a triangle: position in the picture, then in space.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub tex: [f32; 2],
    pub pos: [f32; 3],
}

/// Triangles with one material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Group {
    pub first: usize,
    pub count: usize,
    pub material: usize,
}

#[derive(Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub groups: Vec<Group>,
}

/// A mesh at its place; `textures` are the pictures of its materials.
#[derive(Debug)]
pub struct Part {
    pub mesh: usize,
    pub matrix: Matrix,
    pub textures: Vec<Option<usize>>,
}

/// Everything there is to draw for one object.
#[derive(Debug, Default)]
pub struct Scene {
    pub parts: Vec<Part>,
    pub meshes: Vec<Mesh>,
    pub textures: Vec<RgbaImage>,
    /// Tiles the building needs (`BuildBlocker` of the `.ifo` file).
    pub size: (u32, u32),
}

impl Scene {
    /// Reads `file` and what it needs from the `modgraphics` folder. A missing
    /// file gives an empty scene, a missing mesh or picture is left out.
    /// `fetch` is called before a file is read, so that it can be made.
    pub fn load(file: &Path, modgraphics: &Path, fetch: &dyn Fn(&Path)) -> Self {
        let mut loader = Loader {
            folder: modgraphics,
            fetch,
            scene: Self::default(),
            meshes: HashMap::new(),
            textures: HashMap::new(),
            configs: HashMap::new(),
        };
        fetch(file);
        if let Some(text) = read_text(file) {
            loader.config(&text, &IDENTITY, 0);
            fetch(&file.with_extension("ifo"));
            loader.scene.size = tiles(&file.with_extension("ifo")).unwrap_or_default();
        }
        loader.scene
    }
}

struct Loader<'a> {
    folder: &'a Path,
    fetch: &'a dyn Fn(&Path),
    scene: Scene,
    meshes: HashMap<String, Option<usize>>,
    textures: HashMap<String, Option<usize>>,
    configs: HashMap<String, Option<Rc<str>>>,
}

impl Loader<'_> {
    fn config(&mut self, text: &str, matrix: &Matrix, depth: usize) {
        let Ok(document) = Document::parse(text) else {
            return;
        };
        let root = document.root_element();
        let models: Vec<Node> = entries(root, "Models").collect();
        for model in &models {
            let name = child_text(*model, "FileName");
            // Shadow, decal and flag helpers of the game.
            let hidden = ["cutout", "shared_textures", "player_logo", "decal"];
            if hidden.iter().any(|part| name.contains(part)) {
                continue;
            }
            if let Some(mesh) = self.mesh(name) {
                let matrix = place(matrix, *model, &models);
                self.add(mesh, matrix, *model);
            }
        }
        for file in entries(root, "Files") {
            let name = child_text(file, "FileName");
            if depth < MAX_DEPTH
                && let Some(text) = self.config_text(name)
            {
                self.config(&text, &place(matrix, file, &models), depth + 1);
            }
        }
        for decal in entries(root, "Decals") {
            let Some([x, _, z]) = vector(decal, "Extents", ["x", "y", "z"]) else {
                continue;
            };
            if child_text(decal, "Type") == "Terrain" {
                continue;
            }
            let mut matrix = multiply(matrix, &moved([-x, 0.0, -z]));
            for transform in transforms(decal, &models, 0) {
                matrix = multiply(&matrix, &moved(transform.position));
                matrix = multiply(&matrix, &scaled(transform.scale));
            }
            self.scene.meshes.push(square(2.0 * x, 2.0 * z));
            self.add(self.scene.meshes.len() - 1, matrix, decal);
        }
    }

    fn add(&mut self, mesh: usize, matrix: Matrix, owner: Node) {
        let textures = entries(owner, "Materials")
            .map(|material| self.texture(child_text(material, "cModelDiffTex")))
            .collect();
        self.scene.parts.push(Part {
            mesh,
            matrix,
            textures,
        });
    }

    fn config_text(&mut self, name: &str) -> Option<Rc<str>> {
        let (file, fetch) = (self.folder.join(name), self.fetch);
        self.configs
            .entry(name.to_lowercase())
            .or_insert_with(|| {
                fetch(&file);
                read_text(&file).map(Rc::from)
            })
            .clone()
    }

    fn mesh(&mut self, name: &str) -> Option<usize> {
        let (file, fetch) = (self.folder.join(name), self.fetch);
        let meshes = &mut self.scene.meshes;
        *self.meshes.entry(name.to_lowercase()).or_insert_with(|| {
            fetch(&file);
            let mesh = read_rdm(&fs::read(&file).ok()?)?;
            meshes.push(mesh);
            Some(meshes.len() - 1)
        })
    }

    /// The game names the `.psd` or `.png`, next to it are `_0.dds` (best) to
    /// `_4.dds`.
    fn texture(&mut self, name: &str) -> Option<usize> {
        let (stem, kind) = name.rsplit_once('.')?;
        if !["dds", "psd", "png"].contains(&kind) {
            return None;
        }
        let (folder, fetch) = (self.folder, self.fetch);
        let textures = &mut self.scene.textures;
        *self.textures.entry(name.to_lowercase()).or_insert_with(|| {
            let file = (0..5)
                .map(|level| folder.join(format!("{stem}_{level}.dds")))
                .find(|file| {
                    fetch(file);
                    file.is_file()
                })
                .unwrap_or_else(|| folder.join(format!("{stem}.dds")));
            textures.push(crate::dds::decode_dds_rgba(&fs::read(file).ok()?, 0).ok()?);
            Some(textures.len() - 1)
        })
    }
}

/// An `ORIENTATION_TRANSFORM`.
struct Transform {
    position: [f32; 3],
    rotation: [f32; 4],
    scale: f32,
}

/// Transforms of an entry. An `OBJECTLINK_TRANSFORM` stands for the
/// transforms of another model.
fn transforms(entry: Node, models: &[Node], depth: usize) -> Vec<Transform> {
    let mut list = Vec::new();
    for transform in entries(entry, "Transformer") {
        match child_text(transform, "ConfigType") {
            "ORIENTATION_TRANSFORM" => list.push(Transform {
                position: vector(transform, "Position", ["x", "y", "z"]).unwrap_or_default(),
                rotation: vector(transform, "Rotation", ["x", "y", "z", "w"])
                    .unwrap_or([0.0, 0.0, 0.0, 1.0]),
                scale: child_text(transform, "Scale").parse().unwrap_or(1.0),
            }),
            "OBJECTLINK_TRANSFORM" if depth < MAX_DEPTH => {
                let id = child_text(transform, "ModelID").parse::<usize>();
                if let Some(model) = id.ok().and_then(|id| models.get(id)) {
                    list.extend(transforms(*model, models, depth + 1));
                }
            }
            _ => {}
        }
    }
    list
}

fn place(matrix: &Matrix, entry: Node, models: &[Node]) -> Matrix {
    let mut matrix = *matrix;
    for transform in transforms(entry, models, 0) {
        matrix = multiply(&matrix, &moved(transform.position));
        matrix = multiply(&matrix, &rotated(transform.rotation));
        matrix = multiply(&matrix, &scaled(transform.scale));
    }
    matrix
}

fn entries<'a, 'input>(
    node: Node<'a, 'input>,
    list: &'static str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children()
        .filter(move |child| child.has_tag_name(list))
        .flat_map(|list| list.children())
        .filter(|child| child.has_tag_name("Config"))
}

fn child_text<'a>(node: Node<'a, '_>, name: &str) -> &'a str {
    node.children()
        .find(|child| child.has_tag_name(name))
        .and_then(|child| child.text())
        .unwrap_or_default()
        .trim()
}

fn vector<const N: usize>(node: Node, name: &str, axes: [&str; N]) -> Option<[f32; N]> {
    let mut values = [0.0; N];
    for (value, axis) in values.iter_mut().zip(axes) {
        *value = child_text(node, &format!("{name}.{axis}")).parse().ok()?;
    }
    Some(values)
}

fn read_text(file: &Path) -> Option<String> {
    let text = String::from_utf8_lossy(&fs::read(file).ok()?).into_owned();
    Some(text.trim_start_matches('\u{feff}').to_owned())
}

fn tiles(ifo: &Path) -> Option<(u32, u32)> {
    let text = read_text(ifo)?;
    let document = Document::parse(&text).ok()?;
    let blocker = document
        .root_element()
        .children()
        .find(|child| child.has_tag_name("BuildBlocker"))?;
    let corner = blocker
        .children()
        .find(|child| child.has_tag_name("Position"))?;
    let tiles = |axis| {
        let value: f32 = child_text(corner, axis).parse().ok()?;
        Some((2.0 * value.abs()) as u32)
    };
    Some((tiles("xf")?, tiles("zf")?))
}

/// Ground picture of the given size.
fn square(width: f32, depth: f32) -> Mesh {
    let corner = |x, z, u, v| Vertex {
        tex: [u, v],
        pos: [x, 0.0, z],
    };
    let corners = [
        corner(0.0, 0.0, 0.0, 1.0),
        corner(width, 0.0, 1.0, 1.0),
        corner(width, depth, 1.0, 0.0),
        corner(0.0, depth, 0.0, 0.0),
    ];
    Mesh {
        vertices: [2, 1, 0, 3, 2, 0].map(|index| corners[index]).to_vec(),
        groups: vec![Group {
            first: 0,
            count: 6,
            material: 0,
        }],
    }
}

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|index| {
        let (column, row) = (index / 4, index % 4);
        (0..4).map(|k| a[k * 4 + row] * b[column * 4 + k]).sum()
    })
}

fn moved([x, y, z]: [f32; 3]) -> Matrix {
    let mut matrix = IDENTITY;
    matrix[12..15].copy_from_slice(&[x, y, z]);
    matrix
}

fn scaled(scale: f32) -> Matrix {
    let mut matrix = IDENTITY;
    for index in [0, 5, 10] {
        matrix[index] = scale;
    }
    matrix
}

fn rotated([x, y, z, w]: [f32; 4]) -> Matrix {
    let length = (x * x + y * y + z * z).sqrt();
    if length == 0.0 {
        return IDENTITY;
    }
    let w = w.clamp(-1.0, 1.0);
    let sine = (1.0 - w * w).sqrt() / length;
    let (x, y, z) = (x * sine, y * sine, z * sine);
    [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        0.0,
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        0.0,
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ]
}

/// Reads a mesh file; `None` for a broken file or an unknown vertex size.
/// A list stands behind its count and entry size, 32 bits each.
pub fn read_rdm(data: &[u8]) -> Option<Mesh> {
    if !data.starts_with(b"RDM") {
        return None;
    }
    let meshes = number(data, 28 + 4)?;
    let mut mesh = Mesh::default();
    if meshes == 0 {
        return Some(mesh);
    }
    for index in 0..list(data, meshes)?.0 {
        let record = meshes + index * list(data, meshes)?.1;
        let vertices = number(data, record + 12)?;
        let faces = number(data, record + 16)?;
        let groups = number(data, record + 20)?;
        let first = mesh.vertices.len();
        let (corners, size) = list(data, faces)?;
        for corner in 0..corners {
            let at = faces + corner * size;
            let index = match size {
                2 => u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?) as usize,
                4 => number(data, at)?,
                _ => return None,
            };
            mesh.vertices.push(vertex(data, vertices, index)?);
        }
        if groups != 0 {
            let (count, size) = list(data, groups)?;
            for group in 0..count {
                let at = groups + group * size;
                let start = first + number(data, at)?;
                let count = number(data, at + 4)?;
                if start.checked_add(count)? > mesh.vertices.len() {
                    return None;
                }
                mesh.groups.push(Group {
                    first: start,
                    count,
                    material: number(data, at + 8)?,
                });
            }
        }
    }
    Some(mesh)
}

fn vertex(data: &[u8], vertices: usize, index: usize) -> Option<Vertex> {
    let (count, size) = list(data, vertices)?;
    if index >= count {
        return None;
    }
    let at = vertices + index * size;
    // P4h, then N4b, G4b and B4b in the formats that have them, then T2h.
    let tex = at
        + match size {
            16 => 8,
            20 => 12,
            24 | 28 | 32 | 56 => 20,
            _ => return None,
        };
    Some(Vertex {
        tex: [half(data, tex)?, half(data, tex + 2)?],
        pos: [half(data, at)?, half(data, at + 2)?, half(data, at + 4)?],
    })
}

fn list(data: &[u8], at: usize) -> Option<(usize, usize)> {
    Some((number(data, at.checked_sub(8)?)?, number(data, at - 4)?))
}

fn number(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
}

/// 16-bit floating point number.
fn half(data: &[u8], at: usize) -> Option<f32> {
    let bits = u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?);
    let fraction = f32::from(bits & 0x3FF) / 1024.0;
    let value = match i32::from(bits >> 10 & 0x1F) {
        0 => fraction * 2f32.powi(-14),
        31 => 0.0,
        exponent => (1.0 + fraction) * 2f32.powi(exponent - 15),
    };
    Some(if bits & 0x8000 == 0 { value } else { -value })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(matrix: &Matrix, [x, y, z]: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|row| {
            let value = matrix[row] * x + matrix[4 + row] * y + matrix[8 + row] * z;
            ((value + matrix[12 + row]) * 1000.0).round() / 1000.0
        })
    }

    /// One mesh with one triangle and 16-byte vertices.
    fn triangle() -> Vec<u8> {
        let mut data = b"RDM\x01".to_vec();
        data.resize(28, 0);
        let mut put = |values: &[u32]| {
            values
                .iter()
                .for_each(|value| data.extend(value.to_le_bytes()));
        };
        put(&[0, 48, 0]); // 28: main record
        put(&[1, 28]); // 40
        put(&[0, 0, 0, 84, 140, 156, 0]); // 48: mesh
        put(&[3, 16]); // 76
        let one = 0x3C00;
        for (x, y) in [(0, 0), (one, 0), (0, 0xBC00)] {
            put(&[x | y << 16, one, one, 0]); // 84: x y, z, u v
        }
        put(&[3, 2, 0x0001_0002, 0]); // 132: corners 2 1 0
        put(&[1, 12, 0, 3, 1]); // 148
        data
    }

    #[test]
    fn a_mesh_becomes_a_list_of_corners_with_groups() {
        let mesh = read_rdm(&triangle()).unwrap();
        let corners: Vec<_> = mesh.vertices.iter().map(|vertex| vertex.pos).collect();
        assert_eq!(
            corners,
            [[0.0, -1.0, 1.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]]
        );
        assert_eq!(mesh.vertices[0].tex, [1.0, 0.0]);
        let group = Group {
            first: 0,
            count: 3,
            material: 1,
        };
        assert_eq!(mesh.groups, [group]);
        assert!(read_rdm(&triangle()[..100]).is_none());
        assert!(read_rdm(b"PNG").is_none());
    }

    #[test]
    fn files_inside_files_keep_their_place_and_helper_meshes_are_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let at = |x: f32, rotation: &str| {
            format!(
                "<Transformer><Config><ConfigType>ORIENTATION_TRANSFORM</ConfigType>\
                 <Position.x>{x}</Position.x><Position.y>0</Position.y><Position.z>0</Position.z>\
                 {rotation}<Scale>2</Scale></Config></Transformer>"
            )
        };
        let quarter = "<Rotation.x>0</Rotation.x><Rotation.y>0.70710678</Rotation.y>\
                       <Rotation.z>0</Rotation.z><Rotation.w>0.70710678</Rotation.w>";
        let model = |name: &str, place: &str| {
            format!("<Config><FileName>{name}</FileName>{place}</Config>")
        };
        let link = "<Transformer><Config><ConfigType>OBJECTLINK_TRANSFORM</ConfigType>\
                    <ModelID>0</ModelID></Config></Transformer>";
        fs::write(dir.path().join("a.rdm"), triangle()).unwrap();
        fs::write(
            dir.path().join("sub.cfg"),
            format!(
                "<Config><Models>{}{}</Models><Files>{}</Files></Config>",
                model("x_cutout.rdm", &at(5.0, "")),
                model("a.rdm", link),
                model("sub.cfg", "")
            ),
        )
        .unwrap();
        fs::write(
            dir.path().join("main.cfg"),
            format!(
                "<Config><Files>{}</Files></Config>",
                model("sub.cfg", &at(1.0, quarter))
            ),
        )
        .unwrap();
        fs::write(
            dir.path().join("main.ifo"),
            "<Info><BuildBlocker><Position><xf>-1.5</xf><zf>2</zf></Position></BuildBlocker></Info>",
        )
        .unwrap();
        let scene = Scene::load(&dir.path().join("main.cfg"), dir.path(), &|_| {});
        assert_eq!(scene.size, (3, 4));
        assert_eq!(scene.meshes.len(), 1);
        // The file names itself, which ends at some depth.
        assert_eq!(scene.parts.len(), MAX_DEPTH);
        assert_eq!(
            point(&scene.parts[0].matrix, [1.0, 0.0, 0.0]),
            [1.0, 0.0, -14.0]
        );
        let missing = Scene::load(&dir.path().join("none.cfg"), dir.path(), &|_| {});
        assert!(missing.parts.is_empty());
    }
}
