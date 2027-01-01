//! The mesh, the material slots and the skeleton of a model file (.rdm), as `app/rdm_mesh.py` reads them.
//!
//! Coordinates are those of the file: Y up, metres, texture coordinates from the top. Every mesh record is read;
//! assembled models and people hold several. Their joints are counted on through one skeleton.
use std::collections::HashMap;

/// What a vertex element is for.
pub mod semantic {
    pub const POSITION: u32 = 0;
    pub const NORMAL: u32 = 1;
    pub const TANGENT: u32 = 2;
    pub const BITANGENT: u32 = 3;
    pub const TEXCOORD: u32 = 4;
    pub const COLOR: u32 = 5;
    pub const WEIGHT: u32 = 6;
    pub const JOINT: u32 = 7;
}
use semantic::*;

const U16: u32 = 3;
const U32: u32 = 5;
const F16: u32 = 6;
const F32: u32 = 7;

const PREAMBLE: usize = 0x1c;
const META: usize = 4;
const MATERIALS: usize = 8;
const SKIN: usize = 12;
pub(crate) const ANIMATION: usize = 16;
const AREAS: usize = 0x1c;
const MESH: usize = 52;
const RANGE: usize = 12;
const DESCRIPTOR: usize = 16;
const JOINT_SIZE: usize = 36;
const NONE: u32 = u32::MAX;
/// Joints are kept in two bytes, and this one says that there is none before it.
pub const NO_PARENT: u16 = u16::MAX;
/// A direction that is shorter points up.
const SHORTEST: f64 = 1e-6;

#[derive(Debug, PartialEq)]
pub enum Problem {
    /// The file holds an animation and no mesh.
    AnimationOnly,
    Broken(String),
}

impl std::fmt::Display for Problem {
    fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result {
        to.write_str(match self {
            Self::AnimationOnly => "it holds an animation, no model",
            Self::Broken(own) => own,
        })
    }
}

pub(crate) type Read<T> = Result<T, Problem>;

pub(crate) fn broken<T>(words: impl Into<String>) -> Read<T> {
    Err(Problem::Broken(words.into()))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Element {
    pub semantic: u32,
    pub storage: u32,
    pub interpretation: u32,
    pub count: usize,
}

fn size_of(storage: u32) -> Option<usize> {
    match storage {
        U16 | F16 => Some(2),
        U32 | F32 => Some(4),
        _ => None,
    }
}

impl Element {
    pub fn size(&self) -> usize {
        size_of(self.storage).unwrap_or(0) * self.count
    }

    fn is_packed(&self) -> bool {
        self.storage == U32 && self.count == 1
    }
}

/// Four joints of each vertex and how much each of them moves it, in parts of 255.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Influences {
    pub joints: Vec<[u8; 4]>,
    pub weights: Vec<[u8; 4]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub material: u32,
    pub first: u32,
    pub count: u32,
}

/// One mesh record. A list for the vertices is empty where the file has none.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub name: String,
    pub format: Vec<Element>,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// The fourth number is the side on which the third direction lies.
    pub tangents: Vec<[f32; 4]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[u8; 4]>,
    /// The heaviest four of each vertex first.
    pub influences: Vec<Influences>,
    pub indices: Vec<u32>,
    pub groups: Vec<Group>,
    pub is_skinned: bool,
    /// The second texture coordinates: broken pieces fly by them, and the logo of an owner lies on a cloth by them.
    pub second_uvs: Vec<[f32; 2]>,
    /// What broken pieces fly by: the colour as it is stored.
    pub pivots: Vec<[f32; 3]>,
}

#[derive(Clone, Debug)]
pub struct Joint {
    pub name: String,
    /// FNV-1a of the name's bytes, by which animations name a joint.
    pub hash: u32,
    pub parent: u16,
    /// The way back from the pose in which the mesh stands: x, y, z, w.
    pub rotation: [f64; 4],
    pub translation: [f32; 3],
}

