//! One animated portrait of Anno 1800, drawn off screen.
//!
//! `Portrait` reads everything a portrait needs out of the game (meshes, materials, texture
//! files, skeletons, animation clips) and needs no OpenGL. `Canvas` puts a loaded portrait on the
//! graphics card and draws it, posed by the bones of `Portrait::bones`, into an off-screen picture.
//! `context::Hidden` makes an OpenGL context on a window that is never shown, for callers that have
//! no window of their own.
//!
//! The drawing itself is done by the viewer's crates `anno_render` and `anno_files`; this crate
//! only puts their pieces together in the same order as the viewer does.
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anno_files::animation::Animations;
use anno_files::cfg::Node;
use anno_files::clip::Clip;
use anno_files::material::{Alpha, Dye, Material};
use anno_files::parts::{Kind, Part, Wish, parts};
use anno_files::rdm;
use anno_files::sequence::{Play, Sequences};
use anno_files::skeleton::{Bound, Layer, Matrix, Rule, Skeleton, UNMOVED, product};
use anno_files::surface_rules::SurfaceRules;
use anno_files::surface_shader::SurfaceShader;
use anno_files::water::Waters;
use anno_render::scene::Block;

pub mod assets;
pub mod cam;
pub mod canvas;
pub mod context;
pub mod lighting;

/// The opened game, for callers that have no use for the viewer's other crates.
pub use anno_files::game::Game;
pub use cam::PortraitCam;
pub use canvas::Canvas;
pub use lighting::Lighting;

/// Numbers of one vertex in `Portrait::numbers`: position 3, texture place 2, normal 3, four
/// joints, four weights.
pub const EACH: usize = 16;
/// Numbers of one vertex in `Portrait::more`: bones five to sixteen, as three sets of four joints
/// and four weights. Faces of portraits hang on more than four bones.
pub const MORE: usize = 24;
/// The colour of a mesh part that has no material.
const PLAIN: [f64; 3] = [0.75, 0.73, 0.70];

/// One clip that a sequence plays on a model.
struct Clipped {
    clip: Arc<Clip>,
    bound: Bound,
    start: f64,
    end: f64,
    scale: f64,
    loops: u32,
}

impl Clipped {
    /// A looped sequence starts such a clip once and lets it run on past the sequence's end.
    fn is_endless(&self) -> bool {
        self.loops == 0 && self.start == 0.0
    }
}

/// How one model moves while one sequence plays.
struct Moves {
    clips: Vec<Clipped>,
    speed: f64,
    is_looped: bool,
    length: f64,
}

/// Seconds into a clip that is *long* and plays *loops* times (0: again and again).
fn within(local: f64, long: f64, loops: u32) -> f64 {
    if long <= 0.0 {
        0.0
    } else if loops == 0 || local / long < f64::from(loops) {
        local.rem_euclid(long)
    } else {
        long
    }
}

impl Moves {
    /// The clip that plays *seconds* after the sequence began, and how far into it. The same rule
    /// as the viewer's `Moves::at`: of the clips that have begun, the last one wins.
    fn at(&self, seconds: f64) -> Option<(&Clipped, f64)> {
        let whole = seconds.max(0.0) * self.speed;
        let now = match (self.length > 0.0, self.is_looped) {
            (false, _) => whole,
            (true, true) => whole % self.length,
            (true, false) => whole.min(self.length),
        };
        let ends = |own: &Clipped| match own.end {
            _ if self.is_looped && own.is_endless() => f64::INFINITY,
            end if end > 0.0 => end,
            _ if self.length > 0.0 => self.length,
            _ => f64::INFINITY,
        };
        let holds = |own: &Clipped| !self.is_looped && ends(own) >= self.length;
        let begun = || self.clips.iter().filter(|own| own.start <= now);
        let live = begun().rfind(|own| now < ends(own) || holds(own)).or(begun().next_back());
        let Some(own) = live else { return Some((self.clips.first()?, 0.0)) };
        let long = own.clip.seconds();
        if self.is_looped && own.is_endless() {
            return Some((own, within(whole / own.scale, long, 0)));
        }
        let loops = if own.loops == 0 && !self.is_looped { 1 } else { own.loops };
        Some((own, within((now - own.start) / own.scale, long, loops)))
    }
}

