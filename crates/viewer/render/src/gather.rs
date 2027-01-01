//! What a picture draws, and in which order: the twin of gl_viewer._frame_blocks.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::cores::each_of;
use crate::scene::{Alpha, Block, Corners, Kind, Material, THIN, Turn};
use crate::usual;
use crate::versions::{DEPTH_FRAGMENT, SKINNED_DEPTH_VERTEX, version_of};

static MODELS: AtomicU64 = AtomicU64::new(1);

/// So close to each other, in units of the scene, parts count as touching.
const TOUCHES: f32 = 0.01;

/// Which materials are the same for the card, each by the number of the first of them: a big
/// building has thousands of materials and a few hundred different ones.
#[derive(Debug, Default)]
pub struct Alike {
    /// In all that they say.
    pub looks: Vec<usize>,
    /// In a picture of depth alone, where a wall counts by its shape.
    pub shapes: Vec<usize>,
    pub walls: Vec<bool>,
    /// In what the card has to be told beside the look: the shader, faces that are left out.
    pub states: Vec<usize>,
    /// The textures that such a picture needs.
    pub holes: Vec<Vec<(u32, u32)>>,
    /// Another one for each model.
    pub model: u64,
    /// Where each block is.
    reaches: Vec<Reach>,
}

impl Alike {
    pub fn new(materials: &[Material], blocks: &[Block], corners: &Corners) -> Self {
        let of = || |at: usize| Reach::of(&blocks[at], corners);
        let reaches = each_of(blocks.len(), corners.first_like.len(), of);
        let looks = firsts(materials, |own, other| own == other);
        let walls: Vec<bool> = materials.iter().map(Material::is_wall).collect();
        let holes: Vec<Vec<_>> = materials.iter().map(textures).collect();
        // By the numbers of the materials, as the other lists are.
        let all: Vec<usize> = (0..materials.len()).collect();
        let shapes = firsts(&all, |&a, &b| {
            let (own, other) = (&materials[a], &materials[b]);
            own.caster.push == other.caster.push
                && own.caster.front_only == other.caster.front_only
                && walls[a] == walls[b]
                && (walls[a] || (holes[a] == holes[b] && same_depth(own, other)))
        });
        let states = firsts(materials, |own, other| {
            version_of(own) == version_of(other)
                && own.hides_back_faces == other.hides_back_faces
                && own.nearer == other.nearer
                && (own.kind == Kind::Decal) == (other.kind == Kind::Decal)
                && own.bends_light() == other.bends_light()
                && own.apart == other.apart
                && own.apart_textures == other.apart_textures
        });
        let model = MODELS.fetch_add(1, Ordering::Relaxed);
        Self { looks, shapes, walls, states, holes, model, reaches }
    }

    /// Put blocks whose materials are the *same* next to each other. Of two faces that lie on each other the
    /// first one that is drawn is seen, so no block comes before another one that it touches.
    fn sort(&self, order: &mut Vec<usize>, blocks: &[Block], same: &[usize]) {
        let mut groups: Vec<(Reach, Vec<usize>)> = Vec::new();
        let mut last = HashMap::new(); // the group of each look that is still open
        for &at in order.iter() {
            let (own, look) = (&self.reaches[at], same[blocks[at].material]);
            let touches = |(all, others): &(Reach, Vec<usize>)| {
                all.meets(own) && others.iter().any(|&other| self.reaches[other].meets(own))
            };
            let open = last.get(&look).copied();
            match open.filter(|&group: &usize| !groups[group + 1..].iter().any(touches)) {
                Some(group) => {
                    groups[group].0.add(own);
                    groups[group].1.push(at);
                }
                None => {
                    last.insert(look, groups.len());
                    groups.push((own.clone(), vec![at]));
                }
            }
        }
        *order = groups.into_iter().flat_map(|own| own.1).collect();
    }
}

/// The box around a block and the bones it hangs on. Where different bones carry something, it
/// is not known whether it touches: that counts as no.
#[derive(Clone, Debug)]
struct Reach {
    low: [f32; 3],
    high: [f32; 3],
    bones: [f32; 2],
}

impl Reach {
    fn of(block: &Block, corners: &Corners) -> Self {
        let (none, all) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut own = Self { low: [none; 3], high: [all; 3], bones: [none, all] };
        let range = block.corners.start as usize..block.corners.end as usize;
        for &number in corners.first_like.get(range).unwrap_or_default() {
            let from = number as usize * corners.each();
            let corner = &corners.numbers[from..from + corners.each()];
            for axis in 0..3 {
                own.low[axis] = own.low[axis].min(corner[axis]);
                own.high[axis] = own.high[axis].max(corner[axis]);
            }
            let bone = if corners.skinned { corner[8] } else { 0.0 };
            own.bones = [own.bones[0].min(bone), own.bones[1].max(bone)];
        }
        if block.copies.is_some() {
            (own.low, own.high) = ([all; 3], [none; 3]); // they can be anywhere
        }
        own
    }