#[derive(Clone, Debug, Default)]
pub struct Material {
    pub name: String,
    pub texture: String,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub skeleton: Vec<Joint>,
    pub is_skinned: bool,
}

/// UTF-8 where it is, else a letter for each byte (names of 3ds Max).
fn words(raw: &[u8]) -> String {
    std::str::from_utf8(raw)
        .map_or_else(|_| raw.iter().map(|&byte| char::from(byte)).collect(), str::to_string)
}

pub fn fnv1a(raw: &[u8]) -> u32 {
    raw.iter().fold(0x811c_9dc5, |hash, &byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

/// A half float as a single one, which has all its values.
pub fn half(bits: u16) -> f32 {
    let (sign, exponent, fraction) =
        (u32::from(bits >> 15) << 31, u32::from(bits >> 10 & 31), u32::from(bits & 1023));
    let size = match exponent {
        0 => (fraction as f32 * f32::from_bits((127 - 24) << 23)).to_bits(),
        31 => 0x7f80_0000 | fraction << 13,
        _ => (exponent + 127 - 15) << 23 | fraction << 13,
    };
    f32::from_bits(sign | size)
}

/// A list of records in the file.
#[derive(Clone, Copy)]
pub(crate) struct List {
    pub start: usize,
    pub count: usize,
    pub stride: usize,
}

impl List {
    pub fn at(&self, index: usize) -> usize {
        self.start + index * self.stride
    }
}

pub(crate) struct File<'a> {
    data: &'a [u8],
    is_big: bool,
}

impl<'a> File<'a> {
    pub fn new(data: &'a [u8]) -> Read<Self> {
        if data.len() < PREAMBLE || !data.starts_with(b"RDM") {
            return broken("not an rdm");
        }
        if data[3] > 1 {
            return broken(format!("byte order {}", data[3]));
        }
        let file = Self { data, is_big: data[3] == 0 };
        if file.long(4)? != 0x14 { broken("bad beginning") } else { Ok(file) }
    }

    fn bytes(&self, at: usize, length: usize) -> Read<&'a [u8]> {
        match at.checked_add(length).and_then(|end| self.data.get(at..end)) {
            Some(found) => Ok(found),
            None => {
                broken(format!("{length} bytes at {at:#x} run past the end {:#x}", self.data.len()))
            }
        }
    }

    pub fn long(&self, at: usize) -> Read<u32> {
        let raw = self.bytes(at, 4)?.try_into().unwrap_or_default();
        Ok(if self.is_big { u32::from_be_bytes(raw) } else { u32::from_le_bytes(raw) })
    }

    pub fn pointer(&self, at: usize) -> Read<usize> {
        self.long(at).map(|value| value as usize)
    }

    pub fn floats<const N: usize>(&self, at: usize) -> Read<[f32; N]> {
        let mut found = [0.0; N];
        for (place, one) in found.iter_mut().enumerate() {
            *one = f32::from_bits(self.long(at + 4 * place)?);
        }
        Ok(found)
    }

    /// The list at *payload*. How many records it has and how large they are stands before it.
    pub fn list(&self, payload: usize) -> Read<List> {
        if payload < 8 {
            return broken(format!("no list at {payload:#x}"));
        }
        let (count, stride) = (self.pointer(payload - 8)?, self.pointer(payload - 4)?);
        let Some(size) = count.checked_mul(stride) else {
            return broken(format!("{count} records of {stride} bytes"));
        };
        self.bytes(payload, size)?;
        Ok(List { start: payload, count, stride })
    }

    fn raw_words(&self, payload: usize) -> Read<&'a [u8]> {
        if payload == 0 {
            return Ok(&[]);
        }
        let list = self.list(payload)?;
        if list.stride != 1 {
            return broken(format!("letters of {} bytes", list.stride));
        }
        self.bytes(list.start, list.count)
    }

    pub fn words(&self, payload: usize) -> Read<String> {
        self.raw_words(payload).map(words)
    }

    pub fn root(&self) -> Read<usize> {
        let list = self.list(self.pointer(0x10)?)?;
        if list.count != 1 || list.stride < 20 {
            broken("bad first record")
        } else {
            Ok(list.start)
        }
    }

    fn format(&self, record: usize) -> Read<Vec<Element>> {
        let at = self.pointer(record + 4)?;
        if at == 0 {
            return broken("no vertex format");
        }
        let list = self.list(self.pointer(at)?)?;
        if list.stride != DESCRIPTOR {
            return broken(format!("vertex elements of {} bytes", list.stride));
        }
        (0..list.count)
            .map(|index| {
                let at = list.at(index);
                let one = Element {
                    semantic: self.long(at)?,
                    storage: self.long(at + 4)?,
                    interpretation: self.long(at + 8)?,
                    count: self.pointer(at + 12)?,
                };
                // No vertex has more numbers than a matrix; a larger count is no format.
                if size_of(one.storage).is_none() || one.count > 0xffff {
                    return broken(format!(
                        "{} numbers of the kind {} in a vertex",
                        one.count, one.storage
                    ));
                }
                Ok(one)
            })
            .collect()
    }

    fn mesh(&self, record: usize, pieces: bool) -> Read<Mesh> {
        let skeleton = self.long(record + 24)? as i32;
        let name = self.pointer(record)?;
        let name = if name == 0 { String::new() } else { self.words(self.pointer(name)?)? };
        let format = self.format(record)?;
        let kind = self.pointer(record + 8)?;
        let kind = if kind == 0 { U16 } else { self.long(kind)? };
        if !matches!(kind, U16 | U32) {
            return broken(format!("indices of the kind {kind}"));
        }
        let vertices = self.list(self.pointer(record + 12)?)?;
        let stride: usize = format.iter().map(Element::size).sum();
        if vertices.stride != stride {
            return broken(format!(
                "vertices of {} bytes, but the format has {stride}",
                vertices.stride
            ));
        }
        let raw = self.bytes(vertices.start, vertices.stride * vertices.count)?;
        let buffer =
            Buffer { raw, count: vertices.count, stride, format: &format, is_big: self.is_big };
        let mut mesh = buffer.mesh()?;
        mesh.second_uvs = buffer.second_uvs();
        if pieces {
            mesh.pivots = buffer.pivots()?;
        }
        let indices = self.list(self.pointer(record + 16)?)?;
        if Some(indices.stride) != size_of(kind) {
            return broken(format!("indices of {} bytes, but of the kind {kind}", indices.stride));
        }
        mesh.indices = self
            .bytes(indices.start, indices.stride * indices.count)?
            .chunks_exact(indices.stride)
            .map(|one| number(one, self.is_big))
            .collect();
        if let Some(&highest) = mesh.indices.iter().max()
            && highest as usize >= mesh.positions.len()
        {
            return broken(format!("index {highest} of {} vertices", mesh.positions.len()));
        }
        let groups = self.list(self.pointer(record + 20)?)?;
        if groups.stride < RANGE {
            return broken(format!("groups of {} bytes", groups.stride));
        }
        for index in 0..groups.count {
            let at = groups.at(index);
            let one = Group {
                first: self.long(at)?,
                count: self.long(at + 4)?,
                material: self.long(at + 8)?,
            };
            if u64::from(one.first) + u64::from(one.count) > mesh.indices.len() as u64 {
                return broken(format!(
                    "group {}+{} of {} indices",
                    one.first,
                    one.count,
                    mesh.indices.len()
                ));
            }
            mesh.groups.push(one);
        }
        mesh.is_skinned =
            skeleton >= 0 || format.iter().any(|one| matches!(one.semantic, JOINT | WEIGHT));
        mesh.name = name;
        mesh.format = format;
        Ok(mesh)
    }

    /// Put skeleton *index* of the file behind the *joints* that are there.
    fn joints(&self, skin: usize, index: usize, joints: &mut Vec<Joint>) -> Read<()> {
        let list = self.list(skin)?;
        if list.stride < 4 || index >= list.count {
            return broken(format!("skeleton {index} of {}", list.count));
        }
        let list = self.list(self.pointer(list.at(index))?)?;
        if list.stride < JOINT_SIZE {
            return broken(format!("joints of {} bytes", list.stride));
        }
        let first = joints.len();
        if first + list.count >= usize::from(NO_PARENT) {
            return broken("too many joints");
        }
        for index in 0..list.count {
            let at = list.at(index);
            let raw = self.raw_words(self.pointer(at)?)?;
            let parent = match self.long(at + 32)? {
                NONE => NO_PARENT,
                parent if parent as usize >= index => {
                    return broken(format!("joint {index} hangs on {parent}"));
                }
                parent => (parent as usize + first) as u16,
            };
            joints.push(Joint {
                name: words(raw),
                hash: fnv1a(raw),
                parent,
                rotation: turned_back(self.floats(at + 16)?),
                translation: self.floats(at + 4)?,
            });
        }
        Ok(())
    }
}

