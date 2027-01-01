//! Anno 1800: the holes that damage burns into a model. PROVEN (Anno1800.exe; ANNO1800-MATERIALS-SHADERS-MAP.md, "Burnt
//! holes in damaged models").
//!
//! The .bfg beside a .cfg says where they are, spheres in the space of the object (`DamageImpacts`), and for each of its
//! MODEL entries where it is solid (`VoxelVolume`), so that the shader knows where one sees through. A bit of
//! `RenderPropertyFlags` switches it on. Not the hits count: how many are open follows from the hit points that are lost,
//! and which of them from where the object lies in memory (0x141ca637e).
use crate::cfg::{Node, rotated, unit};
use crate::filedb::{Entry, Held, bytes, child, read};
use crate::game::{Game, Which};
use crate::operands::place;
use crate::program::Program;

/// `movzx eax, [the byte of damage]`, `mov ecx, the most`, not above the count, one more, times the byte, `sar rax, ??` and
/// `and eax, ??` of the address, divided by the count, `shr ecx, ??`.
const OPEN: (u64, &str) = (
    0x1_41CA_637E,
    "0fb6442460b9????????443bd941b901000000458bc1410f46cb33d2ffc10fafc8488d46b048c1f8??83e0??41f7f3418bc1c1e9??",
);
/// `mov eax, [flags]`, `bt eax, ??`, over the reader of the places when it is not set.
const SWITCH: (u64, &str) = (0x1_41CC_6176, "418b4424380fbae0??0f8346070000");
/// `lea rdx, [path]`, `lea rcx, [rbp]` or `[rbp+20h]`, `call`.
const INSIDE: (u64, &str) = (0x1_41D9_38B5, "488d15????????488d4d00e8????????9048c7");
const NOISE: (u64, &str) = (0x1_41E6_6807, "488d15????????488d4d20e8????????9048c745b8");
/// Of a cell to the number that the card reads.
const LAYERS: usize = 2;

/// How the exe opens them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    /// So many at once at the most.
    most: u32,
    shift: u32,
    /// How many different first holes an object can have.
    pub starts: u32,
}

impl Opening {
    /// Which of the *count* holes are open in an object with that byte of *damage*, a bit each. *start*: which of them is
    /// the first; the game takes the place of the object in memory.
    pub fn open(&self, count: usize, damage: u8, start: u32) -> u32 {
        let count = count as u32;
        if count == 0 || count > u8::BITS {
            return 0;
        }
        let many = ((count.min(self.most) + 1) * u32::from(damage)) >> self.shift;
        let row = ((1 << many) - 1) << (start % self.starts.max(1) % count);
        (row & ((1 << count) - 1)) | (row >> count)
    }
}

/// Where a model is solid: a byte a cell, x fastest, then y, then z.
#[derive(Clone, Debug, PartialEq)]
pub struct Cells {
    pub size: [usize; 3],
    /// Its lowest corner and the width of a cell, in the space of the mesh.
    pub start: [f32; 3],
    pub wide: f32,
    pub solid: Vec<u8>,
}

impl Cells {
    /// Without a grid the game binds no picture and the shader reads zeros: nothing is solid, one sees through every hole.
    fn none() -> Self {
        Self { size: [1; 3], start: [0.0; 3], wide: 1.0, solid: vec![0] }
    }
}

/// The holes of one MODEL, each a middle and a radius in the space of its mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Holes {
    pub spheres: Vec<[f32; 4]>,
    pub cells: Cells,
}

/// A picture of so many texels a side, its levels one after the other.
#[derive(Clone, Debug)]
pub struct Levels {
    pub side: usize,
    /// Of each level all layers.
    pub levels: Vec<Vec<u8>>,
}

#[derive(Clone, Debug)]
pub struct Burnt {
    pub opening: Opening,
    bit: u32,
    /// The walls and floors behind a hole: a floor, a wall; red, green, blue, alpha.
    pub inside: Levels,
    /// What makes their edges uneven: a cube of one byte.
    pub noise: Levels,
}