    fn meets(&self, other: &Self) -> bool {
        self.bones[0] <= other.bones[1]
            && other.bones[0] <= self.bones[1]
            && (0..3).all(|axis| {
                self.low[axis] <= other.high[axis] + TOUCHES
                    && other.low[axis] <= self.high[axis] + TOUCHES
            })
    }

    fn add(&mut self, other: &Self) {
        for axis in 0..3 {
            self.low[axis] = self.low[axis].min(other.low[axis]);
            self.high[axis] = self.high[axis].max(other.high[axis]);
        }
        let [low, high] = other.bones;
        self.bones = [self.bones[0].min(low), self.bones[1].max(high)];
    }
}

/// Those of the *material* that the shaders of a picture of depth read.
fn textures(material: &Material) -> Vec<(u32, u32)> {
    let has_holes = material.alpha == Alpha::Mask || material.caster.has_holes();
    let reads = |unit| {
        usual::reads(SKINNED_DEPTH_VERTEX, unit)
            || (has_holes && usual::reads(DEPTH_FRAGMENT, unit))
    };
    material.textures.iter().copied().filter(|own| reads(own.0)).collect()
}

/// Whether what these shaders are told of both is the same.
fn same_depth(own: &Material, other: &Material) -> bool {
    let is_read = |name: &str| {
        name == THIN
            || name == "u_burnt"
            || usual::names(SKINNED_DEPTH_VERTEX, name)
            || ((own.alpha == Alpha::Mask || own.caster.has_holes())
                && usual::names(DEPTH_FRAGMENT, name))
    };
    own.alpha == other.alpha
        && own.caster.limit == other.caster.limit
        && own.caster.lamp_limit == other.caster.lamp_limit
        && own.caster.depth_limit == other.caster.depth_limit
        && own.settings.len() == other.settings.len()
        && own
            .settings
            .iter()
            .zip(&other.settings)
            .all(|(a, b)| a == b || !is_read(&a.0) && a.0 == b.0)
}

/// The number of the first of *all* that is the *same* as each.
fn firsts<T>(all: &[T], same: impl Fn(&T, &T) -> bool) -> Vec<usize> {
    let mut different: Vec<usize> = Vec::new();
    let mut found = Vec::with_capacity(all.len());
    for (at, own) in all.iter().enumerate() {
        let known = different.iter().copied().find(|&other| same(own, &all[other]));
        found.push(known.unwrap_or_else(|| {
            different.push(at);
            at
        }));
    }
    found
}

/// Put next to each other what has the same *key*, where the first of them stood.
fn together<T>(all: &mut [T], key: impl Fn(&T) -> usize) {
    let mut places = HashMap::new();
    for own in all.iter() {
        let next = places.len();
        places.entry(key(own)).or_insert(next);
    }
    all.sort_by_key(|own| places[&key(own)]);
}

/// The solid blocks, those of the same look together, and those that let something through.
#[derive(Debug, Default)]
pub struct Gathered {
    pub solid: Vec<usize>,
    blended: Vec<usize>,
    /// So many of these, the first ones, have a pass of their own in the game, before the others (`Turn`).
    laid: usize,
    /// And so many of those before all models but the ones of `Turn::BeforeDecals`: the ground and what is painted on it.
    ground: usize,
    sorted: Vec<(f64, usize)>,
}

impl Gathered {
    /// Of the *blocks* whose material is not hidden. Stays until the model or what is hidden
    /// changes.
    pub fn new(
        blocks: &[Block],
        materials: &[Material],
        alike: &Alike,
        hidden: impl Fn(usize) -> bool,
    ) -> Self {
        let shown = (0..blocks.len()).filter(|&at| !hidden(blocks[at].material));
        let (mut blended, mut solid): (Vec<_>, Vec<_>) =
            shown.partition(|&at| materials[blocks[at].material].blends());
        alike.sort(&mut solid, blocks, &alike.looks);
        alike.sort(&mut solid, blocks, &alike.states);
        // Of an object that is mixed as a whole, walls and pictures are sorted together.
        let turn = |at: &usize| {
            let own = &materials[blocks[*at].material];
            if own.thins(0) { Turn::Last } else { own.turn }
        };
        // Of the pictures on the ground the first one of the file is drawn last (`Turn::first_on_top`).
        blended.sort_by_key(|at| {
            let turn = turn(at);
            (turn, if turn.first_on_top() { usize::MAX - at } else { *at })
        });
        let laid = blended.partition_point(|at| turn(at) < Turn::Last);
        let ground = blended.partition_point(|at| turn(at) <= Turn::OverStreets);
        Self { solid, blended, laid, ground, sorted: Vec::new() }
    }