/// The other way round and of length 1, in the usual order.
fn turned_back(stored: [f32; 4]) -> [f64; 4] {
    let [x, y, z, w] = stored.map(f64::from);
    let length = (x * x + y * y + z * z + w * w).sqrt();
    let length = if length == 0.0 { 1.0 } else { length };
    [-x / length, -y / length, -z / length, w / length]
}

fn number(raw: &[u8], is_big: bool) -> u32 {
    // Nearly all files are so: read at once, not byte by byte.
    match raw {
        [a, b, c, d] if !is_big => return u32::from_le_bytes([*a, *b, *c, *d]),
        [a, b] if !is_big => return u16::from_le_bytes([*a, *b]).into(),
        _ => {}
    }
    let add = |sum: u32, &byte: &u8| sum << 8 | u32::from(byte);
    if is_big { raw.iter().fold(0, add) } else { raw.iter().rev().fold(0, add) }
}

fn length(of: [f64; 3]) -> f64 {
    (of[0] * of[0] + of[1] * of[1] + of[2] * of[2]).sqrt()
}

fn unit(of: [f64; 3]) -> [f64; 3] {
    let length = length(of);
    if length >= SHORTEST { of.map(|one| one / length) } else { [0.0, 1.0, 0.0] }
}

/// The vertices of a mesh as they are stored.
struct Buffer<'a> {
    raw: &'a [u8],
    count: usize,
    stride: usize,
    format: &'a [Element],
    is_big: bool,
}