impl Burnt {
    /// None: the other game has none. Err: what was NOT FOUND.
    pub fn read(game: &Game) -> Result<Option<Self>, String> {
        if game.which != Which::Anno1800 {
            return Ok(None);
        }
        let program = Program::open(&game.exe())?;
        let (_, code) =
            program.located(OPEN.0, OPEN.1).ok_or("in the exe: how many holes damage opens")?;
        let number = |at: usize| u32::from(code[at]);
        let opening = Opening { most: number(6), shift: number(52), starts: number(43) + 1 };
        let (_, code) =
            program.located(SWITCH.0, SWITCH.1).ok_or("in the exe: the switch of burnt holes")?;
        let bit =
            1u32.checked_shl(u32::from(code[8])).ok_or("in the exe: the switch of burnt holes")?;
        let picture = |(at, code): (u64, &str)| {
            let found = program.located(at, code).and_then(|(at, code)| place(at, &code, 7, 7));
            let path = found
                .and_then(|own| program.wide_text(own))
                .ok_or("the path of a picture of burnt holes")?;
            let path = game.pick(&path).ok_or(path)?;
            game.bytes(&path).map(|own| (own, path))
        };
        let (inside, path) = picture(INSIDE)?;
        let inside = layers(&inside).ok_or(path)?;
        let (noise, path) = picture(NOISE)?;
        let noise = cube(&noise).ok_or(path)?;
        Ok(Some(Self { opening, bit, inside, noise }))
    }

    /// What damage does to that .cfg. None: nothing.
    pub fn of(&self, game: &Game, cfg: &str) -> Option<Damaged> {
        let root = Node::read(&String::from_utf8_lossy(&game.bytes(cfg).ok()?));
        if crate::material::flags(&root) & self.bit == 0 {
            return None;
        }
        let file = game.bytes(&format!("{}.bfg", cfg.strip_suffix(".cfg")?)).ok()?;
        Some(Damaged { root, file })
    }
}

/// A .cfg that can get holes, and the .bfg beside it.
#[derive(Clone, Debug)]
pub struct Damaged {
    root: Node,
    file: Vec<u8>,
}

impl Damaged {
    /// The holes of its MODEL number *entry*. None: it has none.
    pub fn holes(&self, entry: usize) -> Option<Holes> {
        holes(&self.file, self.root.entries("models", "MODEL").nth(entry)?, entry)
    }
}

fn four<const N: usize>(data: Option<&[u8]>) -> Option<[[u8; 4]; N]> {
    let (all, rest) = data?.as_chunks::<4>();
    all.try_into().ok().filter(|_| rest.is_empty())
}

fn holes(file: &[u8], model: &Node, entry: usize) -> Option<Holes> {
    let nodes = read(file)?;
    let own = child(&nodes, "Config")?;
    let count = usize::from(*bytes(own, "NumDamageImpacts")?.first()?);
    let (all, rest) = bytes(own, "DamageImpacts")?.as_chunks::<16>();
    if count == 0 || all.len() != count || count > u8::BITS as usize || !rest.is_empty() {
        return None;
    }
    let models = child(own, "Models").unwrap_or_default();
    let mut lists = models.iter().filter_map(|own| match &own.held {
        Held::Nodes(own) => Some(&own[..]),
        Held::Bytes(_) => None,
    });
    // The other reader of this saw it one step deeper in some files.
    let own = lists.nth(entry).and_then(|own| {
        let inner = child(own, "Config").and_then(|own| child(own, "VoxelVolume"));
        inner.or_else(|| child(own, "VoxelVolume"))
    });
    let cells = own.and_then(cells).unwrap_or_else(Cells::none);
    let spheres = all.iter().map(|own| {
        let own = four::<4>(Some(own)).unwrap_or_default().map(f32::from_le_bytes);
        in_model(own.map(f64::from), model).map(|own| own as f32)
    });
    Some(Holes { spheres: spheres.collect(), cells })
}