    /// First the solid ones, then the others.
    pub fn all(&self) -> Vec<usize> {
        self.solid.iter().chain(&self.blended).copied().collect()
    }

    /// Those that let something through, by their turn and in the order of the file.
    pub fn blended(&self) -> &[usize] {
        &self.blended
    }

    /// The first of `blended`: those that have a pass of their own in the game, before the others.
    pub fn laid(&self) -> &[usize] {
        &self.blended[..self.laid]
    }

    /// The first of `laid`: those that the game draws before its models, which cover them wherever they are.
    pub fn ground(&self) -> &[usize] {
        &self.blended[..self.ground]
    }

    /// The blended ones: those with a turn of their own, then the rest as the camera of *view* has them, the far
    /// ones first; *middle*: where a block is now.
    pub fn far_to_near(
        &mut self,
        view: &[f64; 16],
        middle: impl Fn(usize) -> [f64; 3],
    ) -> Vec<usize> {
        let (laid, rest) = self.blended.split_at(self.laid);
        self.sorted.clear();
        self.sorted.extend(rest.iter().map(|&at| {
            let [x, y, z] = middle(at);
            (view[2] * x + view[6] * y + view[10] * z + view[14], at)
        }));
        self.sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        laid.iter().copied().chain(self.sorted.iter().map(|&(_depth, at)| at)).collect()
    }
}

/// What casts a shadow: of a lamp if it *is* one, else of the sun.
pub fn casters(
    blocks: &[Block],
    materials: &[Material],
    alike: &Alike,
    is_lamp: bool,
    hidden: impl Fn(usize) -> bool,
) -> Vec<usize> {
    joined(blocks, materials, alike, |at| {
        let own = &materials[at].caster;
        !hidden(at) && if is_lamp { own.casts_lamps } else { own.casts }
    })
}