impl Buffer<'_> {
    fn find(&self, semantic: u32) -> Option<usize> {
        self.format.iter().position(|one| one.semantic == semantic)
    }

    /// What element *index* has for each vertex.
    fn each(&self, index: usize) -> impl Iterator<Item = &[u8]> {
        let at: usize = self.format[..index].iter().map(Element::size).sum();
        let size = self.format[index].size();
        self.raw.chunks_exact(self.stride).map(move |vertex| &vertex[at..at + size])
    }

    fn packed(&self, index: usize) -> Vec<[u8; 4]> {
        self.each(index).map(|raw| number(raw, self.is_big).to_le_bytes()).collect()
    }

    /// The first N numbers of an element for each vertex.
    fn floats<const N: usize>(&self, index: usize) -> Vec<[f32; N]> {
        let storage = self.format[index].storage;
        let size = size_of(storage).unwrap_or(4);
        // Which kind it is, is asked once and not for each number.
        let all = |one: fn(&[u8], bool) -> f32| {
            let of =
                |raw: &[u8], place: usize| one(&raw[place * size..(place + 1) * size], self.is_big);
            self.each(index).map(|raw| std::array::from_fn(|place| of(raw, place))).collect()
        };
        match storage {
            F16 => all(|raw, is_big| half(number(raw, is_big) as u16)),
            F32 => all(|raw, is_big| f32::from_bits(number(raw, is_big))),
            _ => all(|raw, is_big| number(raw, is_big) as f32),
        }
    }

    /// A direction for each vertex as it is stored: a byte goes from -1 to 1.
    fn directions(&self, index: usize) -> Read<Vec<[f64; 3]>> {
        let one = self.format[index];
        if one.is_packed() {
            let (scale, more) = (2.0 / 255.0, -1.0);
            let wide =
                |raw: [u8; 4]| std::array::from_fn(|axis| f64::from(raw[axis]) * scale + more);
            return Ok(self.packed(index).into_iter().map(wide).collect());
        }
        if matches!(one.storage, F16 | F32) && one.count >= 3 {
            return Ok(self.floats::<3>(index).into_iter().map(|one| one.map(f64::from)).collect());
        }
        broken(format!("a direction of {} numbers of the kind {}", one.count, one.storage))
    }

    fn mesh(&self) -> Read<Mesh> {
        if self.stride == 0 {
            return broken("empty vertex format");
        }
        let Some(position) = self.find(POSITION) else {
            return broken("no position in the vertex format");
        };
        if self.format[position].count < 3 {
            return broken("a position of fewer than three numbers");
        }
        let mut mesh = Mesh { positions: self.floats(position), ..Mesh::default() };
        let normals = match self.find(NORMAL) {
            Some(index) => self.directions(index)?.into_iter().map(unit).collect(),
            None => Vec::new(),
        };
        if let Some(index) = self.find(TANGENT) {
            let tangents: Vec<[f64; 3]> = self.directions(index)?.into_iter().map(unit).collect();
            let sides = match self.find(BITANGENT) {
                Some(index) if !normals.is_empty() => self.directions(index)?,
                _ => Vec::new(),
            };
            let side = |place: usize| {
                let (Some(n), Some(t), Some(b)) =
                    (normals.get(place), tangents.get(place), sides.get(place))
                else {
                    return 1.0;
                };
                let across = [
                    n[1] * t[2] - n[2] * t[1],
                    n[2] * t[0] - n[0] * t[2],
                    n[0] * t[1] - n[1] * t[0],
                ];
                if across[0] * b[0] + across[1] * b[1] + across[2] * b[2] < 0.0 {
                    -1.0
                } else {
                    1.0
                }
            };
            mesh.tangents = tangents
                .iter()
                .enumerate()
                .map(|(place, one)| [one[0] as f32, one[1] as f32, one[2] as f32, side(place)])
                .collect();
        }
        mesh.normals =
            normals.into_iter().map(|one: [f64; 3]| one.map(|number| number as f32)).collect();
        if let Some(index) = self.find(TEXCOORD) {
            let one = self.format[index];
            if one.count < 2 || one.storage == U32 {
                return broken("texture coordinates of an unknown kind");
            }
            mesh.uvs = self.floats(index);
        }
        if let Some(index) = self.find(COLOR) {
            let one = self.format[index];
            mesh.colors = if one.is_packed() {
                self.packed(index)
            } else if one.storage == F16 && one.count == 4 {
                let byte =
                    |value: f32| (f64::from(value).clamp(0.0, 1.0) * 255.0).round_ties_even() as u8;
                self.floats::<4>(index).into_iter().map(|one| one.map(byte)).collect()
            } else {
                return broken("a colour of an unknown kind");
            };
        }
        mesh.influences = self.influences();
        Ok(mesh)
    }

    fn all_packed(&self, semantic: u32) -> Vec<Vec<[u8; 4]>> {
        let is = |one: &Element| one.semantic == semantic && one.is_packed();
        (0..self.format.len())
            .filter(|&index| is(&self.format[index]))
            .map(|index| self.packed(index))
            .collect()
    }

    /// Sets of four joints. Where a vertex has more than one set (portraits of 1800), the heaviest come first and
    /// equal ones as in the file; sets that no vertex needs are left out.
    fn influences(&self) -> Vec<Influences> {
        let (mut joints, mut weights) = (self.all_packed(JOINT), self.all_packed(WEIGHT));
        if joints.len() < 2 {
            return joints
                .pop()
                .map(|joints| Influences {
                    weights: if weights.is_empty() {
                        vec![[255, 0, 0, 0]; joints.len()]
                    } else {
                        weights.swap_remove(0)
                    },
                    joints,
                })
                .into_iter()
                .collect();
        }
        let ranked: Vec<Vec<(u8, u8)>> = (0..self.count)
            .map(|vertex| {
                let sets = joints.iter().zip(&weights);
                let pairs = sets
                    .flat_map(|(joints, weights)| weights[vertex].into_iter().zip(joints[vertex]));
                let mut pairs: Vec<(u8, u8)> = pairs.filter(|(weight, _)| *weight != 0).collect();
                pairs.sort_by_key(|(weight, _)| std::cmp::Reverse(*weight));
                pairs
            })
            .collect();
        let sets = ranked.iter().map(Vec::len).max().unwrap_or(0).div_ceil(4).max(1);
        let pair = |vertex: &[(u8, u8)], place: usize| vertex.get(place).copied().unwrap_or((0, 0));
        (0..sets)
            .map(|set| Influences {
                joints: ranked
                    .iter()
                    .map(|one| std::array::from_fn(|place| pair(one, set * 4 + place).1))
                    .collect(),
                weights: ranked
                    .iter()
                    .map(|one| std::array::from_fn(|place| pair(one, set * 4 + place).0))
                    .collect(),
            })
            .collect()
    }

    fn second_uvs(&self) -> Vec<[f32; 2]> {
        let is_uv =
            |one: &Element| one.semantic == TEXCOORD && one.count >= 2 && one.storage != U32;
        let second = (0..self.format.len()).filter(|&index| is_uv(&self.format[index])).nth(1);
        second.map_or(Vec::new(), |index| self.floats(index))
    }

    fn pivots(&self) -> Read<Vec<[f32; 3]>> {
        let pivots = match self.find(COLOR) {
            None => Vec::new(),
            Some(index) if self.format[index].is_packed() => {
                let part = |raw: [u8; 4]| {
                    std::array::from_fn(|axis| (f64::from(raw[axis]) / 255.0) as f32)
                };
                self.packed(index).into_iter().map(part).collect()
            }
            Some(index) if self.format[index].count >= 3 => self.floats(index),
            Some(_) => return broken("a colour of fewer than three numbers"),
        };
        Ok(pivots)
    }
}