fn cells(own: &[Entry]) -> Option<Cells> {
    let size =
        four::<3>(bytes(own, "VoxelDimensions"))?.map(|own| u32::from_le_bytes(own) as usize);
    let start = four::<3>(bytes(own, "VoxelStartOS"))?.map(f32::from_le_bytes);
    let [wide] = four::<1>(bytes(own, "VoxelSizeOS"))?.map(f32::from_le_bytes);
    let solid = bytes(own, "Voxels")?.to_vec();
    let all = size.iter().try_fold(1_usize, |all, own| all.checked_mul(*own))?;
    (all > 0 && solid.len() == all && wide > 0.0).then_some(Cells { size, start, wide, solid })
}

/// A sphere of the object in the space of the mesh of *model*: back through each of its steps (0x141cb1770).
fn in_model([x, y, z, mut radius]: [f64; 4], model: &Node) -> [f64; 4] {
    let mut middle = [x, y, z];
    let steps = model.child("transformer").into_iter().flat_map(|own| &own.children);
    for step in steps.filter(|own| own.is_type("ORIENTATION_TRANSFORM")) {
        let number = |name: &str, usual| step.number(name).unwrap_or(usual);
        let at = ["x", "y", "z"].map(|side| number(&format!("position.{side}"), 0.0));
        let turned = ["x", "y", "z"].map(|side| -number(&format!("rotation.{side}"), 0.0));
        let scale = number("scale", 1.0);
        let turned = unit([turned[0], turned[1], turned[2], number("rotation.w", 1.0)]);
        let moved = std::array::from_fn(|side| middle[side] - at[side]);
        middle = rotated(turned, moved).map(|own| own / scale);
        radius /= scale;
    }
    [middle[0], middle[1], middle[2], radius]
}

/// Where the words of the head of a .dds file stand.
const HIGH: usize = 12;
const WIDE: usize = 16;
const DEEP: usize = 24;
const LEVEL_COUNT: usize = 28;
const HEAD: usize = 128;