/// The blocks of the materials that are *wanted*, for a picture of depth alone: a wall counts by
/// its shape there. Those of the same shape are together, and in them those of the same look.
pub fn joined(
    blocks: &[Block],
    materials: &[Material],
    alike: &Alike,
    wanted: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let mut shown: Vec<usize> = Gathered::new(blocks, materials, alike, |own| !wanted(own)).all();
    together(&mut shown, |&at| alike.shapes[blocks[at].material]);
    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Value;

    #[rustfmt::skip]
    const VIEW: [f64; 16] = [
        1.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, -9.0, 1.0,
    ];

    /// Every block is a triangle beside the one before it.
    fn alike(blocks: &[Block], materials: &[Material]) -> Alike {
        let count = blocks.iter().map(|own| own.corners.end).max().unwrap_or(0);
        let place =
            |at: u32| [(at / 3) as f32, (at % 3) as f32 * 0.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let numbers: Vec<f32> = (0..count).flat_map(place).collect();
        let first_like: Vec<u32> = (0..count).collect();
        let corners = Corners { numbers: &numbers, first_like: &first_like, ..Corners::default() };
        Alike::new(materials, blocks, &corners)
    }

    fn model() -> (Vec<Block>, Vec<Material>) {
        let blocks = (0..4)
            .map(|material| Block {
                material,
                corners: 0..3,
                copies: None,
                middle: [0.0, 0.0, material as f64],
            })
            .collect();
        let mut materials = vec![Material::default(); 4];
        materials[1].alpha = Alpha::Blend;
        materials[2].kind = Kind::Decal;
        materials[3].alpha = Alpha::Mask;
        (blocks, materials)
    }

    #[test]
    fn the_far_ones_come_first_from_every_side() {
        let (blocks, materials) = model();
        let mut found = Gathered::new(&blocks, &materials, &alike(&blocks, &materials), |_| false);
        assert_eq!(found.solid, [0, 3]);
        assert!(found.ground().is_empty());
        let middle = |at: usize| blocks[at].middle;
        assert_eq!(found.far_to_near(&VIEW, middle), [1, 2]);
        let mut behind = VIEW;
        behind[10] = -1.0;
        assert_eq!(found.far_to_near(&behind, middle), [2, 1]);
    }

    #[test]
    fn what_lies_on_the_ground_comes_before_all_plates() {
        let (blocks, mut materials) = model();
        for own in &mut materials {
            own.kind = Kind::Decal;
        }
        (materials[2].turn, materials[3].turn) = (Turn::OverStreets, Turn::Decal);
        let order = |materials: &[Material], view: &[f64; 16]| {
            let alike = alike(&blocks, materials);
            let mut found = Gathered::new(&blocks, materials, &alike, |_| false);
            found.far_to_near(view, |at| blocks[at].middle)
        };
        let mut behind = VIEW;
        behind[10] = -1.0;
        assert_eq!(order(&materials, &VIEW), [3, 2, 0, 1]);
        assert_eq!(order(&materials, &behind), [3, 2, 1, 0]);
        // A whole that is mixed keeps its pictures between its walls.
        for own in &mut materials {
            own.settings = vec![(THIN.to_owned(), Value::Floats(2, vec![0.5, 0.0]))];
        }
        assert_eq!(order(&materials, &VIEW), [0, 1, 2, 3]);
    }

    #[test]
    fn the_ground_comes_before_the_plates() {
        let (blocks, mut materials) = model();
        materials[1].kind = Kind::Decal;
        (materials[1].turn, materials[2].turn) = (Turn::OnModels, Turn::OverStreets);
        let own = Gathered::new(&blocks, &materials, &alike(&blocks, &materials), |_| false);
        assert_eq!((own.ground(), own.laid()), (&[2][..], &[2, 1][..]));
    }

    #[test]
    fn the_first_picture_on_the_ground_lies_on_top() {
        let (blocks, mut materials) = model();
        for own in &mut materials {
            (own.kind, own.turn) = (Kind::Decal, Turn::OverStreets);
        }
        let order = |materials: &[Material]| {
            Gathered::new(&blocks, materials, &alike(&blocks, materials), |_| false)
                .ground()
                .to_vec()
        };
        assert_eq!(order(&materials), [3, 2, 1, 0]);
        // The street's own pass still comes first, and what is baked keeps the order of the file.
        materials[1].turn = Turn::Decal;
        (materials[2].turn, materials[3].turn) = (Turn::Baked, Turn::Baked);
        assert_eq!(order(&materials), [2, 3, 1, 0]);
    }

    #[test]
    fn walls_cast_together() {
        let (_, mut materials) = model();
        materials[1].alpha = Alpha::Opaque;
        let block =
            |material, from| Block { material, corners: from..from + 3, ..Block::default() };
        let blocks = [block(0, 0), block(1, 3), block(2, 6), block(3, 9), block(0, 12)];
        let own = |materials: &[Material]| -> Vec<_> {
            let found = casters(&blocks, materials, &alike(&blocks, materials), false, |_| false);
            found.into_iter().map(|at| blocks[at].corners.clone()).collect()
        };
        // What is seen through casts too, if its material says so.
        assert_eq!(own(&materials), [0..3, 3..6, 12..15, 6..9, 9..12]);
        materials[2].caster.casts = false;
        assert_eq!(own(&materials), [0..3, 3..6, 12..15, 9..12]);
        materials[1].caster.push = 0.1;
        assert_eq!(own(&materials), [0..3, 12..15, 3..6, 9..12]);
        materials[3].caster.casts = false;
        assert_eq!(own(&materials), [0..3, 12..15, 3..6]);
    }

    #[test]
    fn the_same_looks_come_together() {
        let (mut blocks, mut materials) = model();
        blocks.iter_mut().zip([0, 3, 1, 2]).for_each(|(own, material)| own.material = material);
        materials[1] = Material::default();
        materials[2] = materials[3].clone();
        for (at, own) in blocks.iter_mut().enumerate() {
            own.corners = at as u32 * 3..at as u32 * 3 + 3;
        }
        let own = alike(&blocks, &materials);
        assert_eq!(own.looks, [0, 0, 2, 2]);
        assert_eq!(Gathered::new(&blocks, &materials, &own, |_| false).solid, [0, 2, 1, 3]);
        // The third lies on the second now, and must stay behind it.
        blocks[2].corners = blocks[1].corners.clone();
        let own = alike(&blocks, &materials);
        assert_eq!(Gathered::new(&blocks, &materials, &own, |_| false).solid, [0, 1, 3, 2]);
    }

    #[test]
    fn what_is_hidden_is_left_out() {
        let (blocks, materials) = model();
        let mut found =
            Gathered::new(&blocks, &materials, &alike(&blocks, &materials), |at| at < 2);
        assert_eq!(found.solid, [3]);
        assert_eq!(found.far_to_near(&VIEW, |at| blocks[at].middle), [2]);
    }
}