/// The areas in the picture below which a file of Anno 117 wants simpler meshes; empty: it has none of its own.
pub fn own_areas(data: &[u8]) -> Read<Vec<f32>> {
    let file = File::new(data)?;
    let root = file.list(file.pointer(0x10)?)?;
    let at = if root.stride >= AREAS + 4 { file.pointer(root.start + AREAS)? } else { 0 };
    let list = if at == 0 { return Ok(Vec::new()) } else { file.list(at)? };
    (0..list.count).map(|index| Ok(file.floats::<1>(list.start + 4 * index)?[0])).collect()
}

/// Read a model. *pieces*: also what its broken pieces fly by.
pub fn read(data: &[u8], pieces: bool) -> Read<Model> {
    let file = File::new(data)?;
    let root = file.root()?;
    let meta = file.pointer(root + META)?;
    if meta == 0 {
        let animated = file.long(root + ANIMATION)? != 0;
        return if animated {
            Err(Problem::AnimationOnly)
        } else {
            broken("neither a mesh nor an animation")
        };
    }
    let skin = file.pointer(root + SKIN)?;
    let list = file.list(meta)?;
    if list.stride < MESH || list.count < 1 {
        return broken(format!("{} mesh records of {} bytes", list.count, list.stride));
    }
    let mut has_skeleton = skin != 0;
    let (mut skeleton, mut parts) = (Vec::new(), HashMap::new());
    let mut meshes = Vec::new();
    for index in 0..list.count {
        let record = list.at(index);
        let mut mesh = match file.mesh(record, pieces) {
            Ok(mesh) => mesh,
            Err(problem) if index == 0 => return Err(problem),
            // A broken later record ends the model.
            Err(_) => break,
        };
        let part = file.long(record + 24)?;
        if has_skeleton && part != NONE {
            has_skeleton = joined(&file, skin, part, &mut skeleton, &mut parts, &mut mesh).is_ok();
        }
        meshes.push(mesh);
    }
    if !has_skeleton {
        skeleton.clear();
    }
    let mut materials = Vec::new();
    let at = file.pointer(root + MATERIALS)?;
    if at != 0 {
        let list = file.list(at)?;
        for index in 0..list.count {
            let record = file.pointer(list.at(index))?;
            materials.push(if record == 0 {
                Material::default()
            } else {
                Material {
                    name: file.words(file.pointer(record)?)?,
                    texture: file.words(file.pointer(record + 4)?)?,
                }
            });
        }
    }
    let is_skinned = skin != 0 || meshes.iter().any(|one| one.is_skinned);
    Ok(Model { meshes, materials, skeleton, is_skinned })
}