/// One mesh of the portrait and the bones that carry it.
struct Member {
    /// How many bones it has: its joints, or one if it has none.
    bones: usize,
    /// Where the part stands in the portrait.
    place: Matrix,
    skeleton: Option<Skeleton>,
    /// What happens to joints that a clip does not move.
    rule: Rule,
    /// How it moves in each sequence that moves it.
    moves: HashMap<i64, Moves>,
}

/// What the portrait's file says about one of its sequences.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SequenceInfo {
    pub id: i64,
    /// Whether it starts again when it has ended.
    pub is_looped: bool,
    /// Seconds on the sequence's own clock; 0: the file does not say.
    pub length: f64,
    pub speed: f64,
    /// Whether one of its clips could be read and moves a joint of the portrait.
    pub moves: bool,
}

/// A loaded portrait: meshes, materials, texture files, skeletons and clips. Needs no OpenGL.
pub struct Portrait {
    /// `EACH` numbers for every vertex.
    pub numbers: Vec<f32>,
    /// `MORE` numbers for every vertex; empty if no vertex hangs on more than four bones.
    pub more: Vec<f32>,
    /// The vertices of the triangles, three each.
    pub first_like: Vec<u32>,
    /// One for each run of triangles with one material.
    pub blocks: Vec<Block>,
    /// The materials that `Block::material` counts.
    pub looks: Vec<Material>,
    /// The bytes of each texture file, by its name in lower case.
    pub pictures: HashMap<String, Vec<u8>>,
    /// Rules that all materials of the game share.
    pub rules: SurfaceRules,
    /// Numbers from the game's own shader texts that the scene shader is built with. Without them
    /// a texture's stored colours are taken for light as they are, and everything is pale.
    pub surface: SurfaceShader,
    pub waters: Waters,
    /// The lowest and the highest corner of the unposed meshes, in the space they are drawn in.
    pub bounds: [[f64; 3]; 2],
    /// Things that could not be read or are not drawn; the portrait is still usable.
    pub notes: Vec<String>,
    members: Vec<Member>,
    sequences: Vec<SequenceInfo>,
}

/// A matrix of the game's space in the viewer's: x is mirrored, as the viewer does it for both
/// games (`Figure::stands_at`).
fn mirrored(own: &Matrix) -> Matrix {
    let mut own = *own;
    [0, 4, 8, 12].iter().for_each(|&across| own[across] = -own[across]);
    own
}

/// Whether a matrix turns a right hand into a left one.
fn is_turned(place: &Matrix) -> bool {
    let [a, b, c] = [0, 4, 8].map(|at| [place[at], place[at + 1], place[at + 2]]);
    let cross = [b[1] * c[2] - b[2] * c[1], b[2] * c[0] - b[0] * c[2], b[0] * c[1] - b[1] * c[0]];
    a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2] < 0.0
}

/// The texture files that the materials name, in lower case.
fn pictures_of(looks: &[Material]) -> HashSet<String> {
    let mut names = HashSet::new();
    for own in looks {
        if let Dye::Owner { mask } | Dye::Palette { mask, .. } = &own.dye {
            names.extend(mask.as_ref().map(|name| name.to_lowercase()));
        }
        let plain =
            [&own.diffuse, &own.normal, &own.metallic, &own.gloss, &own.night_glow, &own.occlusion];
        let all = plain.into_iter().flatten().chain(own.layers.pictures());
        let all = all.chain(own.tint.as_ref().map(|own| &own.map));
        names.extend(all.map(|name| name.to_lowercase()));
    }
    names
}