fn word(file: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// A square BC7 picture of two layers.
fn layers(file: &[u8]) -> Option<Levels> {
    const LONG_HEAD: usize = HEAD + 20;
    const BC7: [usize; 2] = [98, 99]; // DXGI_FORMAT_BC7_UNORM and _SRGB
    let side = word(file, WIDE)?;
    let fits = file.get(84..88)? == b"DX10" && BC7.contains(&word(file, HEAD)?);
    if !fits || word(file, HIGH)? != side || word(file, HEAD + 12)? != LAYERS || side == 0 {
        return None;
    }
    let mut levels = vec![Vec::new(); word(file, LEVEL_COUNT)?.clamp(1, 16)];
    let mut left = file.get(LONG_HEAD..)?;
    for _ in 0..LAYERS {
        for (level, all) in levels.iter_mut().enumerate() {
            let side = (side >> level).max(1);
            let own;
            (own, left) = left.split_at_checked(side.div_ceil(4).pow(2) * 16)?;
            let mut pixels = vec![0; side * side * 4];
            crate::bc7::unpack(own, side, &mut pixels)?;
            all.extend(pixels);
        }
    }
    Some(Levels { side, levels })
}

/// A cube of one byte a texel.
pub(crate) fn cube(file: &[u8]) -> Option<Levels> {
    let side = word(file, WIDE)?;
    let is_bytes = word(file, 88)? == 8;
    if !is_bytes || side == 0 || word(file, HIGH)? != side || word(file, DEEP)? != side {
        return None;
    }
    let mut left = file.get(HEAD..)?;
    let mut levels = Vec::new();
    for level in 0..word(file, LEVEL_COUNT)?.clamp(1, 16) {
        let own;
        (own, left) = left.split_at_checked((side >> level).max(1).pow(3))?;
        levels.push(own.to_vec());
    }
    Some(Levels { side, levels })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: Opening = Opening { most: 4, shift: 8, starts: 32 };

    #[test]
    fn more_damage_opens_more_holes() {
        let many = |count, damage| RULE.open(count, damage, 0).count_ones();
        assert_eq!([many(3, 0), many(3, 63), many(3, 64), many(3, 255)], [0, 0, 1, 3]);
        assert_eq!([many(8, 51), many(8, 52), many(8, 255), many(0, 255)], [0, 1, 4, 0]);
        // The row goes around: the last, then the first.
        assert_eq!(RULE.open(3, 128, 2), 0b101);
        assert_eq!(RULE.open(8, 255, 7), 0b1000_0111);
    }

    #[test]
    fn a_hole_goes_back_through_the_steps_of_its_model() {
        let text = "<Config><Transformer><Config><ConfigType>ORIENTATION_TRANSFORM</ConfigType>
            <Position.x>1</Position.x><Rotation.y>1</Rotation.y><Rotation.w>0</Rotation.w><Scale>2</Scale>
            </Config></Transformer></Config>";
        let root = Node::read(text);
        let own = in_model([3.0, 2.0, 4.0, 1.0], root.child("config").unwrap());
        let wanted = [-1.0, 1.0, -2.0, 0.5];
        assert!(own.iter().zip(wanted).all(|(own, wanted)| (own - wanted).abs() < 1e-9), "{own:?}");
    }

    #[test]
    #[ignore = "needs the installed game: ANNO_1800"]
    fn the_airships_have_holes() {
        let game = Game::open(std::env::var_os("ANNO_1800").unwrap().as_ref()).unwrap();
        let burnt = Burnt::read(&game).unwrap().unwrap();
        assert_eq!((burnt.opening, burnt.bit), (RULE, 0x1_0000));
        assert_eq!((burnt.inside.side, burnt.noise.side), (128, 64));
        let cfg = "data/cdlc04/graphics/vehicles/skinpack_airships/airship_01/airships.cfg";
        let own = burnt.of(&game, cfg).unwrap();
        let all: Vec<_> = (0..12).map(|entry| own.holes(entry)).collect();
        for own in all.iter().flatten() {
            println!(
                "{:?} cells from {:?}, spheres {:?}",
                own.cells.size, own.cells.start, own.spheres
            );
        }
        assert!(
            all.iter()
                .flatten()
                .any(|own| own.cells.size == [20, 28, 52] && own.spheres.len() == 3)
        );
    }

    /// Counted by the reader of the chat of the archives on 2026-12-27 as well.
    #[test]
    #[ignore = "needs the installed game: ANNO_1800"]
    fn every_object_that_can_burn_is_read() {
        let game = Game::open(std::env::var_os("ANNO_1800").unwrap().as_ref()).unwrap();
        let burnt = Burnt::read(&game).unwrap().unwrap();
        let (mut can, mut whole, mut models, mut most) = (0, 0, 0, 0);
        for (name, raw) in game.all(|own| own.ends_with(".cfg")) {
            let root = Node::read(&String::from_utf8_lossy(&raw.unwrap()));
            if crate::material::flags(&root) & burnt.bit == 0 {
                continue;
            }
            can += 1;
            let Some(own) = burnt.of(&game, &name) else {
                println!("no .bfg: {name}");
                continue;
            };
            let all: Vec<_> = (0..root.entries("models", "MODEL").count())
                .filter_map(|at| own.holes(at))
                .collect();
            whole += u32::from(all.is_empty());
            models += all.iter().filter(|own| own.cells != Cells::none()).count();
            most = most.max(all.iter().map(|own| own.spheres.len()).max().unwrap_or(0));
        }
        println!(
            "{can} objects, {whole} without a hole, {models} models with a grid, at most {most} holes"
        );
        assert!(can > 800 && most <= u8::BITS as usize);
    }
}