/// Count the joints of *mesh* on to where its part of the skeleton begins.
fn joined(
    file: &File,
    skin: usize,
    part: u32,
    skeleton: &mut Vec<Joint>,
    parts: &mut HashMap<u32, usize>,
    mesh: &mut Mesh,
) -> Read<()> {
    let first = match parts.get(&part) {
        Some(&first) => first,
        None => {
            let first = skeleton.len();
            file.joints(skin, part as usize, skeleton)?;
            parts.insert(part, first);
            first
        }
    };
    let highest = mesh.influences.iter().flat_map(|one| one.joints.iter().flatten()).max();
    if first == 0 || highest.is_none() {
        return Ok(());
    }
    if highest.map_or(0, |&highest| usize::from(highest)) + first > 255 {
        return broken("a joint does not fit into a byte");
    }
    for joint in mesh.influences.iter_mut().flat_map(|one| one.joints.iter_mut().flatten()) {
        *joint += first as u8;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats_have_their_value() {
        assert_eq!(half(0x3c00), 1.0);
        assert_eq!(half(0xc000), -2.0);
        assert_eq!(half(0x3555), 0.333_251_95);
        assert_eq!(half(0x0001), 5.960_464_5e-8);
        assert_eq!(half(0x0400), 6.103_515_6e-5);
        assert_eq!(half(0x8000).to_bits(), (-0.0f32).to_bits());
        assert!(half(0x7c00).is_infinite() && half(0x7e00).is_nan());
    }

    #[test]
    fn the_heaviest_joints_come_first() {
        let format = [JOINT, JOINT, WEIGHT, WEIGHT].map(|semantic| Element {
            semantic,
            storage: U32,
            interpretation: 0,
            count: 1,
        });
        let raw = [1, 2, 3, 4, 5, 6, 7, 8, 10, 50, 0, 20, 50, 5, 0, 0];
        let buffer = Buffer { raw: &raw, count: 1, stride: 16, format: &format, is_big: false };
        let found = buffer.influences();
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].joints[0], found[0].weights[0]), ([2, 5, 4, 1], [50, 50, 20, 10]));
        assert_eq!((found[1].joints[0], found[1].weights[0]), ([6, 0, 0, 0], [5, 0, 0, 0]));
    }

    #[test]
    fn broken_files_are_told_and_do_not_end_the_program() {
        assert!(read(b"", false).is_err());
        assert!(read(b"RDM\x01", false).is_err());
        let mut data = vec![0; 200];
        data[..8].copy_from_slice(b"RDM\x01\x14\0\0\0");
        for at in 8..200 {
            data[at] = 0xff;
            assert!(read(&data, true).is_err());
        }
    }

    #[test]
    fn names_have_the_hash_of_the_game() {
        assert_eq!(fnv1a(b""), 0x811c_9dc5);
        assert_eq!(fnv1a(b"a"), 0xe40c_292c);
        assert_eq!(words(b"Gel\xe4nder"), "Geländer");
    }
}