/// For every vertex of a skinned *mesh* whose weights are all 0, the nearest vertex that hangs on
/// a bone. The shader leaves a vertex without weights where the mesh file has it, outside the
/// place and size that the bones give all the others, and the triangles it belongs to then reach
/// far out of the portrait (three vertices at the lower edge of Hannah Goode's bust).
fn stand_ins(mesh: &rdm::Mesh) -> HashMap<usize, usize> {
    let weight = |at: usize| {
        let all = mesh.influences.iter().filter_map(|own| own.weights.get(at));
        all.flatten().map(|&own| u32::from(own)).sum::<u32>()
    };
    let mut found = HashMap::new();
    if mesh.influences.is_empty() {
        return found;
    }
    for (at, here) in mesh.positions.iter().enumerate().filter(|own| weight(own.0) == 0) {
        let apart =
            |there: &[f32; 3]| (0..3).map(|axis| (there[axis] - here[axis]).powi(2)).sum::<f32>();
        let held = mesh.positions.iter().enumerate().filter(|own| weight(own.0) > 0);
        let nearest = held.min_by(|one, other| apart(one.1).total_cmp(&apart(other.1)));
        found.extend(nearest.map(|own| (at, own.0)));
    }
    found
}

impl Portrait {
    /// Read the portrait that the .cfg file *cfg* of the *game* describes, with the clips of all its
    /// sequences. Only reads; the game's folder is never written to.
    pub fn load(game: &Game, cfg: &str) -> Result<Self, String> {
        let cfg = cfg.replace('\\', "/");
        if !game.has(&cfg) {
            return Err(format!("the game has no file {cfg}"));
        }
        let random = || 0;
        let wish = Wish { play: Play::default(), variant: 0, ground: 0.0, random: &random };
        let found = parts(&cfg, &wish, game);
        let mut own = Self {
            numbers: Vec::new(),
            more: Vec::new(),
            first_like: Vec::new(),
            blocks: Vec::new(),
            looks: Vec::new(),
            pictures: HashMap::new(),
            rules: SurfaceRules::read(game),
            surface: SurfaceShader::read(game),
            waters: Waters::default(),
            bounds: [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]],
            notes: Vec::new(),
            members: Vec::new(),
            sequences: Vec::new(),
        };
        own.notes.extend(found.missing.iter().map(|name| format!("not found: {name}")));
        let missing = own.surface.missing.clone();
        own.notes
            .extend(missing.iter().map(|what| format!("not found in the game's shaders: {what}")));
        own.notes.extend(found.not_drawn.iter().map(|name| format!("not drawn: {name}")));
        // Without the numbers from the game's program the clips cannot be timed: it stands still.
        let animations = Animations::open(game)
            .map_err(|why| own.notes.push(format!("no animation, the bind pose is shown: {why}")))
            .ok();
        if let Some(animations) = &animations {
            let missing = animations.missing.iter();
            own.notes
                .extend(missing.map(|what| format!("not found in the game's program: {what}")));
        }
        let mut files: HashMap<String, Option<(Node, Sequences)>> = HashMap::new();
        let mut clips: HashMap<String, Option<Arc<Clip>>> = HashMap::new();
        let mut bones = 0;
        for part in found.all.iter().filter(|part| matches!(part.kind, Kind::Model | Kind::Prop)) {
            let mesh = match game.bytes(&part.mesh).and_then(|bytes| {
                rdm::read(&bytes, false).map_err(|why| format!("{}: {why}", part.mesh))
            }) {
                Ok(mesh) => mesh,
                Err(why) => {
                    own.notes.push(format!("not drawn: {why}"));
                    continue;
                }
            };
            if !part.hung.is_empty() {
                let what = "hangs on a joint and is drawn where its file puts it";
                own.notes.push(format!("{}: {what}", part.mesh));
            }
            let skeleton = Skeleton::of(&mesh).filter(|_| mesh.is_skinned);
            let place = part.place.matrix();
            let turns = !is_turned(&place); // the mirror turns every triangle once
            own.add_corners(part, &mesh, bones, skeleton.is_some(), turns);
            let file = files.entry(part.cfg.to_lowercase()).or_insert_with(|| {
                let root = Node::read(&String::from_utf8_lossy(&game.bytes(&part.cfg).ok()?));
                let sequences = Sequences::read(&root);
                Some((root, sequences))
            });
            let (mut moves, mut rule) = (HashMap::new(), Rule::LIVE_1800);
            if let (Some((root, sequences)), Some(skeleton), Some(animations)) =
                (file.as_ref(), &skeleton, &animations)
            {
                rule = animations.rule(root);
                let known = animations.of(game, &part.cfg, root, part.entry);
                for sequence in &sequences.all {
                    let mut played = Vec::new();
                    for told in sequence.clips.iter().filter(|own| own.model == part.entry) {
                        // The game does not play a clip with the scale 0.
                        let named = known.get(told.animation).cloned().flatten();
                        let Some(named) = named.filter(|own| own.scale != 0.0) else { continue };
                        if named.file.is_empty() {
                            continue;
                        }
                        let clip = clips.entry(named.file.clone()).or_insert_with(|| {
                            let read = animations.clip(game, &named.file).map(Arc::new);
                            read.map_err(|why| own.notes.push(format!("clip not read: {why}"))).ok()
                        });
                        let Some(clip) = clip.clone() else { continue };
                        let Some(bound) = skeleton.bind(&clip) else { continue };
                        let (start, end) = (told.start, told.end);
                        let (scale, loops) = (named.scale, named.loops);
                        played.push(Clipped { clip, bound, start, end, scale, loops });
                    }
                    let first = played.first().map_or(0.0, |own| own.clip.seconds() * own.scale);
                    let length = if sequence.length > 0.0 { sequence.length } else { first };
                    let (speed, is_looped) = (sequence.speed, sequence.is_looped);
                    if !played.is_empty() {
                        moves
                            .insert(sequence.id, Moves { clips: played, speed, is_looped, length });
                    }
                }
            }
            // The sequences of the portrait's own file are the ones a caller can ask for.
            if let Some((_, sequences)) =
                file.as_ref().filter(|_| part.cfg.eq_ignore_ascii_case(&cfg))
            {
                for sequence in &sequences.all {
                    let known = own.sequences.iter_mut().find(|own| own.id == sequence.id);
                    let moves = moves.contains_key(&sequence.id);
                    match known {
                        Some(known) => known.moves |= moves,
                        None => own.sequences.push(SequenceInfo {
                            id: sequence.id,
                            is_looped: sequence.is_looped,
                            length: sequence.length,
                            speed: sequence.speed,
                            moves,
                        }),
                    }
                }
            }
            let count = skeleton.as_ref().map_or(1, |_| mesh.skeleton.len());
            own.members.push(Member { bones: count, place, skeleton, rule, moves });
            bones += count;
        }
        if own.first_like.is_empty() {
            return Err(format!("{cfg}: none of its {} parts can be drawn", found.all.len()));
        }
        if own.looks.iter().any(|look| look.surface.mapping.is_some()) {
            own.notes.push("a material moves its texture places; they are drawn unmoved".into());
        }
        for name in pictures_of(&own.looks) {
            match game.bytes(&name) {
                Ok(bytes) => drop(own.pictures.insert(name, bytes)),
                Err(why) => own.notes.push(format!("texture not read: {why}")),
            }
        }
        Ok(own)
    }

    /// Add the vertices and triangles of one mesh file. *first*: the number of its first bone;
    /// *turns*: its triangles are wound the other way round.
    fn add_corners(
        &mut self,
        part: &Part,
        own: &rdm::Model,
        first: usize,
        skinned: bool,
        turns: bool,
    ) {
        let looks = self.looks.len();
        let used = own.meshes.iter().flat_map(|mesh| &mesh.groups).map(|own| own.material + 1);
        self.looks.extend(part.materials.iter().cloned());
        let slots = (used.max().unwrap_or(1) as usize).max(part.materials.len());
        let plain = || Material { color: PLAIN, opacity: 1.0, ..Material::default() };
        self.looks.resize_with(looks + slots, plain);
        let bone = |joint: u8| (first + usize::from(joint)) as f32;
        let place = mirrored(&part.place.matrix());
        for mesh in &own.meshes {
            let before = (self.numbers.len() / EACH) as u32;
            let held = mesh.influences.first().filter(|_| skinned);
            let others = if skinned { mesh.influences.get(1..).unwrap_or_default() } else { &[] };
            if !others.is_empty() {
                self.more.resize(before as usize * MORE, 0.0);
            }
            let stand_ins = if skinned { stand_ins(mesh) } else { HashMap::new() };
            if !stand_ins.is_empty() {
                self.notes.push(format!(
                    "{}: {} vertices hang on no bone and go with their nearest neighbour",
                    part.mesh,
                    stand_ins.len()
                ));
            }
            for (at, &[x, y, z]) in mesh.positions.iter().enumerate() {
                // The vertex whose bones this one has: itself, but for one that hangs on none.
                let by = stand_ins.get(&at).copied().unwrap_or(at);
                let there: [f64; 3] = std::array::from_fn(|row| {
                    place[row] * f64::from(x)
                        + place[4 + row] * f64::from(y)
                        + place[8 + row] * f64::from(z)
                        + place[12 + row]
                });
                for (axis, one) in there.into_iter().enumerate() {
                    self.bounds[0][axis] = self.bounds[0][axis].min(one);
                    self.bounds[1][axis] = self.bounds[1][axis].max(one);
                }
                self.numbers.extend([x, y, z]);
                self.numbers.extend(mesh.uvs.get(at).copied().unwrap_or([0.0; 2]));
                self.numbers.extend(mesh.normals.get(at).copied().unwrap_or([0.0, 1.0, 0.0]));
                let held = held.and_then(|own| Some((own.joints.get(by)?, own.weights.get(by)?)));
                let (joints, weights) =
                    held.map_or(([0; 4], [255, 0, 0, 0]), |own| (*own.0, *own.1));
                let others = others
                    .iter()
                    .take(MORE / 8)
                    .filter_map(|own| Some((*own.joints.get(by)?, *own.weights.get(by)?)));
                // All weights of a vertex together are 1.
                let all = others.clone().flat_map(|own| own.1).chain(weights);
                let sum = all.map(f32::from).sum::<f32>().max(1.0);
                for (joints, weights) in others {
                    self.more.extend(joints.map(bone));
                    self.more.extend(weights.map(|own| f32::from(own) / sum));
                }
                if !self.more.is_empty() {
                    let corners = self.numbers.len() / EACH + 1; // this one is not whole yet
                    self.more.resize(corners * MORE, 0.0);
                }
                self.numbers.extend(joints.map(bone));
                self.numbers.extend(weights.map(|own| f32::from(own) / sum));
            }
            for group in &mesh.groups {
                let slot = group.material as usize;
                // A material that only cuts a hole into the ground is not seen itself.
                if self.looks[looks + slot].alpha == Alpha::Cut {
                    continue;
                }
                let begins = self.first_like.len();
                let own = mesh.indices.iter().skip(group.first as usize);
                self.first_like.extend(own.take(group.count as usize).map(|own| before + own));
                if turns {
                    let wound = self.first_like[begins..].as_chunks_mut::<3>().0;
                    wound.iter_mut().for_each(|own| own.swap(1, 2));
                }
                self.blocks.push(Block {
                    material: looks + slot,
                    corners: begins as u32..self.first_like.len() as u32,
                    copies: None,
                    middle: [0.0; 3],
                });
            }
        }
    }

    /// The sequences of the portrait's file, in its order.
    pub fn sequences(&self) -> &[SequenceInfo] {
        &self.sequences
    }

    /// Whether any vertex hangs on a joint.
    pub fn is_skinned(&self) -> bool {
        self.members.iter().any(|own| own.skeleton.is_some())
    }

    /// How many matrices `bones` gives.
    pub fn bone_count(&self) -> usize {
        self.members.iter().map(|own| own.bones).sum()
    }

    /// The matrix of every bone, *seconds* after the *sequence* began. A sequence that the file
    /// does not have, or one that moves nothing, gives the pose in which the meshes were made.
    pub fn bones(&self, sequence: i64, seconds: f64) -> Vec<[f32; 16]> {
        let mut found = Vec::with_capacity(self.bone_count());
        for own in &self.members {
            let playing = own.moves.get(&sequence).and_then(|moves| moves.at(seconds));
            let pose = match (&own.skeleton, playing) {
                (Some(skeleton), Some((clipped, seconds))) => {
                    let (clip, bound) = (&*clipped.clip, &clipped.bound);
                    skeleton.pose(&[Layer { clip, bound, seconds, share: 1.0 }], own.rule)
                }
                _ => vec![UNMOVED; own.bones],
            };
            let stands = |moved: &Matrix| mirrored(&product(&own.place, moved)).map(|at| at as f32);
            found.extend(pose.iter().map(stands));
        }
        found
    }
}
