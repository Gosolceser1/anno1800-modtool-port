//! One model on the graphics card, and its draws.
use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

mod marks;

use anno_files::game::Which;
use anno_files::ghost_noise::GhostNoise;
use anno_files::skin_117::SkinRules;
use anno_files::surface_shader::SurfaceShader;
use anno_files::water_shader::WaterShader;

use crate::bones::Bones;
use crate::burnt::{self, Burnt};
use crate::collapse::{self, Collapse, Falls};
use crate::corner_shade::{self, CornerShade};
use crate::early::{self, Early};
use crate::gather::{Alike, Gathered, casters, joined};
use crate::gl::*;
use crate::lamp_shadows_117;
use crate::matrix::{Matrix, Point, back, times};
use crate::mesh::Mesh;
use crate::mirror::{Mirror, Seen};
use crate::movement;
use crate::planned::{self, Look};
use crate::poses::{Orders, Poses};
use crate::program::{Begun, Program};
use crate::reach::{InPicture, Reach, Sees};
use crate::rippled;
use crate::rounds::{self, Round};
use crate::scene::{
    Alpha, Block, Caster, Corners, Kind, Level, Material, Settings, Simpler, Turn, Value,
};
use crate::skin::{self, SkinBlur};
use crate::sun::{Shining, SunMap};
use crate::sun_fit;
use crate::sun_parts::{Camera, Cut, Draws, Laid, SunParts};
use crate::sun_shadow::SunShadow;
use crate::sun_sort::{Asked, Costs, SunSort};
use crate::table::{Command, More, Rows, Table, Use};
use crate::targets::{Bound, Target};
use crate::usual;
use crate::versions::*;
use crate::wind_text::WindText;

pub use marks::{Marks, Spot};

/// A decal lies on the ground or wall that it decorates: where its game does not say how far
/// (`Material::nearer`), or where its order is not that of the game, it is pulled a hair toward
/// the camera, so that it does not flicker against that surface. The viewer's own.
const DECAL_PULL: (f32, f32) = (-1.0, -2.0);
/// The ground itself lies a hair below what stands on it at the same height (`Renderer::earth`).
const EARTH_PULL: (f32, f32) = (1.0, 2.0);
/// Whether what is half there is mixed: 0 no, it has holes (Anno 117); 1 yes, and the solid leave it out; 2 only that.
pub const HALF: &str = "u_half_there";
/// The same as `DECAL_PULL` for the lines of the wireframe.
const WIRES_PULL: (f32, f32) = (-1.0, -1.0);
/// The same for what is laid over a model while it appears (gl_slice.py), and how many pixels wide
/// the line is where it ends.
const EDGES_PULL: (f32, f32) = (-1.0, -1.0);
const EDGE_PIXELS: f32 = 2.0;
const WIRES_COLOR: [f32; 3] = [0.24, 0.49, 0.65];
/// Where a plane or a hole cuts a wall.
const CUT_COLOR: [f32; 3] = [1.0, 0.66, 0.2];

/// What every frame has to say: whether it is lit, or the *are* wires of one colour.
pub fn wires(are: bool) -> Settings {
    let flat = if are { 1.0 } else { -1.0 };
    vec![
        ("u_flat".into(), Value::Floats(1, vec![flat])),
        ("u_flat_color".into(), Value::Floats(3, WIRES_COLOR.to_vec())),
    ]
}

/// What colours tell instead of light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tells {
    #[default]
    Nothing,
    /// The front and the back of each face.
    Sides,
    /// What was found of each material (`Renderer::judges`).
    Verdicts,
}

pub fn tells(own: Tells) -> Settings {
    vec![("u_face_orient".into(), Value::Ints(1, vec![own as i32]))]
}

/// How a material compares with others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Verdict {
    /// Nobody compared it.
    #[default]
    None,
    Fits,
    TooLittle,
    TooMuch,
}

/// The triangles of a model, to be looked at without the card.
#[derive(Clone, Debug, Default)]
pub struct Walls {
    /// How many numbers a corner has: `Corners::each`.
    pub each: usize,
    pub numbers: Vec<f32>,
    /// Those of the first of the further streams (`Corners::more`).
    pub pieces: Vec<f32>,
    pub list: Vec<u32>,
    /// The material of each block and where its corners are in the list.
    pub blocks: Vec<(usize, std::ops::Range<usize>)>,
}

/// Draws one model. It belongs to the context that was current when it was made: that one has
/// to be current for every call, `forget` too.
pub struct Renderer {
    gl: Gl,
    /// None: the card draws material by material.
    more: Option<More>,
    table: Option<Table>,
    /// By version, and whether with bones.
    programs: HashMap<(Version, bool, Writes), Program>,
    /// Those that the driver builds.
    early: Early,
    /// The driver builds programs while something else goes on, and says when it is through.
    builds_beside: bool,
    mesh: Mesh,
    bones: Bones,
    /// What poses the bones on the card (Anno 117); None: the processor does.
    poses: Option<Poses>,
    blocks: Vec<Block>,
    /// Where their corners are on the card.
    places: Vec<u32>,
    /// How many corners each block has there; fewer when it is drawn simpler.
    counts: Vec<u32>,
    /// The blocks that are left out now, with the place and count that they come back with.
    left_out: HashMap<usize, (u32, u32)>,
    /// How much of a block's shadow is not there now; a block that is not named has all of it.
    shade_gone: HashMap<usize, f32>,
    /// By material, for `Tells::Verdicts`; empty: none is asked for.
    verdicts: Vec<Verdict>,
    /// The same of its picture, where the game mixes what is half there (`HALF`).
    half_gone: HashMap<usize, f32>,
    /// The place and the corners of a block with simpler meshes, level by level, the finest first.
    levels: HashMap<usize, [(u32, u32); 5]>,
    /// Those of the mesh that casts a block's shadow, when it is another one than the picture's.
    casters_of: HashMap<usize, (u32, u32)>,
    /// The simpler meshes of the next `model`.
    pub simpler: Simpler,
    /// Where its things are, for what a lamp reaches.
    reach: Reach,
    /// For a view without perspective: how far the eye of an equally large one with it stands.
    pub eye: f64,
    /// None: not there yet, or the card has no way for it.
    sun_sort: Option<SunSort>,
    /// Whose places `reach` knows: the count of changes then.
    stood: Option<u64>,
    /// Goes up when something that stands still casts another shadow.
    settled: u64,
    /// All lamps draw all that casts a shadow, to compare.
    pub reaches_all: bool,
    /// The sun's shadow: every part gets all things, as before `sun_sort`. For checks.
    pub sorts_nothing: bool,
    /// Also what lies beside the picture is drawn.
    pub draws_beside: bool,
    /// It is known where each thing stands (`Reach`), so that the parts of the sun's map get only
    /// what they need, and what moved is told from what did not. Before `model`; with lamps that
    /// cast shadows it is known anyway.
    pub knows_places: bool,
    /// Which blocks the last camera shows: a picture has several passes with the same one.
    in_picture: Option<InView>,
    /// The sun's shadow: faces that look away from the sun cast one too. For checks.
    pub casts_backs: bool,
    /// Anno 117: the parts of the sun's shadow ask its cells too. Not measured yet, so off.
    pub marks_cells: bool,
    /// What of the sun's map is drawn; all, but for a measurement.
    pub sun_costs: Costs,
    materials: Vec<Material>,
    /// Of each material whether it is left out.
    hidden: Vec<bool>,
    /// Walls are seen from behind too, which the games do not draw.
    pub shows_inside: bool,
    /// The settings of each frame have a plane that cuts the model (u_slice). After a change
    /// `moved` is to be called.
    pub cuts: bool,
    /// The edges are smoothed over several pictures, which asks for `movement`; before `model`.
    pub over_time: bool,
    /// What moved the corners of the picture before (`movement::then`).
    then: Settings,
    /// Anno 117: the pass of the normals writes the movement too, as in the game. False: a pass of its own, to measure
    /// what that saves.
    pub moves_early: bool,
    /// Where to in the next picture (`OverTime::takes`), and the ways to the screen now and then.
    moves_into: Option<(u32, [Matrix; 2])>,
    /// It did so for the present picture.
    has_moved: bool,
    /// Whose shade in corners each model gets after `model`, if that is known before: its
    /// programs are then built together with the others.
    pub shades: Option<Which>,
    /// What the shaders need so that lamps cast shadows; to be there before `model`.
    pub lamp_texts: Option<lamp_shadows_117::Texts>,
    /// The game's own shader of its rocks (`anno_files::stone_text`); before `model`, if any
    /// material is a `stone`.
    /// The depth of the solid parts first, then light only where the depth is that: `sbModel` in
    /// the shipped model_common.fxh of both games (ZFunc EQUAL).
    pub depth_first: bool,
    /// Anno 117 draws the depth of its models once in a picture, with the normals (Model G-Buffer).
    /// What the sun's shadow has to show is measured in it (`cDepthTexture` in the shipped
    /// shadow.fx: "This frame's depth pre-pass result"), and the light is drawn where it is EQUAL.
    /// False: each draws its own, to measure what it saves.
    pub one_depth: bool,
    /// The pictures on the ground come before the models, as in both games (`Gathered::ground`). Not while a show has
    /// lifted something: a picture in the air would be gone before all that stands behind it, which no game knows.
    pub ground_first: bool,
    /// What lies on something else is pulled toward the camera by the metres of its game.
    pub by_metres: bool,
    laid: Target,
    /// The way into the picture that it was drawn with.
    laid_by: Matrix,
    is_laid: bool,
    laid_into: Option<u32>,
    /// The same of Anno 1800, with the samples of the picture, and the ways of the faces.
    many: Target,
    /// How many samples the next picture has (0: one a pixel); None: its light draws its own depth.
    many_samples: Option<i32>,
    /// What `is_laid` lies in `many`, and one sample of it in `CornerShade::scene`.
    is_many: bool,
    pub stone_text: Option<String>,
    /// How the wind of the game moves corners; before `model`. None: as our own shaders have it.
    pub wind_text: Option<WindText>,
    /// What the shipped shader of the water says; None: no water is drawn. Before `model`.
    pub water_shader: Option<WaterShader>,
    /// What the shipped shaders say of what covers a model. Before `model`.
    pub surface_shader: Option<SurfaceShader>,
    /// The holes that damage burns into it (`burns`); before `model`.
    burnt: Option<Burnt>,
    /// A building while it is taken away (`has_collapse`).
    collapse: Option<Falls>,
    /// Reads the depths of the sun's map as they are, without comparing.
    plain: u32,
    /// One black dot for the units that nothing is in, or 0 before the first picture (`Renderer::fills`).
    empty: u32,
    alike: Alike,
    gathered: Gathered,
    /// Those that cast a shadow, neighbours together.
    casters: Vec<usize>,
    lamp_casters: Vec<usize>,
    /// The solid ones and those that something shines through, for their depth alone.
    seen: [Vec<usize>; 2],
    /// Of the depth pass, without and with bones.
    depth: [Option<Program>; 2],
    /// The same while something falls.
    falling_depth: [Option<Program>; 2],
    /// The same into the maps of the lamps.
    lamp_depth: [Option<Program>; 2],
    sun: SunMap,
    parts: Option<SunParts>,
    /// The shadow of another model: `under`.
    falls: Option<(Settings, u32)>,
    /// What the card finds out about them (`sun_fit::buffer`).
    found: u32,
    /// The shade in corners, and its texture for the next picture; 0: there is none.
    corners: Option<CornerShade>,
    /// The picture of the contact shadows, and how much of them the light takes.
    contact: (u32, f32),
    shade: u32,
    /// Anno 117: looks for what polished walls mirror.
    pub walls_mirror: Option<Mirror>,
    /// Anno 117: blurs the light on skin.
    skins: Option<SkinBlur>,
    /// That light for this picture; 0: skin takes its own.
    skin_light: u32,
    /// What it found for this picture; 0: nothing.
    wall_mirror: u32,
    /// The finished light of the picture before; 0: there is none.
    pub last_scene: u32,
    /// Of the ways of the faces, without and with bones.
    faces: [Option<Program>; 2],
    /// Empty: nothing is in pieces, all is drawn once.
    rounds: Vec<Round>,
    /// Counts what changes the shadow: the model, its pose, what is hidden.
    changes: u64,
}

/// What the scene shader writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Writes {
    #[default]
    Light,
    /// The normals of its surfaces, for the shade in corners of Anno 117.
    Normals,
    /// Nothing: what is there leaves its depth, before the light.
    Depth,
    /// How far its surfaces moved since the picture before.
    Movement,
    /// The normals, and beside them that movement.
    NormalsMoving,
    /// The ways of the faces beside the depth, before the light, for the shade in corners of Anno 1800.
    Faces,
}

/// Whether Anno 1800 draws it once for the depth that the corners, the sun's shadow and the light read: a solid model
/// with ShaderID 8, 18 or 19 whose file does not keep it out (`Corner::fills`; 0x141cab7b0). Cut-outs have a pass of
/// their own there; here their holes are finer in the light than for the corners, so they are drawn for each.
fn is_laid_once(own: &Material) -> bool {
    own.corner.fills && own.corner.limit.is_none() && own.alpha == Alpha::Opaque
}

/// What moves in a picture, and the settings that place it now and then.
struct Moving {
    settings: Settings,
    blocks: HashSet<usize>,
}

/// What a picture has for all parts.
pub struct Frame<'a> {
    /// Camera and light (`light::settings`), shadow, and so on.
    pub settings: &'a Settings,
    /// How long textures have moved, in seconds.
    pub scrolled: f64,
}

/// What is set on the card while blocks are drawn, so that nothing is set twice.
#[derive(Default)]
struct Set {
    version: Option<Version>,
    writes: Writes,
    textures: HashMap<u32, u32>,
    array: u32,
    /// All is pulled toward the camera.
    pull: Option<(f32, f32)>,
    /// Each material is told its number.
    numbers: bool,
    /// Pictures on the ground leave the depth of the ground.
    earth: bool,
    /// Skin leaves its soft light.
    skin: bool,
    /// Only what falls is drawn, with that offset (`collapse::Texts::passes`).
    falls: Option<f32>,
}

/// What the scene shader has to know of the shadow of the sun, and its map; None: there is none.
fn shadow<'a>(sun: &'a SunMap, parts: &'a Option<SunParts>) -> Option<(&'a Settings, u32)> {
    let parts = parts.iter().map(|own| (&own.settings, own.texture()));
    parts.chain([(&sun.settings, sun.texture())]).find(|(settings, _)| !settings.is_empty())
}

/// The same, or else that of another model, which *falls* on this one.
fn fallen<'a>(
    sun: &'a SunMap,
    parts: &'a Option<SunParts>,
    falls: &'a Option<(Settings, u32)>,
) -> Option<(&'a Settings, u32)> {
    shadow(sun, parts).or_else(|| falls.as_ref().map(|own| (&own.0, own.1)))
}

/// How the light goes that a shadow map is drawn for.
struct Light {
    /// The part of the map that is drawn; None: all of it, by the matrix.
    part: Option<usize>,
    way: Point,
    slope: f32,
    /// What lies before or behind the map is drawn at its end.
    flat: bool,
    /// Faces that look away from it are left out where the game does so (`Caster::front_only`).
    /// Only for the parts of the sun's map: see `turn_over`.
    front_only: bool,
    is_lamp: bool,
}

/// What is drawn.
#[derive(Clone, Copy)]
struct Things<'a> {
    mesh: &'a Mesh,
    blocks: &'a [Block],
    places: &'a [u32],
    counts: &'a [u32],
    casters_of: &'a HashMap<usize, (u32, u32)>,
    shade_gone: &'a HashMap<usize, f32>,
    half_gone: &'a HashMap<usize, f32>,
    materials: &'a [Material],
    alike: &'a Alike,
    cuts: bool,
    table: Option<&'a Table>,
    early: &'a Early,
    wind: Option<&'a WindText>,
    burnt: Option<&'a Burnt>,
    /// What falls, if it casts a shadow then.
    collapse: Option<&'a Falls>,
}

/// Those of a renderer, whose other fields stay free.
macro_rules! things {
    ($own:ident) => {
        Things {
            mesh: &$own.mesh,
            blocks: &$own.blocks,
            places: &$own.places,
            counts: &$own.counts,
            casters_of: &$own.casters_of,
            shade_gone: &$own.shade_gone,
            half_gone: &$own.half_gone,
            materials: &$own.materials,
            alike: &$own.alike,
            cuts: $own.cuts,
            table: $own.table.as_ref(),
            early: &$own.early,
            wind: $own.wind_text.as_ref(),
            burnt: $own.burnt.as_ref(),
            collapse: $own.collapse.as_ref().filter(|own| !own.is_empty() && own.texts().casts()),
        }
    };
}

impl Things<'_> {
    /// Where the corners of a block begin and how many it has; *casts*: those of its shadow.
    fn corners_of(&self, at: usize, casts: bool) -> (u32, u32) {
        let own = (self.places[at], self.counts[at]);
        self.casters_of.get(&at).copied().filter(|_| casts && own.1 > 0).unwrap_or(own)
    }

    /// How much of its shadow is not there.
    fn gone(&self, at: usize) -> f32 {
        self.shade_gone.get(&at).copied().unwrap_or(0.0)
    }

    /// And how much of its picture.
    fn half(&self, at: usize) -> f32 {
        self.half_gone.get(&at).copied().unwrap_or(0.0)
    }

    /// Add the commands for what the *face* of a lamp sees of the blocks *shown*.
    fn reached(&self, shown: &[usize], reach: &Reach, face: &Sees, found: &mut Vec<Command>) {
        let begins = found.len();
        for &at in shown {
            let Block { material, copies, .. } = &self.blocks[at];
            let (first, count) = self.corners_of(at, true);
            if count == 0 {
                continue; // a simpler mesh does without it
            }
            let row = copies.as_ref().map(|own| own.start);
            let look = row.unwrap_or(self.alike.looks[*material] as u32);
            let many = copies.as_ref().map_or(1, |own| own.end - own.start);
            for copy in (0..many).filter(|&copy| reach.is_seen(at, copy as usize, face)) {
                match found[begins..].last_mut() {
                    // The next copy of the same block.
                    Some(last)
                        if row.is_some()
                            && last.first == first
                            && last.look + last.copies == look + copy =>
                    {
                        last.copies += 1;
                    }
                    // The corners behind those of the block before it.
                    Some(last)
                        if row.is_none()
                            && last.look == look
                            && last.copies == 1
                            && last.first + last.count == first =>
                    {
                        last.count += count;
                    }
                    _ => found.push(Command {
                        count,
                        copies: 1,
                        first,
                        vertex: 0,
                        look: look + copy,
                    }),
                }
            }
        }
    }

    /// The *shown* blocks as commands of the table, and the ends of the *runs* among them, which
    /// are parts of *shown* one after the other. *casts*: for a shadow. Neighbours of the same look are one command.
    fn commands<'a>(
        &self,
        runs: impl Iterator<Item = &'a [usize]>,
        casts: bool,
    ) -> (Vec<Command>, Vec<usize>) {
        let (mut found, mut ends) = (Vec::<Command>::new(), Vec::new());
        for run in runs {
            let begins = found.len();
            for &at in run {
                let Block { material, copies, .. } = &self.blocks[at];
                let (first, count) = self.corners_of(at, casts);
                if count == 0 {
                    continue; // a simpler mesh does without it
                }
                let look = self.alike.looks[*material] as u32;
                if let Some(own) = copies {
                    let (copies, look) = (own.end - own.start, own.start); // its `Rows`
                    found.push(Command { count, copies, first, vertex: 0, look });
                    continue;
                }
                match found[begins..].last_mut() {
                    Some(last)
                        if last.look == look
                            && last.copies == 1
                            && last.first + last.count == first =>
                    {
                        last.count += count;
                    }
                    _ => found.push(Command { count, copies: 1, first, vertex: 0, look }),
                }
            }
            ends.push(found.len());
        }
        (found, ends)
    }
}

/// Draws depth alone.
struct DepthPass<'a> {
    gl: &'a Gl,
    program: &'a mut Program,
    things: Things<'a>,
    bones: &'a Bones,
    rounds: &'a [Round],
    frame: &'a Frame<'a>,
    /// What one part of the sun's map has drawn: the others draw the same.
    given: Option<Given>,
}

/// The commands of all rounds, which the table has taken, and the runs of each round among them: a block and where.
struct Given {
    commands: Vec<Command>,
    rounds: Vec<Vec<(usize, Range<usize>)>>,
}

fn depth_pass<'a>(
    gl: &'a Gl,
    programs: &'a mut [Option<Program>; 2],
    things: Things<'a>,
    bones: &'a Bones,
    rounds: &'a [Round],
    frame: &'a Frame,
    lamps: Option<&lamp_shadows_117::Texts>,
) -> Result<DepthPass<'a>, String> {
    let skinned = things.mesh.skinned;
    let program = match &mut programs[usize::from(skinned)] {
        Some(program) => program,
        none => {
            let collapse = things.collapse.map(Falls::texts);
            let burnt = things.burnt.map(Burnt::text);
            let [vertex, fragment] = depth_texts(skinned, things.wind, burnt, collapse);
            let vertex = lamps.map_or_else(|| vertex.clone(), |own| own.caster(&vertex));
            let own = texts(things.table, [&vertex, &fragment], Use::Depth);
            none.insert(things.early.take(gl, own)?)
        }
    };
    Ok(DepthPass { gl, program, things, bones, rounds, frame, given: None })
}

/// Those of the depth pass, vertex and fragment: what is begun early has to be what the first shadow asks for.
fn depth_texts(
    skinned: bool,
    wind: Option<&WindText>,
    burnt: Option<&str>,
    collapse: Option<&collapse::Texts>,
) -> [String; 2] {
    let vertex = winds(wind, if skinned { SKINNED_DEPTH_VERTEX } else { DEPTH_VERTEX });
    let own = match burnt {
        Some(own) => burnt::casting(own, [&vertex, DEPTH_FRAGMENT]),
        None => [vertex.into_owned(), DEPTH_FRAGMENT.to_owned()],
    };
    match collapse {
        Some(falls) => falls.casting([&own[0], &own[1]]),
        None => own,
    }
}

/// Those shaders, vertex and fragment, reading their materials from *table*.
fn texts(table: Option<&Table>, [vertex, fragment]: [&str; 2], what: Use) -> [String; 2] {
    match table {
        Some(own) => [own.shader(vertex, true, what), own.shader(fragment, false, what)],
        None => [vertex.to_owned(), fragment.to_owned()],
    }
}

/// The *vertex* shader with the wind of the game, if there is one.
fn winds<'a>(wind: Option<&WindText>, vertex: &'a str) -> Cow<'a, str> {
    wind.map_or(Cow::Borrowed(vertex), |own| Cow::Owned(own.put_in(vertex)))
}

/// What the files of a game add to the scene shader: the shadows of its lamps, its rocks, its wind.
#[derive(Clone, Copy, Default)]
struct Own<'a> {
    lamps: Option<&'a lamp_shadows_117::Texts>,
    stone: Option<&'a String>,
    wind: Option<&'a WindText>,
    burnt: Option<&'a str>,
    collapse: Option<&'a collapse::Texts>,
    water: Option<&'a WaterShader>,
    surface: Option<&'a SurfaceShader>,
}

/// Where the numbers of what covers a model belong.
const SURFACE: &str = "@SURFACE_NUMBERS@\n";
/// Where the numbers of the water belong.
const WATER: &str = "@WATER_NUMBERS@\n";
/// Where those of the rocks belong.
const ROCKS: &str = "@STONE_FUNCTIONS@\n";

/// Those of the scene shader.
fn scene_texts(
    table: Option<&Table>,
    version: Version,
    skinned: bool,
    writes: Writes,
    Own { lamps, stone, wind, burnt, collapse, water, surface }: Own,
) -> [String; 2] {
    let vertex = winds(wind, if skinned { SKINNED_VERTEX } else { VERTEX });
    let vertex = &*vertex;
    let burns = (version == Version::Burnt).then(|| burnt::seen_from(vertex));
    let falls = collapse.filter(|_| version == Version::Falls).map(|own| own.seen_from(vertex));
    let vertex = source(burns.or(falls).as_deref().unwrap_or(vertex), version);
    let moves = matches!(writes, Writes::Movement | Writes::NormalsMoving);
    let vertex = if moves { movement::vertex(&vertex) } else { vertex };
    let vertex = vertex.replacen(WATER, &WaterShader::text(water), 1);
    if writes == Writes::Movement {
        return texts(table, [&vertex, movement::FRAGMENT], Use::Scene);
    }
    let own = |text: &str| {
        let text = source(text, version).replacen(ROCKS, stone.map_or("", String::as_str), 1);
        let text = text.replacen(burnt::PLACE, &burnt.map_or(String::new(), burnt::seen), 1);
        let text = text.replacen(collapse::PLACE, collapse.map_or("", collapse::Texts::seen), 1);
        let covers = surface.map_or_else(|| SurfaceShader::default().text(), SurfaceShader::text);
        let text = text.replacen(SURFACE, &covers, 1);
        text.replacen(WATER, &WaterShader::text(water), 1)
    };
    let text = match writes {
        Writes::Light => match lamps {
            Some(lamps) => own(&lamps.scene(FRAGMENT)),
            None => own(FRAGMENT),
        },
        Writes::Normals | Writes::Movement => own(&corner_shade::normals_source()),
        Writes::NormalsMoving => own(&corner_shade::moving_source()),
        Writes::Depth => own(&depth_source()),
        Writes::Faces => own(&corner_shade::first_faces_source()),
    };
    texts(table, [&vertex, &text], Use::Scene)
}

/// Whether faces that look away are left out.
fn cull(gl: &Gl, on: bool) {
    if on { gl.glEnable(CULL_FACE) } else { gl.glDisable(CULL_FACE) }
}

/// The map of the sun stands on its head (`sun_fit.frag`), so what looks at the sun runs the other
/// way round there. False: as in every other picture.
fn turn_over(gl: &Gl, is_over: bool) {
    gl.glFrontFace(if is_over { CLOCKWISE } else { COUNTER_CLOCKWISE })
}

/// Whether `Reach` knows where things are: of what is in pieces, or lies lower with its ground, only the shader does.
fn knows(things: Things, rounds: &[Round], frame: &Frame) -> bool {
    let moves = |(name, value): &(String, Value)| {
        ["u_pieces_apart", "u_ground_offset"].contains(&name.as_str()) && !value.is_nothing()
    };
    things.table.is_some() && rounds.is_empty() && !frame.settings.iter().any(moves)
}

/// The casters as draws on the card, all of them for each part of the sun's map one after the other. After `sort` the
/// draws that a part does not need have no copies.
struct Sorted {
    commands: Vec<Command>,
    /// How many of each run are left in each part, on the card.
    counts: u32,
    /// Those of one part.
    many: usize,
    /// The runs of one part.
    runs: Vec<Run>,
}

/// What a camera shows of each block.
struct InView {
    /// From the scene into the picture.
    into: [f64; 16],
    /// `Renderer::changes` at that time.
    of: u64,
    shows: Vec<bool>,
}

/// Draws that need the same.
struct Run {
    end: usize,
    /// The material of a sheet that ripples.
    sheet: Option<usize>,
    /// How much of the shadow is gone.
    gone: f32,
    front_only: bool,
    is_copied: bool,
}

/// The settings and the sight of each face of the lamps, and what each reaches.
type FacesOfLamps<'a> = (&'a [(Settings, Sees)], Option<&'a Reach>);

impl DepthPass<'_> {
    fn sorted(
        &mut self,
        blocks: &[usize],
        sorter: &mut SunSort,
        reach: &Reach,
        own: &Asked,
        casts_backs: bool,
    ) -> Option<Sorted> {
        let things = self.things;
        let table = things.table?;
        let (mut commands, mut rooms) = std::mem::take(&mut sorter.spare);
        commands.clear();
        rooms.clear();
        let mut runs = Vec::new();
        let ripples = |at: usize| {
            Some(things.blocks[at].material).filter(|&own| rippled::moves(&things.materials[own]))
        };
        let is_front = |at: usize| {
            !casts_backs && things.materials[things.blocks[at].material].caster.front_only
        };
        let same =
            |a: usize, b: usize| ripples(a) == ripples(b) && things.gone(a) == things.gone(b);
        // Those that cast only with their front first, then the others: so there are few runs.
        let kind = |at: usize| (is_front(at), things.blocks[at].copies.is_some());
        let order = [(true, false), (true, true), (false, false), (false, true)]
            .map(|own| blocks.iter().copied().filter(move |&at| kind(at) == own));
        let order: Vec<usize> = order.into_iter().flatten().collect();
        let mut begins = Vec::new();
        for run in order.chunk_by(|&a, &b| kind(a) == kind(b) && same(a, b)) {
            begins.push(commands.len() as u32);
            for &at in run {
                let (block, (first, count)) = (&things.blocks[at], things.corners_of(at, true));
                if count == 0 {
                    continue; // a simpler mesh does without it
                }
                let (look, many) = match &block.copies {
                    Some(own) => (own.start, own.end - own.start),
                    None => (things.alike.looks[block.material] as u32, 1),
                };
                for copy in 0..many {
                    let look = look + copy;
                    commands.push(Command { count, copies: 1, first, vertex: 0, look });
                    let mut room = reach.boxed(at, copy as usize);
                    room[7] = runs.len() as f32;
                    rooms.push(room);
                }
            }
            runs.push(Run {
                end: commands.len(),
                sheet: ripples(run[0]),
                gone: things.gone(run[0]),
                front_only: is_front(run[0]),
                is_copied: things.blocks[run[0]].copies.is_some(),
            });
        }
        let many = commands.len();
        table.has_room(self.gl, many * own.parts);
        table.sorts(self.gl, |more, draws| {
            sorter.sort(self.gl, more, (&commands, &rooms, &begins), draws, own);
        });
        sorter.spare.1 = rooms;
        Some(Sorted { commands, counts: sorter.counts, many, runs })
    }

    /// Draw what is `sorted` into that *part*.
    fn draw_sorted(&mut self, own: &Sorted, light: Light, part: usize) {
        self.begin(&[0.0; 16], Some(&light), false);
        let Self { gl, program, things, .. } = self;
        let Some(table) = things.table else { return };
        table.again(gl);
        rippled::bind(gl, program, None);
        rounds::begin(gl, None, things.cuts);
        let (mut bound, mut begins, first) = (0, 0, part * own.many);
        turn_over(gl, true);
        for (at, run) in own.runs.iter().enumerate() {
            let &Run { end, sheet, gone, front_only, is_copied } = run;
            program.set_one(gl, "u_part_gone", &Value::Floats(1, vec![gone]));
            rippled::bind(gl, program, sheet.map(|own| &things.materials[own]));
            cull(gl, front_only);
            let left = (own.counts, part * own.runs.len() + at);
            let range = first + begins..first + end;
            table.draw_left(gl, things.mesh, (range, is_copied), left, &mut bound);
            begins = end;
        }
        cull(gl, false);
        turn_over(gl, false);
        rippled::bind(gl, program, None);
    }

    /// Draw the *blocks* by the way *into* the picture. *light*: they cast its shadow; else they
    /// are what a camera sees.
    fn draw(&mut self, blocks: &[usize], into: &Matrix, light: Option<Light>) {
        self.run(blocks, into, light, false, None);
    }

    /// The same once with each of those *times*, settings of the lamp's faces. The commands are
    /// made once for all: in a map of depths it does not matter what is drawn first.
    /// *reach*: where the things are; None: each face draws all of them.
    fn draw_each(
        &mut self,
        blocks: &[usize],
        light: Light,
        times: &[(Settings, Sees)],
        reach: Option<&Reach>,
    ) {
        self.run(blocks, &[0.0; 16], Some(light), false, Some((times, reach)));
    }

    /// Use the program with what it needs for all of them.
    fn begin(&mut self, into: &Matrix, light: Option<&Light>, faces: bool) {
        let Self { gl, program, things, bones, frame, .. } = self;
        let floats = |own: &[f64]| own.iter().map(|&at| at as f32).collect::<Vec<_>>();
        let one = |own: f32| Value::Floats(1, vec![own]);
        gl.glUseProgram(program.id);
        gl.glDisable(CULL_FACE);
        gl.glDisable(POLYGON_OFFSET_FILL);
        Mesh::begin(gl);
        if let Some(own) = things.burnt {
            own.bind(gl);
        }
        if let Some(own) = things.collapse {
            own.bind(gl);
        }
        program.set(gl, frame.settings);
        if things.mesh.skinned {
            bones.bind(gl);
            program.set_one(gl, "u_bone_count", &Value::Ints(1, vec![bones.count]));
        }
        program.set_one(gl, "u_light_vp", &Value::Matrices4(floats(into)));
        let part = light.and_then(|own| own.part).map_or(-1, |own| own as i32);
        program.set_one(gl, "u_sun_part", &Value::Ints(1, vec![part]));
        if let Some(own) = light {
            program.set_one(gl, "u_light_travel", &Value::Floats(3, floats(&own.way)));
            program.set_one(gl, "u_slope_power", &one(own.slope));
        }
        let flat = light.is_some_and(|own| own.flat);
        program.set_one(gl, "u_part_gone", &one(0.0));
        program.set_one(gl, "u_flatten", &one(f32::from(u8::from(flat))));
        // `Use::Depth`
        let casts = match light {
            Some(own) if own.is_lamp => 3,
            Some(_) => 1,
            None => 2 * i32::from(faces),
        };
        program.set_one(gl, "u_by_texture", &Value::Ints(1, vec![light.is_some().into()]));
        program.set_one(gl, "u_casts", &Value::Ints(1, vec![casts]));
    }

    /// *faces*: the program writes the ways of the faces too, and holes have their limits there.
    fn run(
        &mut self,
        order: &[usize],
        into: &Matrix,
        light: Option<Light>,
        faces: bool,
        faces_of_lamps: Option<FacesOfLamps>,
    ) {
        self.begin(into, light.as_ref(), faces);
        let Self { gl, program, things, rounds, given, .. } = self;
        let Things { mesh, blocks, materials, alike, table, .. } = *things;
        let same = if faces { &alike.looks } else { &alike.shapes };
        let mut shown: Vec<usize> = Vec::new();
        let one = |own: f32| Value::Floats(1, vec![own]);
        let is_front = light.as_ref().is_some_and(|own| own.front_only);
        turn_over(gl, is_front);
        let hides = |at: usize| {
            let own = &materials[blocks[at].material];
            faces && own.hides_back_faces || is_front && own.caster.front_only
        };
        let gone = |at: usize| if light.is_some() { things.gone(at) } else { things.half(at) };
        let ripples =
            |at: usize| Some(blocks[at].material).filter(|&own| rippled::moves(&materials[own]));
        let mut rippled_now = None;
        rippled::bind(gl, program, None);
        let mut bound = 0;
        let (times, reach) = faces_of_lamps.unwrap_or((&[], None));
        let nothing = [Settings::new()];
        let once = faces_of_lamps.is_none().then_some(&nothing).into_iter().flatten();
        let times_of = || once.clone().chain(times.iter().map(|own| &own.0));
        let shows = |round: Option<&Round>, shown: &mut Vec<usize>| {
            let draws = |at: &usize| round.is_none_or(|own| own.draws(&blocks[*at].corners));
            shown.clear();
            shown.extend(order.iter().copied().filter(draws));
        };
        let known = given.take();
        if let (Some(table), None) = (table, reach) {
            // All rounds are given to the card at once: a show has up to 22, and the sun's map 4 parts.
            let is_part = light.as_ref().is_some_and(|own| own.part.is_some());
            let own = if let Some(own) = known.filter(|_| is_part) {
                table.again(gl);
                own
            } else {
                let mut own = Given { commands: Vec::new(), rounds: Vec::new() };
                for round in rounds::all(rounds) {
                    shows(round, &mut shown);
                    let runs = || {
                        shown.chunk_by(|&a, &b| {
                            hides(a) == hides(b) && gone(a) == gone(b) && ripples(a) == ripples(b)
                        })
                    };
                    let (commands, ends) = things.commands(runs(), light.is_some());
                    let mut begins = own.commands.len();
                    let ends = ends.iter().map(|end| own.commands.len() + end);
                    let ranges = ends.map(|end| std::mem::replace(&mut begins, end)..end);
                    own.rounds.push(runs().map(|run| run[0]).zip(ranges).collect());
                    own.commands.extend(commands);
                }
                table.take(gl, &own.commands);
                own
            };
            for (round, runs) in rounds::all(rounds).zip(&own.rounds) {
                rounds::begin(gl, round, things.cuts);
                for time in times_of() {
                    program.set(gl, time);
                    for (at, range) in runs {
                        cull(gl, hides(*at));
                        program.set_one(gl, "u_part_gone", &one(gone(*at)));
                        let sheet = ripples(*at);
                        if sheet != rippled_now {
                            rippled::bind(gl, program, sheet.map(|own| &materials[own]));
                            rippled_now = sheet;
                        }
                        table.draw(gl, mesh, &own.commands, range.clone(), &mut bound);
                    }
                }
                cull(gl, false);
            }
            *given = is_part.then_some(own);
        }
        for round in rounds::all(rounds).filter(|_| table.is_none() || reach.is_some()) {
            rounds::begin(gl, round, things.cuts);
            shows(round, &mut shown);
            if let (Some(table), Some(reach)) = (table, reach) {
                let (mut commands, mut ends) = (Vec::new(), Vec::new());
                let fading = || shown.chunk_by(|&a, &b| gone(a) == gone(b));
                for (_, face) in times {
                    for run in fading() {
                        things.reached(run, reach, face, &mut commands);
                        ends.push((commands.len(), gone(run[0])));
                    }
                }
                table.take(gl, &commands);
                let mut begins = 0;
                for ((settings, _), ends) in times.iter().zip(ends.chunks(fading().count().max(1)))
                {
                    program.set(gl, settings);
                    for &(end, gone) in ends {
                        if begins < end {
                            program.set_one(gl, "u_part_gone", &one(gone));
                            table.draw(gl, mesh, &commands, begins..end, &mut bound);
                        }
                        begins = end;
                    }
                }
                program.set_one(gl, "u_part_gone", &one(0.0));
                continue;
            }
            let same = |at: usize| same[blocks[at].material];
            for own in shown.chunk_by(|&a, &b| {
                same(a) == same(b) && gone(a) == gone(b) && ripples(a) == ripples(b)
            }) {
                let kind = blocks[own[0]].material;
                program.set_one(gl, "u_part_gone", &one(gone(own[0])));
                let material = &materials[kind];
                let Caster { push, limit, lamp_limit, depth_limit, .. } = material.caster;
                let shadow = light.as_ref().map(|own| if own.is_lamp { lamp_limit } else { limit });
                program.set_material(gl, &material.settings, alike.model);
                let holes = shadow.map_or(material.alpha == Alpha::Mask, |own| own > 0.0);
                let holes = i32::from(holes);
                program.set_one(gl, "u_mode", &Value::Ints(1, vec![holes]));
                let limit = shadow.unwrap_or(depth_limit);
                let limit = material.corner.limit.filter(|_| faces).unwrap_or(limit);
                program.set_one(gl, "u_alpha_cutoff", &one(limit));
                let push = if light.is_some() { push } else { 0.0 };
                program.set_one(gl, "u_caster_offset", &one(push));
                let holes = &alike.holes[kind];
                let textures = if faces { &material.textures } else { holes };
                for &(unit, texture) in textures.iter().filter(|_| !alike.walls[kind]) {
                    gl.glActiveTexture(TEXTURE0 + unit);
                    gl.glBindTexture(TEXTURE_2D, texture);
                }
                rippled::bind(gl, program, ripples(own[0]).map(|own| &materials[own]));
                // Only what the picture shows may darken it.
                cull(gl, hides(own[0]));
                for time in times_of() {
                    program.set(gl, time);
                    mesh.draw(gl, own.iter().map(|&at| &blocks[at]), &mut bound);
                }
                cull(gl, false);
            }
        }
        rounds::end(gl);
        turn_over(gl, false);
        gl.glBindVertexArray(0);
        gl.glActiveTexture(TEXTURE0);
    }
}

impl Renderer {
    /// # Safety
    /// As for `Gl::load`, as long as the renderer is used.
    pub unsafe fn new(find: Loader) -> Result<Self, String> {
        // SAFETY: the caller holds what `Gl::load` asks for.
        let builds_beside = unsafe { early::allow_threads(find) };
        // SAFETY: the caller holds what `Gl::load` asks for.
        unsafe { Self::made(find, builds_beside) }
    }

    /// One more in a context that has a renderer already.
    ///
    /// # Safety
    /// As for `new`.
    pub unsafe fn beside(find: Loader) -> Result<Self, String> {
        // SAFETY: the caller holds what `Gl::load` asks for.
        unsafe { Self::made(find, early::has_threads(find)) }
    }

    /// # Safety
    /// As for `Gl::load`.
    unsafe fn made(find: Loader, builds_beside: bool) -> Result<Self, String> {
        Ok(Self {
            builds_beside,
            // SAFETY: the caller holds what it asks for.
            gl: unsafe { Gl::load(find)? },
            // SAFETY: as above.
            more: unsafe { More::load(find) },
            table: None,
            programs: HashMap::new(),
            early: Early::default(),
            mesh: Mesh::default(),
            bones: Bones::default(),
            poses: None,
            blocks: Vec::new(),
            places: Vec::new(),
            counts: Vec::new(),
            left_out: HashMap::new(),
            shade_gone: HashMap::new(),
            half_gone: HashMap::new(),
            verdicts: Vec::new(),
            levels: HashMap::new(),
            casters_of: HashMap::new(),
            simpler: Simpler::default(),
            reach: Reach::default(),
            eye: 1.0,
            sun_sort: None,
            stood: None,
            settled: 0,
            reaches_all: false,
            sorts_nothing: false,
            draws_beside: true, // only the object itself asks for less
            knows_places: false,
            in_picture: None,
            casts_backs: false,
            marks_cells: false,
            sun_costs: Costs::All,
            alike: Alike::default(),
            materials: Vec::new(),
            hidden: Vec::new(),
            shows_inside: false,
            over_time: false,
            then: Settings::new(),
            moves_early: true,
            moves_into: None,
            has_moved: false,
            shades: None,
            lamp_texts: None,
            depth_first: true,
            one_depth: true,
            ground_first: false,
            by_metres: true,
            laid: Target::new(0, 0, true),
            laid_by: [0.0; 16],
            is_laid: false,
            laid_into: None,
            many: Target::new(R11F_G11F_B10F, 1, true),
            many_samples: None,
            is_many: false,
            stone_text: None,
            wind_text: None,
            water_shader: None,
            surface_shader: None,
            burnt: None,
            collapse: None,
            plain: 0,
            empty: 0,
            lamp_depth: [None, None],
            cuts: false,
            gathered: Gathered::default(),
            casters: Vec::new(),
            lamp_casters: Vec::new(),
            seen: Default::default(),
            depth: [None, None],
            falling_depth: [None, None],
            sun: SunMap::default(),
            parts: None,
            falls: None,
            found: 0,
            corners: None,
            shade: 0,
            walls_mirror: None,
            wall_mirror: 0,
            skins: None,
            skin_light: 0,
            last_scene: 0,
            contact: (0, 0.0),
            faces: [None, None],
            rounds: Vec::new(),
            changes: 0,
        })
    }

    /// The functions, for `Textures`.
    pub fn gl(&self) -> &Gl {
        &self.gl
    }

    /// Take another model. One with bones stands as it was made until `pose`.
    pub fn model(
        &mut self,
        corners: &Corners,
        blocks: Vec<Block>,
        materials: Vec<Material>,
    ) -> Result<(), String> {
        self.begins(corners, blocks, materials)?;
        self.ends()
    }

    /// `model` in two steps, for what comes while pictures are drawn: the driver begins its programs, and nothing
    /// waits for them. Draw nothing with it before `ends`, and call that when `is_built`. Not where it pauses
    /// (`crate::pause`) either: it has the new looks and still the old mesh there.
    pub fn begins(
        &mut self,
        corners: &Corners,
        mut blocks: Vec<Block>,
        mut materials: Vec<Material>,
    ) -> Result<(), String> {
        fits(corners, &blocks, &materials)?;
        if self.found == 0 {
            self.found = sun_fit::buffer(&self.gl);
        }
        usual::complete(&mut materials);
        self.mesh.forget(&self.gl);
        if corners.skinned {
            self.bones.set(&self.gl, &[]);
        }
        self.alike = Alike::new(&materials, &blocks, corners);
        crate::pause::gives();
        let copied = Rows::new(&mut blocks, corners.copies, &self.alike.looks);
        let corners = &Corners { copies: &copied.copies, ..*corners };
        let order = Gathered::new(&blocks, &materials, &self.alike, |_| false).all();
        let mut simpler = std::mem::take(&mut self.simpler);
        if !fits_too(&simpler, corners, blocks.len()) {
            simpler = Simpler::default();
        }
        let knows = self.knows_places || self.lamp_texts.is_some();
        self.reach = if knows { Reach::new(corners, &blocks, &simpler) } else { Reach::default() };
        let order = order.iter().map(|&at| &blocks[at]);
        crate::pause::gives();
        self.mesh = Mesh::new(&self.gl, corners, order, &simpler);
        crate::pause::gives();
        self.places = blocks.iter().map(|own| self.mesh.place(own)).collect();
        self.counts = blocks.iter().map(|own| own.corners.end - own.corners.start).collect();
        self.left_out.clear();
        self.shade_gone.clear();
        self.half_gone.clear();
        self.casters_of.clear();
        let behind = self.mesh.behind();
        let own = |(block, [a, b, c, d]): Level| {
            let one = |own: Range<u32>| (behind + own.start, own.end - own.start);
            let finest = (self.places[block], self.counts[block]);
            (block, [finest, one(a), one(b), one(c), one(d)])
        };
        self.levels = simpler.levels.into_iter().map(own).collect();
        self.no_programs();
        self.table =
            self.more.and_then(|more| Table::new(&self.gl, more, &materials, &self.alike, &copied));
        (self.blocks, self.materials) = (blocks, materials);
        self.in_picture = None;
        // Nothing is drawn before `ends` has filled these again.
        self.gathered = Gathered::default();
        self.casters.clear();
        self.lamp_casters.clear();
        self.seen = Default::default();
        self.begins_all(Writes::Light);
        Ok(())
    }

    /// Whether `ends` has nothing to wait for. A driver that does not say so has to be waited for.
    pub fn is_built(&self) -> bool {
        !self.builds_beside || self.early.are_built(&self.gl)
    }

    /// After `begins`: wait for what is not built yet.
    pub fn ends(&mut self) -> Result<(), String> {
        // All versions now: none is built in the middle of a movement.
        if let Err(why) = self.build_all(Writes::Light) {
            let Some(mut table) = self.table.take() else { return Err(why) };
            eprintln!("no table of materials, each is drawn alone: {why}");
            table.forget(&self.gl);
            self.no_programs();
            self.build_all(Writes::Light)?;
        }
        self.hide(|_| false);
        self.parts.iter_mut().for_each(SunParts::another);
        Ok(())
    }

    /// Whether it can draw some blocks simpler.
    pub fn has_simpler(&self) -> bool {
        !self.levels.is_empty() && self.table.is_some()
    }

    /// Draw that *block* with its mesh of that *level* from now on, 0: the finest. Only with a
    /// table of materials; without one all have the finest. *casts*: the level of its shadow.
    pub fn takes(&mut self, block: usize, level: usize, casts: usize) {
        match self.levels.get(&block).and_then(|own| own.get(casts)).filter(|_| casts != level) {
            Some(own) => self.casters_of.insert(block, *own),
            None => self.casters_of.remove(&block),
        };
        if let Some(own) = self.levels.get(&block).and_then(|own| own.get(level)) {
            self.is_laid &= (self.places[block], self.counts[block]) == *own;
            match self.left_out.get_mut(&block) {
                Some(left) => *left = *own,
                None => (self.places[block], self.counts[block]) = *own,
            }
        }
    }

    /// Draw nothing of that *block* from now on, or again the level that it `takes`.
    pub fn leaves_out(&mut self, block: usize, is_out: bool) {
        if block >= self.counts.len() || is_out == self.left_out.contains_key(&block) {
            return;
        }
        self.is_laid = false;
        if is_out {
            self.left_out.insert(block, (self.places[block], self.counts[block]));
            self.counts[block] = 0;
        } else if let Some(own) = self.left_out.remove(&block) {
            (self.places[block], self.counts[block]) = own;
        }
        self.moved(); // its shadow goes with it
    }

    /// So much of the shadow of that *block* is not there from now on: it has holes, 0: none.
    pub fn thins_shadow(&mut self, block: usize, gone: f32) {
        let before = match gone > 0.0 {
            true => self.shade_gone.insert(block, gone),
            false => self.shade_gone.remove(&block),
        };
        self.changes += u64::from(before.unwrap_or(0.0) != gone);
    }

    /// So much of the picture of that *block* is not there from now on: it is mixed (`draw_half`).
    pub fn thins(&mut self, block: usize, gone: f32) {
        let before = match gone > 0.0 {
            true => self.half_gone.insert(block, gone),
            false => self.half_gone.remove(&block),
        };
        self.is_laid &= before.unwrap_or(0.0) == gone;
    }

    /// What is told of each material from now on. Empty: nothing, and what looks the same is drawn as one again.
    pub fn judges(&mut self, own: Vec<Verdict>) {
        self.verdicts = own;
    }

    /// How much of the picture of that block is not there.
    fn half(&self, at: usize) -> f32 {
        self.half_gone.get(&at).copied().unwrap_or(0.0)
    }

    pub fn blocks(&self) -> usize {
        self.counts.len()
    }

    /// Move the bones: a matrix for each, column by column (`Bones::set`).
    pub fn pose(&mut self, matrices: &[[f32; 16]]) {
        self.bones.set(&self.gl, matrices);
        self.changes += 1;
    }

    /// The card poses the bones from now on, with these *keys* and *joints* (`Poses::new`).
    ///
    /// # Safety
    /// As for `Gl::load`.
    pub unsafe fn poses_itself(
        &mut self,
        find: Loader,
        keys: &[[u32; 4]],
        joints: &[[u32; 4]],
    ) -> Result<(), String> {
        // SAFETY: the caller holds what `Gl::load` asks for.
        self.poses = Some(unsafe { Poses::new(&self.gl, find, keys, joints)? });
        Ok(())
    }

    /// Whether `poses_itself` went well.
    pub fn is_posing(&self) -> bool {
        self.poses.is_some()
    }

    /// Move the *count* bones as the *orders* say.
    pub fn pose_by(&mut self, orders: &Orders, count: usize) {
        if let Some(poses) = &mut self.poses {
            poses.run(&self.gl, orders, &mut self.bones, count);
        }
        self.changes += 1;
    }

    /// For --poses: the matrices that the card has now.
    pub fn posed(&self) -> Vec<[f32; 16]> {
        self.bones.read(&self.gl)
    }

    /// The corners from *first* on are elsewhere now, like those of a flag: all their numbers.
    /// *casts*: their shadow is another one too; say so once a picture, for all that moved.
    pub fn moves_corners(&mut self, first: usize, numbers: &[f32], casts: bool) {
        self.mesh.rewrite(&self.gl, first, numbers);
        let each = Corners { skinned: self.mesh.skinned, ..Corners::default() }.each();
        self.reach.rewritten(first as u32, numbers, each);
        self.changes += u64::from(casts);
    }

    /// The model is in pieces, which are where the tables of the *rounds* say; empty: it is whole.
    /// The settings of the frame have to say the same (u_pieces_apart).
    pub fn apart(&mut self, rounds: Vec<Round>) {
        self.rounds = rounds;
        self.moved();
    }

    /// How that material looks.
    pub fn material(&self, number: usize) -> Option<&Material> {
        self.materials.get(number)
    }

    /// What of the model is solid and not hidden, back from the card.
    pub fn walls(&self) -> Walls {
        let (numbers, list, pieces) = self.mesh.fetch(&self.gl);
        let of = |&at: &usize| {
            let block = &self.blocks[at];
            let from = self.mesh.place(block) as usize;
            (block.material, from..from + block.corners.len())
        };
        let blocks = self.gathered.solid.iter().map(of).collect();
        let each = Corners { skinned: self.mesh.skinned, ..Corners::default() }.each();
        Walls { each, numbers, pieces, list, blocks }
    }

    /// Leave out the materials that are *hidden*.
    pub fn hide(&mut self, hidden: impl Fn(usize) -> bool) {
        self.hidden = (0..self.materials.len()).map(&hidden).collect();
        self.gathered = Gathered::new(&self.blocks, &self.materials, &self.alike, &hidden);
        [self.casters, self.lamp_casters] = [false, true]
            .map(|is_lamp| casters(&self.blocks, &self.materials, &self.alike, is_lamp, &hidden));
        self.seen = [false, true].map(|through| {
            joined(&self.blocks, &self.materials, &self.alike, |at| {
                !hidden(at) && self.materials[at].blends() == through
            })
        });
        self.moved();
    }

    /// Let the driver begin what the materials need, all at once.
    fn begins_all(&self, writes: Writes) -> HashSet<Version> {
        let (skinned, table) = (self.mesh.skinned, self.table.as_ref());
        if writes == Writes::Light {
            let burnt = self.burnt.as_ref().map(Burnt::text);
            let [vertex, fragment] = depth_texts(skinned, self.wind_text.as_ref(), burnt, None);
            let depth = texts(table, [&vertex, &fragment], Use::Depth);
            self.early.begin(&self.gl, depth); // the first shadow takes it
        }
        let used: HashSet<_> = self.materials.iter().map(version_of).collect();
        for writes in self.all_writes(writes) {
            for &own in &used {
                if !self.programs.contains_key(&(own, skinned, writes)) {
                    self.early
                        .begin(&self.gl, scene_texts(table, own, skinned, writes, self.own()));
                }
            }
        }
        used
    }

    /// *writes* and what else is drawn of the same things.
    fn all_writes(&self, writes: Writes) -> impl Iterator<Item = Writes> + use<> {
        // The normals are waited for in `corners`.
        let too = (self.shades == Some(Which::Anno117)).then_some(Writes::Normals);
        let first = self.depth_first.then_some(Writes::Depth);
        let moves = self.over_time.then_some(Writes::Movement);
        let is_both = moves.is_some() && too.is_some() && self.moves_early;
        let both = is_both.then_some(Writes::NormalsMoving);
        let is_once = self.shades == Some(Which::Anno1800) && self.one_depth && self.depth_first;
        let faces = is_once.then_some(Writes::Faces);
        [Some(writes), too, first, moves, both, faces].into_iter().flatten()
    }

    /// The same, and wait for it.
    fn build_all(&mut self, writes: Writes) -> Result<(), String> {
        let (used, skinned) = (self.begins_all(writes), self.mesh.skinned);
        let first = (self.depth_first && writes == Writes::Light).then_some(Writes::Depth);
        used.into_iter().try_for_each(|own| {
            let all = [Some(writes), first].into_iter().flatten();
            all.into_iter().try_for_each(|writes| self.build(own, skinned, writes))
        })
    }

    /// Let the driver build in the meantime what the objects of this game need, whose texts the renderer has: it keeps
    /// that for the next renderer, also for that of another start of the program. The texts go by the game and not by the
    /// object, but for the kinds of surfaces, joints, lamps that cast shadows (*lamps*) and holes that damage burns (*burnt*).
    /// Nothing waits for it.
    /// *collapse*: what draws a building that is taken away.
    pub fn prepares(
        &self,
        lamps: Option<&lamp_shadows_117::Texts>,
        burnt: Option<&str>,
        collapse: Option<&collapse::Texts>,
    ) {
        let Some(table) = &self.table else { return }; // without one the texts are short
        let begins = |own, skinned, writes, lamps| {
            let what = Own { lamps, stone: None, burnt, collapse, ..self.own() };
            self.early.later(scene_texts(Some(table), own, skinned, writes, what));
        };
        for skinned in [true, false] {
            for burnt in [None, burnt] {
                let [vertex, fragment] = depth_texts(skinned, self.wind_text.as_ref(), burnt, None);
                let own = texts(Some(table), [&vertex, &fragment], Use::Depth);
                self.early.later(own);
            }
            // An object with a single joint or somebody at it is drawn whole by the shaders with joints: nearly all are.
            let rare = [Version::Water, Version::Ground].into_iter().filter(|_| skinned);
            for own in
                [Version::Surface].into_iter().chain(burnt.map(|_| Version::Burnt)).chain(rare)
            {
                self.all_writes(Writes::Light)
                    .for_each(|writes| begins(own, skinned, writes, None));
            }
            if lamps.is_some() {
                begins(Version::Surface, skinned, Writes::Light, lamps);
            }
            if collapse.is_some() {
                begins(Version::Falls, skinned, Writes::Light, None);
            }
            if let Some(own) = collapse.filter(|own| own.casts()) {
                let [vertex, fragment] =
                    depth_texts(skinned, self.wind_text.as_ref(), None, Some(own));
                self.early.later(texts(Some(table), [&vertex, &fragment], Use::Depth));
            }
        }
    }

    /// Let the driver end one of what `prepares` began; false: none is left. For a thread on which nobody waits.
    pub fn finishes(&self) -> bool {
        self.early.finishes(&self.gl)
    }

    /// Damage burns holes into those *parts* (`Material::burnt` is their number), before `model`. Whether there are any.
    pub fn has_burnt(
        &mut self,
        text: String,
        own: &burnt::Pictures,
        parts: &[burnt::Part],
    ) -> bool {
        self.burnt = Burnt::new(&self.gl, text, own, parts);
        self.burnt.is_some()
    }

    /// *open*: which burnt holes of the part with that number are open, a bit each.
    pub fn burns(&mut self, open: impl Fn(usize) -> u32) {
        if self.burnt.as_mut().is_some_and(|own| own.opens(&self.gl, open)) {
            self.changes += 1; // the sun shines through them
        }
    }

    /// What draws a building that is taken away, with the *noise* of its game: the driver begins with it now. After `model`;
    /// before `collapses`, best long before.
    pub fn has_collapse(&mut self, own: collapse::Texts, noise: &GhostNoise) -> Result<(), String> {
        self.collapse.take().into_iter().for_each(|own| own.forget(&self.gl));
        self.collapse = Some(Falls::new(&self.gl, own, noise)?);
        let (skinned, table) = (self.mesh.skinned, self.table.as_ref());
        let own = scene_texts(table, Version::Falls, skinned, Writes::Light, self.own());
        self.early.begin(&self.gl, own);
        if let Some(own) = self.falling_casts(skinned) {
            self.early.begin(&self.gl, own);
        }
        Ok(())
    }

    fn falling_casts(&self, skinned: bool) -> Option<[String; 2]> {
        let own = self.collapse.as_ref().map(Falls::texts).filter(|own| own.casts())?;
        let burnt = self.burnt.as_ref().map(Burnt::text);
        let [vertex, fragment] = depth_texts(skinned, self.wind_text.as_ref(), burnt, Some(own));
        Some(texts(self.table.as_ref(), [&vertex, &fragment], Use::Depth))
    }

    /// *all* fall in the pictures that follow, until the next call; before `cast_parts` of the picture. Empty: nothing does.
    /// Whether it `has_collapse`: if not, whoever shows it has to go on without.
    pub fn collapses(&mut self, all: &[Collapse]) -> bool {
        let Some(own) = &mut self.collapse else { return false };
        if own.takes(&self.gl, all) {
            self.moved();
        }
        true
    }

    /// Draw what falls, after `draw_solid`: how many draws. Nothing falls: nothing is done.
    pub fn draw_collapse(&mut self, frame: &Frame) -> Result<usize, String> {
        let Some(own) = self.collapse.as_ref().filter(|own| !own.is_empty()) else { return Ok(0) };
        let passes = own.texts().passes.clone();
        self.build(Version::Falls, self.mesh.skinned, Writes::Light)?;
        let is_body = |at: &usize| {
            let kind = self.blocks[*at].material;
            !self.hidden[kind] && matches!(self.materials[kind].kind, Kind::Model | Kind::Glass)
        };
        let order: Vec<usize> = (0..self.blocks.len()).filter(is_body).collect();
        // Both were worked out without what falls.
        let shade = std::mem::take(&mut self.shade);
        let contact = std::mem::take(&mut self.contact.1);
        self.gl.glEnable(DEPTH_TEST);
        self.gl.glDepthFunc(LEQUAL as u32);
        self.gl.glDepthMask(1);
        self.gl.glDisable(BLEND);
        let done = passes.iter().try_for_each(|&offset| {
            let set = Set { writes: Writes::Light, falls: Some(offset), ..Set::default() };
            self.draw_with(&order, frame, set).map(|_| ())
        });
        self.gl.glDepthFunc(LESS);
        (self.shade, self.contact.1) = (shade, contact);
        done.map(|()| passes.len())
    }

    fn own(&self) -> Own<'_> {
        Own {
            lamps: self.lamp_texts.as_ref(),
            stone: self.stone_text.as_ref(),
            wind: self.wind_text.as_ref(),
            burnt: self.burnt.as_ref().map(Burnt::text),
            collapse: self.collapse.as_ref().map(Falls::texts),
            water: self.water_shader.as_ref(),
            surface: self.surface_shader.as_ref(),
        }
    }

    fn no_programs(&mut self) {
        self.early.forget(&self.gl);
        for (_, program) in self.programs.drain() {
            self.gl.glDeleteProgram(program.id);
        }
        for program in self
            .depth
            .iter_mut()
            .chain(&mut self.falling_depth)
            .chain(&mut self.faces)
            .chain(&mut self.lamp_depth)
            .filter_map(Option::take)
        {
            self.gl.glDeleteProgram(program.id);
        }
    }

    fn build(&mut self, version: Version, skinned: bool, writes: Writes) -> Result<(), String> {
        if !self.programs.contains_key(&(version, skinned, writes)) {
            let texts = { scene_texts(self.table.as_ref(), version, skinned, writes, self.own()) };
            let made = self
                .early
                .take(&self.gl, texts)
                .map_err(|error| format!("{version:?}, bones {skinned}, {writes:?}: {error}"))?;
            self.programs.insert((version, skinned, writes), made);
        }
        Ok(())
    }

    /// Build each version of the scene shader that the present model could ask for, for a test: a fault in one shows
    /// only when an object needs it. Gives back how many there are, and what the driver says of those that fail.
    pub fn tries_all(&self) -> (usize, Vec<String>) {
        // The driver builds many at once; only then is the first one waited for.
        let mut begun = Vec::new();
        let stone = self.stone_text.as_ref().map(|_| Version::Stone);
        let all = [Version::Surface, Version::Ground, Version::Water, Version::Film]
            .into_iter()
            .chain(stone)
            .chain(self.burnt.as_ref().map(|_| Version::Burnt));
        let falls = self.collapse.as_ref().map(|_| Version::Falls);
        let ways = [
            Writes::Light,
            Writes::Normals,
            Writes::Depth,
            Writes::Movement,
            Writes::NormalsMoving,
            Writes::Faces,
        ];
        for (own, skinned) in all.flat_map(|own| [(own, false), (own, true)]) {
            for (writes, table) in
                ways.into_iter().flat_map(|own| [(own, None), (own, self.table.as_ref())])
            {
                let [vertex, fragment] = scene_texts(table, own, skinned, writes, self.own());
                let what =
                    format!("{own:?}, bones {skinned}, {writes:?}, table {}", table.is_some());
                begun.push((what, Begun::new(&self.gl, &vertex, &fragment)));
            }
        }
        for (own, skinned) in falls.into_iter().flat_map(|own| [(own, false), (own, true)]) {
            for table in [None, self.table.as_ref()] {
                let [vertex, fragment] =
                    scene_texts(table, own, skinned, Writes::Light, self.own());
                let what = format!("{own:?}, bones {skinned}, table {}", table.is_some());
                begun.push((what, Begun::new(&self.gl, &vertex, &fragment)));
            }
            if let Some([vertex, fragment]) = self.falling_casts(skinned) {
                let what = format!("the sun's map of what falls, bones {skinned}");
                begun.push((what, Begun::new(&self.gl, &vertex, &fragment)));
            }
        }
        for skinned in [false, true] {
            let burnt = self.burnt.as_ref().map(Burnt::text);
            let [vertex, fragment] = depth_texts(skinned, self.wind_text.as_ref(), burnt, None);
            let lamps =
                self.lamp_texts.as_ref().map(|own| ("the lamps' maps", own.caster(&vertex)));
            for (what, vertex) in std::iter::once(("the sun's map", vertex)).chain(lamps) {
                let own = texts(self.table.as_ref(), [&vertex, &fragment], Use::Depth);
                let what = format!("{what}, bones {skinned}");
                begun.push((what, Begun::new(&self.gl, &own[0], &own[1])));
            }
        }
        let (many, mut faults) = (begun.len() + 1, Vec::new());
        for (what, own) in begun {
            match own.done(&self.gl) {
                Ok(program) => self.gl.glDeleteProgram(program.id),
                Err(why) => faults.push(format!("{what}: {why}")),
            }
        }
        match crate::particles::moves(&self.gl) {
            Ok(program) => self.gl.glDeleteProgram(program.id),
            Err(why) => faults.push(format!("smoke that moves its depth: {why}")),
        }
        (many, faults)
    }

    /// Let the sun cast shadows in the pictures that follow, until `no_sun`; before the first
    /// draw of each. *frame*: its settings, for what moves in the shader. The map is drawn anew
    /// only when it has to be, or `moved` was called.
    pub fn cast(&mut self, own: &Shining, frame: &Frame) -> Result<(), String> {
        self.no_sun();
        let gl = &self.gl;
        let (things, bones, rounds) = (things!(self), &self.bones, &self.rounds);
        let depth =
            if things.collapse.is_some() { &mut self.falling_depth } else { &mut self.depth };
        let mut pass = depth_pass(gl, depth, things, bones, rounds, frame, None)?;
        let slope = own.rules.slope_power;
        self.sun.update(&self.gl, own, self.changes, |into, way| {
            let light =
                Light { part: None, way, slope, flat: false, front_only: false, is_lamp: false };
            pass.draw(&self.casters, into, Some(light));
        })
    }

    /// The same with a map that is cut over what *camera* shows, as the games have it. False:
    /// that is not possible with this camera, `cast` is. *beside*: other models that cast their
    /// shadow into the same map; say `blows` when one moved.
    pub fn cast_parts(
        &mut self,
        own: &Shining,
        cut: &Cut,
        camera: &Camera,
        frame: &Frame,
        beside: &mut [&mut Self],
    ) -> Result<bool, String> {
        self.no_sun();
        if self.parts.as_ref().is_none_or(|parts| parts.cut() != cut) {
            self.parts.take().into_iter().for_each(|mut parts| parts.forget(&self.gl));
        }
        let parts = match &mut self.parts {
            Some(parts) => parts,
            none => none.insert(SunParts::new(&self.gl, cut.clone(), self.found)?),
        };
        parts.marks_cells = self.marks_cells;
        let costs = self.sun_costs;
        let gl = &self.gl;
        let (things, bones, rounds) = (things!(self), &self.bones, &self.rounds);
        let is_known = knows(things, rounds, frame)
            && !self.sorts_nothing
            && self.poses.is_none()
            && cut.rise.is_some();
        if is_known && self.sun_sort.is_none() {
            self.sun_sort = Some(SunSort::new(gl)?);
        }
        if is_known && self.stood != Some(self.changes) {
            self.stood = Some(self.changes);
            self.settled += u64::from(self.reach.stand(bones.matrices()));
        }
        // What is cut or taken apart shows the inside of its walls, so there these cast a shadow too.
        let casts_backs = self.casts_backs || !knows(things, rounds, frame) || cut.rise.is_none();
        let (reach, sorter) = (is_known.then_some(&self.reach), &mut self.sun_sort);
        let mut sorted: Option<Sorted> = None;
        let depth =
            if things.collapse.is_some() { &mut self.falling_depth } else { &mut self.depth };
        let mut pass = depth_pass(gl, depth, things, bones, rounds, frame, None)?;
        let slope = own.rules.slope_power;
        let mut wrong = Ok(());
        let see_through = !self.seen[1].is_empty();
        // One sample of the first depth, as the game fits its parts (shadow.fx:80).
        let laid = match &self.corners {
            Some(own) if self.is_many => own.scene(),
            _ => &self.laid,
        };
        let laid = Some(laid).filter(|own| self.is_laid && own.size == camera.size);
        let laid = laid.map(|own| Laid { of: own, projection: self.laid_by });
        let through = (see_through, laid);
        let done = parts.update(&self.gl, own, camera, self.changes, through, |what| match what {
            Draws::Seen(into, through) => pass.draw(&self.seen[usize::from(through)], into, None),
            Draws::Sorts(own) => {
                if let Some((sorter, reach)) = sorter.as_mut().zip(reach) {
                    sorter.costs = costs;
                    sorted = pass.sorted(&self.casters, sorter, reach, own, casts_backs);
                }
            }
            Draws::Cast(part, way) => {
                let light = || Light {
                    part: Some(part),
                    way,
                    slope,
                    flat: true,
                    front_only: !casts_backs,
                    is_lamp: false,
                };
                let is_painted = costs == Costs::All;
                if !is_painted {
                    gl.glEnable(RASTERIZER_DISCARD);
                }
                match &sorted {
                    Some(own) => pass.draw_sorted(own, light(), part),
                    None => pass.draw(&self.casters, &[0.0; 16], Some(light())),
                }
                if !is_painted {
                    gl.glDisable(RASTERIZER_DISCARD);
                }
                for beside in beside.iter_mut() {
                    if let Err(why) = beside.casts_too(light()) {
                        wrong = Err(why);
                    }
                }
            }
        });
        if let Some((own, sorter)) = sorted.zip(self.sun_sort.as_mut()) {
            sorter.spare.0 = own.commands;
        }
        wrong?;
        done
    }

    /// Cast its shadow into the map that is being drawn.
    fn casts_too(&mut self, light: Light) -> Result<(), String> {
        let gl = &self.gl;
        let frame = Frame { settings: &Settings::new(), scrolled: 0.0 };
        let things = things!(self);
        let depth =
            if things.collapse.is_some() { &mut self.falling_depth } else { &mut self.depth };
        let mut pass = depth_pass(gl, depth, things, &self.bones, &self.rounds, &frame, None)?;
        pass.draw(&self.casters, &[0.0; 16], Some(light));
        Ok(())
    }

    /// Let *lamps*, each with its number, cast shadows into the maps of *shadows*, for an *eye* there and the
    /// picture that *into* makes. Needs `lamp_texts`.
    pub fn cast_lamps(
        &mut self,
        shadows: &mut lamp_shadows_117::Shadows,
        lamps: &[(usize, anno_files::lamp_light::Shining)],
        eye: Point,
        into: &Matrix,
        frame: &Frame,
    ) -> Result<(), String> {
        let (gl, depth) = (&self.gl, &mut self.lamp_depth);
        // What falls casts none there.
        let things = Things { collapse: None, ..things!(self) };
        let (bones, rounds) = (&self.bones, &self.rounds);
        let texts = self.lamp_texts.as_ref();
        if texts.is_none() {
            return Ok(());
        }
        let mut pass = depth_pass(gl, depth, things, bones, rounds, frame, texts)?;
        let is_known = knows(things, rounds, frame) && !self.reaches_all && self.poses.is_none();
        let reach = &mut self.reach;
        if is_known && self.stood != Some(self.changes) {
            self.stood = Some(self.changes);
            self.settled += u64::from(reach.stand(bones.matrices()));
        }
        let reach = is_known.then_some(&*reach);
        let changes = [self.changes, self.settled];
        shadows.update(gl, lamps, (eye, into), changes, reach, |faces| {
            // The shipped bias takes the place of the sun's.
            // Lamps can stand inside of a building: Anno 117 draws both sides for them (model_footer.fxh:465).
            let way = [0.0; 3];
            let light = Light {
                part: None,
                way,
                slope: 1.0,
                flat: false,
                front_only: false,
                is_lamp: true,
            };
            pass.draw_each(&self.lamp_casters, light, faces, reach);
        })
    }

    /// The shadow of the next picture differs also when nothing moves: draw one more.
    pub fn sun_moves(&self) -> bool {
        self.parts.as_ref().is_some_and(|own| !own.settings.is_empty() && own.moving())
    }

    /// Where the people are that have a place of their own, as u_places has it.
    pub fn live(&mut self, places: &[crate::reach::Place]) {
        self.reach.live(places);
    }

    /// Something moved in the shader alone, wind for example: the next shadow is drawn anew.
    pub fn moved(&mut self) {
        self.changes += 1;
        self.settled += 1;
    }

    /// The wind goes through the plants. The game does not draw the lamps' maps of what stands still again for that.
    pub fn blows(&mut self) {
        self.changes += 1;
    }

    /// The shadow of the sun in this picture: what a shader has to know of it, and its map.
    pub fn sun_map(&self) -> Option<(&Settings, u32)> {
        shadow(&self.sun, &self.parts)
    }

    /// The card found out which casters each part of that map needs (`sun_sort`).
    pub fn sorts_casters(&self) -> bool {
        self.sun_sort.is_some()
    }

    /// The shadow of another model falls on this one, which casts none itself: a gun beside a
    /// building. For the pictures until the next call.
    pub fn under(&mut self, own: Option<&SunShadow>) {
        self.falls = own.map(|own| (own.settings.clone(), own.map));
    }

    /// No shadow of the sun from now on.
    pub fn no_sun(&mut self) {
        self.sun.settings.clear();
        self.parts.iter_mut().for_each(|own| own.settings.clear());
    }

    /// Have the pictures that follow darkened in corners by *own*, as `corner` makes it.
    pub fn corners(&mut self, own: CornerShade) -> Result<(), String> {
        self.no_corners();
        own.begins(&self.gl, &self.early);
        if own.which == Which::Anno117 {
            self.build_all(Writes::Normals)?;
        }
        self.corners = Some(own);
        Ok(())
    }

    pub fn no_corners(&mut self) {
        self.corners.take().into_iter().for_each(|mut own| own.forget(&self.gl));
        self.walls_mirror.take().into_iter().for_each(|mut own| own.forget(&self.gl));
        self.is_laid = false;
        self.wall_mirror = 0;
        self.shade = 0;
        self.contact = (0, 0.0);
    }

    /// Make the shade of the next picture, of that *size*, before its first draw and behind the
    /// shadow. It leaves another framebuffer bound.
    /// *straight*: without the shift of a picture that is smoothed over time.
    pub fn corner(
        &mut self,
        [projection, straight]: [&Matrix; 2],
        view: &Matrix,
        size: [i32; 2],
        frame: &Frame,
    ) -> Result<(), String> {
        (self.is_laid, self.laid_by) = (false, *projection);
        (self.has_moved, self.is_many) = (false, false);
        let is_its = |own: &CornerShade| own.which == Which::Anno117 && own.knows(projection);
        let moving = match self.moves_into.take() {
            Some((into, ways)) if self.moves_early && self.corners.as_ref().is_some_and(is_its) => {
                self.moving(frame, &ways)?.map(|own| (into, own))
            }
            _ => None,
        };
        self.wall_mirror = 0;
        self.shade = 0;
        self.contact = (0, 0.0);
        let Some(mut own) = self.corners.take_if(|own| own.knows(projection)) else {
            return Ok(());
        };
        let mut contact = (0, 0.0);
        let ways = moving.as_ref().map_or(0, |own| own.0);
        let done =
            own.begin(&self.gl, &self.early, size, projection[15] != 0.0, ways).and_then(|begun| {
                if !begun {
                    return Ok(0);
                }
                match own.which {
                    Which::Anno117 => {
                        self.normals(frame, view, &own, moving.as_ref().map(|own| &own.1))?;
                    }
                    Which::Anno1800 => {
                        let is_once = self.lays_once(&mut own, size, frame)?;
                        self.faces(projection, view, frame, is_once)?;
                        if is_once {
                            self.lays_rest(frame)?;
                            own.goes_on(&self.gl);
                        }
                    }
                }
                let shade = own.end(&self.gl, projection, view, self.eye);
                if let Some((mirror, drawn)) = self.walls_mirror.as_mut().zip(own.drawn())
                    && projection[15] == 0.0
                {
                    let camera = [projection, straight, view];
                    let went = if self.has_moved { ways } else { 0 };
                    let last = (self.last_scene, size, went);
                    self.wall_mirror = mirror.walls(&self.gl, drawn, camera, last)?.unwrap_or(0);
                }
                let sun = frame.settings.iter().find(|own| own.0 == "u_sun_dir").map(|own| &own.1);
                if let Some(Value::Floats(_, sun)) = sun
                    && let Ok(to_sun) = sun[..].try_into()
                {
                    contact = own.contacts((&self.gl, &self.early), (projection, view), to_sun)?;
                }
                Ok(shade)
            });
        self.corners = Some(own);
        self.shade = done?;
        self.contact = contact;
        Ok(())
    }

    /// The normals as the light uses them, and the depth: the solid parts, then the decals over
    /// them, then the depth of those that are the ground, once all have left their normals.
    /// Whether `corner` leaves a depth that `cast_parts` and `draw_solid` take: then it comes
    /// before both.
    pub fn lays(&self) -> bool {
        let is_ready = |own: &CornerShade| match own.which {
            Which::Anno117 => true,
            Which::Anno1800 => self.depth_first && self.many_samples.is_some(),
        };
        self.one_depth && self.corners.as_ref().is_some_and(is_ready)
    }

    /// Before each picture: how many samples a pixel its light has, 0: one. None: it does not go into the
    /// framebuffer that `lays_into` is told.
    pub fn has_samples(&mut self, own: Option<i32>) {
        self.many_samples = own;
    }

    /// Whether the depth of this picture lies there with all its samples: `draw_solid` may have it (`lays_into`).
    pub fn lies_in_samples(&self) -> bool {
        self.is_laid && self.is_many
    }

    /// Draw the solid models of Anno 1800 for the depth that everything reads, and give *own* one sample of it.
    /// False: that is not for this picture.
    fn lays_once(
        &mut self,
        own: &mut CornerShade,
        size: [i32; 2],
        frame: &Frame,
    ) -> Result<bool, String> {
        let is_on = self.one_depth && self.depth_first;
        let Some(samples) = self.many_samples.filter(|_| is_on) else { return Ok(false) };
        let first: Vec<usize> =
            self.gathered.solid.iter().copied().filter(|&at| self.is_once(at)).collect();
        if first.is_empty() {
            return Ok(false);
        }
        self.build_all(Writes::Faces)?;
        self.many.ready(&self.gl, size, samples)?;
        self.many.begin(&self.gl, 1);
        self.gl.glClearColor(0.0, 0.0, 0.0, 0.0);
        self.gl.glClear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
        self.draw(&first, frame, Writes::Faces)?;
        own.takes(&self.gl, &self.many)?;
        Ok(true)
    }

    /// The other solid parts, for the light alone: neither the corners nor the sun's shadow of Anno 1800 know them.
    fn lays_rest(&mut self, frame: &Frame) -> Result<(), String> {
        let rest: Vec<usize> =
            self.gathered.solid.iter().copied().filter(|&at| !self.is_once(at)).collect();
        self.many.begin(&self.gl, 1);
        self.draw(&rest, frame, Writes::Depth)?;
        if self.ground_first && !self.gathered.ground().is_empty() {
            self.earth(frame)?;
        }
        (self.is_laid, self.is_many) = (true, true);
        Ok(())
    }

    fn is_once(&self, at: usize) -> bool {
        is_laid_once(&self.materials[self.blocks[at].material])
    }

    fn normals(
        &mut self,
        frame: &Frame,
        view: &Matrix,
        into: &CornerShade,
        moving: Option<&Moving>,
    ) -> Result<(), String> {
        let (blocks, materials) = (&self.blocks, &self.materials);
        let part = |at: usize| materials[blocks[at].material].corner;
        let all = |own: &[usize], takes: &dyn Fn(usize) -> bool| -> Vec<usize> {
            own.iter().copied().filter(|&at| takes(at)).collect()
        };
        let writes = |at: usize| part(at).fills || part(at).blends;
        let first = self.ground_first && !self.gathered.ground().is_empty();
        let [before, solid] =
            if first { self.around_ground() } else { [Vec::new(), self.gathered.solid.clone()] };
        let (before, solid) = (all(&before, &writes), all(&solid, &writes));
        let rest = all(&self.gathered.solid, &|at| !part(at).fills && !part(at).blends);
        let sorted = self.gathered.far_to_near(view, |at| blocks[at].middle);
        let done = if first { self.gathered.ground().len() } else { 0 };
        let below = all(&sorted[..done], &|at| part(at).blends);
        let over = all(&sorted[done..], &|at| part(at).blends);
        let ground = all(&sorted, &|at| part(at).blends && part(at).is_ground);
        // What lies on something else moves with it.
        let ways = |gl: &Gl, on: u8| gl.glColorMaski(2, on, on, on, on);
        let begins = |gl: &Gl| {
            ways(gl, 0);
            gl.glDepthMask(0);
            gl.glEnable(BLEND);
            let (own, rest) = (SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
            gl.glBlendFuncSeparate(own, rest, own, rest);
        };
        if first {
            self.leaves_normals(&before, frame, moving)?;
            begins(&self.gl);
            let done = self.draw(&below, frame, Writes::Normals);
            ways(&self.gl, 1);
            done?;
            self.gl.glDisable(BLEND);
            self.gl.glDepthMask(1);
            self.earth(frame)?;
        }
        self.leaves_normals(&solid, frame, moving)?;
        self.has_moved = moving.is_some();
        // Before the ground, whose decals write a depth of their own.
        if self.one_depth {
            into.lays(&self.gl, &mut self.laid)?;
            self.draw(&rest, frame, Writes::Depth)?;
            into.goes_on(&self.gl);
            self.is_laid = true;
        }
        begins(&self.gl);
        let mut done = self.draw(&over, frame, Writes::Normals);
        self.gl.glDepthMask(1);
        self.gl.glBlendFuncSeparate(NONE, ONE, NONE, ONE);
        if done.is_ok() {
            // At its true place, without the metres of its pull: shades and short shadows ask it how
            // far the ground is, which the games know from the terrain.
            let (writes, pull) = (Writes::Normals, Some(DECAL_PULL));
            let set = Set { writes, pull, earth: true, ..Set::default() };
            done = self.draw_with(&ground, frame, set);
        }
        self.gl.glDisable(BLEND);
        ways(&self.gl, 1);
        done.map(|_| ())
    }

    /// The normals of *solid* parts, and of those that move how far they did.
    fn leaves_normals(
        &mut self,
        solid: &[usize],
        frame: &Frame,
        moving: Option<&Moving>,
    ) -> Result<(), String> {
        let Some(Moving { settings, blocks }) = moving else {
            return self.draw(solid, frame, Writes::Normals).map(|_| ());
        };
        let (moves, still): (Vec<usize>, Vec<usize>) =
            solid.iter().copied().partition(|at| blocks.contains(at));
        self.draw(&still, frame, Writes::Normals)?;
        self.draw(&moves, &Frame { settings, ..*frame }, Writes::NormalsMoving)?;
        Ok(())
    }

    /// What of the solid parts with a normal moves in this picture. None: nothing.
    fn moving(&mut self, frame: &Frame, ways: &[Matrix; 2]) -> Result<Option<Moving>, String> {
        let next = movement::then(frame.settings);
        let then = if self.then.is_empty() { next.clone() } else { self.then.clone() };
        let part = |at: usize| self.materials[self.blocks[at].material].corner;
        let mut blocks = self.movers(then != next);
        blocks.retain(|&at| part(at).fills || part(at).blends);
        if blocks.is_empty() {
            return Ok(None);
        }
        self.build_all(Writes::NormalsMoving)?;
        movement::bind(&self.gl, movement::THEN_BONES, self.bones.before());
        let settings = movement::settings(frame.settings, then, ways);
        Ok(Some(Moving { settings, blocks: blocks.into_iter().collect() }))
    }

    /// The solid parts that moved since the picture before. *blows*: the wind, or what else moves corners, changed.
    fn movers(&self, blows: bool) -> Vec<usize> {
        // Pieces apart: all of it. Else what hangs on bones that moved.
        let (apart, poses) = (!self.rounds.is_empty(), self.bones.is_new);
        let knows = self.stood == Some(self.changes);
        let moved = |at: usize| poses && (!knows || self.reach.has_moved(at));
        let sways = |at: usize| self.materials[self.blocks[at].material].sways();
        let solid = self.gathered.solid.iter().copied();
        solid.filter(|&at| apart || blows && sways(at) || moved(at)).collect()
    }

    /// Before each picture: where it says how far things moved, and the ways to the screen now and then
    /// (`OverTime::takes`). None: it is not smoothed over time.
    pub fn moves_into(&mut self, own: Option<(u32, [Matrix; 2])>) {
        (self.moves_into, self.has_moved) = (own, false);
    }

    /// The pass of the normals wrote how far things moved in this picture.
    pub fn has_moved(&self) -> bool {
        self.has_moved
    }

    /// The depth and the ways of the faces. *is_once*: without those that `lays_once` drew.
    fn faces(
        &mut self,
        projection: &Matrix,
        view: &Matrix,
        frame: &Frame,
        is_once: bool,
    ) -> Result<(), String> {
        let order: Vec<usize> = {
            let shown = self.gathered.solid.iter().chain(self.gathered.blended());
            let casts = |at: &&usize| self.materials[self.blocks[**at].material].corner.fills;
            shown.filter(casts).copied().filter(|&at| !is_once || !self.is_once(at)).collect()
        };
        let things = things!(self);
        let (gl, own) = (&self.gl, &mut self.faces[usize::from(self.mesh.skinned)]);
        let program = match own {
            Some(program) => program,
            none => {
                let vertex = if self.mesh.skinned { SKINNED_DEPTH_VERTEX } else { DEPTH_VERTEX };
                let text = corner_shade::faces_source();
                let vertex = winds(things.wind, vertex);
                let texts = texts(things.table, [&*vertex, &text], Use::Depth);
                none.insert(things.early.take(gl, texts)?)
            }
        };
        let eye = back(view).ok_or("the camera stands nowhere")?;
        let eye = eye[12..15].iter().map(|&own| own as f32).chain([1.0]).collect();
        gl.glUseProgram(program.id);
        program.set_one(gl, "u_to_eye", &Value::Floats(4, eye));
        let (bones, rounds) = (&self.bones, &self.rounds[..]);
        let mut pass = DepthPass { gl, program, things, bones, rounds, frame, given: None };
        pass.run(&order, &times(projection, view), None, true, None);
        Ok(())
    }

    /// Lay down how far each surface of the finished picture moved since the one before, into the
    /// framebuffer that is bound (`OverTime::begin`), and what is seen through. *ways*: to the
    /// screen now and then, without a shift; *seen*: the depth of the picture, and its projection.
    pub fn movement(
        &mut self,
        frame: &Frame,
        ways: &[Matrix; 2],
        (depth, projection): (u32, &Matrix),
    ) -> Result<(), String> {
        self.build_all(Writes::Movement)?;
        let next = movement::then(frame.settings);
        let is_first = self.then.is_empty();
        let then = std::mem::replace(&mut self.then, next);
        let then = if is_first { self.then.clone() } else { then };
        let blows = then != self.then;
        let mut settings = movement::settings(frame.settings, then, ways);
        let range = vec![projection[10] as f32, projection[14] as f32];
        settings.push(("u_seen_range".into(), Value::Floats(2, range)));
        settings.push(("u_seen_through".into(), Value::Floats(1, vec![0.0])));
        movement::bind(&self.gl, movement::THEN_BONES, self.bones.before());
        movement::bind(&self.gl, movement::SEEN, depth);
        self.gl.glDisable(BLEND);
        self.gl.glDisable(DEPTH_TEST);
        let of = |at: usize| &self.materials[self.blocks[at].material];
        let is_done = std::mem::take(&mut self.has_moved);
        let mut solid = self.movers(blows);
        // The rest has no normal, only a depth.
        solid.retain(|&at| !is_done || !of(at).corner.fills && !of(at).corner.blends);
        // What only lies on something else shines in its light and is no pane.
        let through = |at: &usize| of(*at).blends() && !of(*at).corner.blends;
        let panes: Vec<usize> = self.gathered.blended().iter().copied().filter(through).collect();
        if !solid.is_empty() {
            self.draw(&solid, &Frame { settings: &settings, ..*frame }, Writes::Movement)?;
        }
        if let Some(own) = settings.last_mut() {
            own.1 = Value::Floats(1, vec![1.0]);
        }
        if !panes.is_empty() {
            self.draw(&panes, &Frame { settings: &settings, ..*frame }, Writes::Movement)?;
        }
        self.gl.glEnable(DEPTH_TEST);
        self.bones.drawn();
        self.rounds.iter_mut().for_each(|own| own.before = own.table);
        Ok(())
    }

    /// The functions that not every card has.
    pub fn more(&self) -> Option<More> {
        self.more
    }

    /// The next picture has neither the shadow of the sun nor shade in its corners.
    pub fn no_shades(&mut self) {
        self.no_sun();
        self.shade = 0;
        self.contact = (0, 0.0);
    }

    /// Into which framebuffer `draw_solid` draws next: one sample a pixel, as large as `corner`
    /// was told, and with nothing in its depth yet.
    pub fn lays_into(&mut self, own: u32) {
        self.laid_into = Some(own);
    }

    /// Draw the solid parts; how many.
    pub fn draw_solid(&mut self, frame: &Frame) -> Result<usize, String> {
        self.skin(frame)?;
        self.gl.glEnable(DEPTH_TEST);
        self.gl.glDepthFunc(LESS);
        self.gl.glDepthMask(1);
        self.gl.glDisable(BLEND);
        if !self.ground_first || self.gathered.ground().is_empty() {
            let solid = std::mem::take(&mut self.gathered.solid);
            let done = self.lit(&solid, frame);
            self.gathered.solid = solid;
            return done;
        }
        let ([before, solid], ground) = (self.around_ground(), self.gathered.ground().to_vec());
        let first = self.draw(&before, frame, Writes::Light)?;
        self.begin_blended();
        let laid = self.draw_mixed(&ground, frame);
        self.end_blended();
        // A depth that `normals` or `lays_rest` has laid down has it already.
        if !self.is_laid || self.laid_into.is_none() {
            self.earth(frame)?;
        }
        Ok(first + laid? + self.lit(&solid, frame)?)
    }

    /// Blur the soft light of skin, if there is some. Not with parallel sight: its blur goes by the distance.
    fn skin(&mut self, frame: &Frame) -> Result<(), String> {
        self.skin_light = 0;
        let steep =
            frame.settings.iter().find(|own| own.0 == "u_proj").and_then(|own| match &own.1 {
                Value::Matrices4(own) => Some((own[5], own[15])),
                _ => None,
            });
        let steep = steep.filter(|own| own.1 == 0.0).map(|own| f64::from(own.0));
        let is_skin = |at: &usize| skin::is_skin(&self.materials[self.blocks[*at].material]);
        let own: Vec<usize> = self.gathered.solid.iter().copied().filter(is_skin).collect();
        let (false, Some(steep)) = (own.is_empty(), steep) else { return Ok(()) };
        let Some(mut skins) = self.skins.take() else { return Ok(()) };
        if !self.depth_first {
            self.build_all(Writes::Depth)?;
        }
        let before = Bound::now(&self.gl);
        let [.., across, down] = before.place;
        let done =
            skins.begin(&self.gl, [across, down]).and_then(|()| self.leaves_skin(&own, frame));
        let light = done.map(|()| skins.end(&self.gl, steep));
        before.again(&self.gl);
        self.skins = Some(skins);
        self.skin_light = light?;
        Ok(())
    }

    /// The depth of all that is solid, then the light and the kind of that *skin* where it is seen.
    fn leaves_skin(&mut self, skin: &[usize], frame: &Frame) -> Result<(), String> {
        let colors = |gl: &Gl, on: u8| {
            (0..2).for_each(|own| gl.glColorMaski(own, on, on, on, on));
        };
        let solid = self.gathered.solid.clone();
        colors(&self.gl, 0);
        let laid = self.draw(&solid, frame, Writes::Depth);
        colors(&self.gl, 1);
        laid?;
        self.gl.glDepthFunc(EQUAL);
        let left = self.draw_with(skin, frame, Set { skin: true, ..Set::default() });
        self.gl.glDepthFunc(LESS);
        left.map(|_| ())
    }

    /// Anno 117 blurs the light on skin by these *rules*.
    pub fn has_skin(&mut self, rules: Option<SkinRules>) {
        self.skins.take().into_iter().for_each(|mut own| own.forget(&self.gl));
        self.skins = rules.map(SkinBlur::new);
    }

    /// The depth of the ground below its pictures, without their pull. The games have it from the terrain, before
    /// the pictures and the models: it hides what of a building is in the ground.
    fn earth(&mut self, frame: &Frame) -> Result<(), String> {
        if !self.depth_first {
            self.build_all(Writes::Depth)?;
        }
        let ground = self.gathered.ground().to_vec();
        let colors = |gl: &Gl, on: u8| {
            (0..3).for_each(|own| gl.glColorMaski(own, on, on, on, on));
        };
        colors(&self.gl, 0);
        let set =
            Set { writes: Writes::Depth, pull: Some(EARTH_PULL), earth: true, ..Set::default() };
        let done = self.draw_with(&ground, frame, set);
        colors(&self.gl, 1);
        done.map(|_| ())
    }

    /// The solid ones that the game draws before the pictures on the ground, and the others.
    fn around_ground(&self) -> [Vec<usize>; 2] {
        let turn = |at: &usize| self.materials[self.blocks[*at].material].turn;
        let (before, solid) =
            self.gathered.solid.iter().partition(|at| turn(at) == Turn::BeforeDecals);
        [before, solid]
    }

    fn lit(&mut self, solid: &[usize], frame: &Frame) -> Result<usize, String> {
        if !self.depth_first {
            return self.draw(solid, frame, Writes::Light);
        }
        let colors = |gl: &Gl, on: u8| {
            (0..2).for_each(|own| gl.glColorMaski(own, on, on, on, on));
        };
        colors(&self.gl, 0);
        let laid = self.laid_into.take().filter(|_| std::mem::take(&mut self.is_laid));
        let first = match laid {
            Some(into) => {
                let from = if self.is_many { &self.many } else { &self.laid };
                from.gives_depth(&self.gl, into);
                self.gl.glBindFramebuffer(FRAMEBUFFER, into);
                Ok(0)
            }
            None => self.draw(solid, frame, Writes::Depth),
        };
        colors(&self.gl, 1);
        first?;
        self.gl.glDepthFunc(EQUAL);
        self.gl.glDepthMask(0);
        let done = self.draw(solid, frame, Writes::Light);
        self.gl.glDepthFunc(LESS);
        self.gl.glDepthMask(1);
        done
    }

    /// Draw what lets something through over the rest: `draw_laid`, then `draw_through`; how many.
    pub fn draw_blended(
        &mut self,
        frame: &Frame,
        view: &[f64; 16],
        middle: impl Fn(&Block) -> [f64; 3],
        before_water: impl FnOnce(&Gl) -> Settings,
        mirror: Option<Reflects>,
    ) -> Result<usize, String> {
        let laid = self.draw_laid(frame)?;
        Ok(laid + self.draw_through(frame, view, middle, before_water, mirror)?)
    }

    /// Draw the pictures on the ground and on walls that the game draws before all that is seen
    /// through (`Turn`); how many.
    pub fn draw_laid(&mut self, frame: &Frame) -> Result<usize, String> {
        let done = if self.ground_first { self.gathered.ground().len() } else { 0 };
        let laid = self.gathered.laid()[done..].to_vec();
        if laid.is_empty() {
            return Ok(0);
        }
        self.begin_blended();
        let drawn = self.draw_mixed(&laid, frame);
        self.end_blended();
        drawn
    }

    /// Draw the rest of what lets something through, the far parts first as the camera of *view*
    /// has them; how many. *middle*: where a block is now. *before_water* is called before the
    /// first water: that reads a copy of what is behind it. It gives the settings that differ
    /// from then on.
    pub fn draw_through(
        &mut self,
        frame: &Frame,
        view: &[f64; 16],
        middle: impl Fn(&Block) -> [f64; 3],
        before_water: impl FnOnce(&Gl) -> Settings,
        mirror: Option<Reflects>,
    ) -> Result<usize, String> {
        let blocks = &self.blocks;
        let mut sorted = self.gathered.far_to_near(view, |at| middle(&blocks[at]));
        sorted.drain(..self.gathered.laid().len());
        let is_water = |at: &usize| self.materials[self.blocks[*at].material].asks_depth();
        let water = sorted.iter().position(is_water).unwrap_or(sorted.len());
        self.begin_blended();
        let mut drawn = self.draw_mixed(&sorted[..water], frame);
        if drawn.is_ok() && water < sorted.len() {
            let mut settings = frame.settings.clone();
            settings.extend(before_water(&self.gl));
            if let Some(own) = mirror {
                let of = |at: usize| &self.materials[self.blocks[at].material];
                let is_wet = |at: &usize| of(*at).kind == Kind::Water;
                let wet: Vec<usize> = sorted[water..].iter().copied().filter(is_wet).collect();
                let told = self.mirrored(&wet, frame, &settings, own)?;
                settings.extend(told);
            }
            self.begin_blended(); // the copy may have changed it
            let frame = Frame { settings: &settings, ..*frame };
            drawn = self.draw_mixed(&sorted[water..], &frame).map(|count| water + count);
        }
        self.end_blended();
        drawn
    }

    /// Draw the solid blocks among these *triangles* and those that `thins` named once more, mixed by how much of them is there: `draw_solid` leaves
    /// out what is half there (`HALF`). As sbModelAlpha of Anno 1800 (model_common.fxh:686) they leave their depth.
    /// CLOSE: before all glass and water, which the game sorts among them.
    pub fn draw_half(
        &mut self,
        frame: &Frame,
        view: &[f64; 16],
        middle: impl Fn(&Block) -> [f64; 3],
        triangles: &[Range<u32>],
    ) -> Result<usize, String> {
        let is_theirs = |at: &usize| {
            if self.half_gone.contains_key(at) {
                return true;
            }
            let first = self.blocks[*at].corners.start / 3;
            let before = triangles.partition_point(|own| own.start <= first);
            before > 0 && first < triangles[before - 1].end
        };
        let far = |at: usize| {
            let [x, y, z] = middle(&self.blocks[at]);
            view[2] * x + view[6] * y + view[10] * z + view[14]
        };
        let own = self.gathered.solid.iter().copied().filter(is_theirs);
        let mut order: Vec<(f64, usize)> = own.map(|at| (far(at), at)).collect();
        if order.is_empty() {
            return Ok(0);
        }
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let order: Vec<usize> = order.into_iter().map(|own| own.1).collect();
        let mut settings = frame.settings.clone();
        settings.push((HALF.into(), Value::Ints(1, vec![2])));
        self.begin_blended();
        self.gl.glDepthMask(1);
        self.gl.glDepthFunc(LEQUAL as u32);
        let done = self.draw(&order, &Frame { settings: &settings, ..*frame }, Writes::Light);
        self.gl.glDepthFunc(LESS);
        self.end_blended();
        done
    }

    /// Draw them one after the other; those of `Material::mixed_depth` leave their depth, those of `over_all` ask for none.
    fn draw_mixed(&mut self, sorted: &[usize], frame: &Frame) -> Result<usize, String> {
        let of = |&at: &usize| &self.materials[self.blocks[at].material];
        let writes: Vec<(bool, bool)> =
            sorted.iter().map(of).map(|own| (own.mixed_depth, own.over_all)).collect();
        let (mut drawn, mut from) = (0, 0);
        for run in writes.chunk_by(|a, b| a == b) {
            let (leaves, over_all) = run[0];
            self.gl.glDepthMask((leaves && !over_all).into());
            self.gl.glDepthFunc(match (over_all, leaves) {
                (true, _) => ALWAYS,
                (_, true) => LEQUAL as u32,
                _ => LESS,
            });
            drawn += self.draw(&sorted[from..from + run.len()], frame, Writes::Light)?;
            from += run.len();
        }
        self.gl.glDepthMask(0);
        self.gl.glDepthFunc(LESS);
        Ok(drawn)
    }

    /// Let the *water* look for what it mirrors; what it has to be told then. Without the copies
    /// of the scene there is nothing to look at.
    fn mirrored(
        &mut self,
        water: &[usize],
        frame: &Frame,
        settings: &Settings,
        own: Reflects,
    ) -> Result<Settings, String> {
        let Some([scene, depth]) = own.copied.get() else { return Ok(Settings::new()) };
        let (into, spot) = (self.gl.bound_frame(), self.gl.bound_place());
        let size = [spot[2], spot[3]];
        let mut settings = settings.clone();
        settings.extend(own.mirror.begin(&self.gl, size)?);
        let masked = Frame { settings: &settings, ..*frame };
        self.draw(water, &masked, Writes::Light)?;
        let [projection, view] = own.camera;
        let straight = own.straight;
        let seen = Seen { projection, straight, view, size, scene, depth, way: None, went: 0 };
        let unit = usual::unit("u_water_mirror").unwrap_or_default();
        let told = own.mirror.trace(&self.gl, &seen, unit);
        self.gl.glBindFramebuffer(FRAMEBUFFER, into);
        self.gl.glViewport(spot[0], spot[1], spot[2], spot[3]);
        told
    }

    /// Draw the edges of all triangles; the settings of the *frame* say in which colour
    /// (`wires`). How many parts.
    pub fn draw_wires(&mut self, frame: &Frame) -> Result<usize, String> {
        self.gl.glEnable(DEPTH_TEST);
        self.gl.glDepthFunc(LESS);
        self.gl.glDepthMask(1);
        self.gl.glDisable(BLEND);
        self.gl.glPolygonMode(FRONT_AND_BACK, LINE);
        self.gl.glEnable(POLYGON_OFFSET_LINE);
        self.gl.glPolygonOffset(WIRES_PULL.0, WIRES_PULL.1);
        let is_seen = |at: &usize| !self.hidden[self.blocks[*at].material];
        let all: Vec<usize> = (0..self.blocks.len()).filter(is_seen).collect();
        let done = self.draw(&all, frame, Writes::Light);
        self.gl.glDisable(POLYGON_OFFSET_LINE);
        self.gl.glPolygonMode(FRONT_AND_BACK, FILL);
        done
    }

    /// Draw the building as its game plans, builds or upgrades it, which the settings of the
    /// *frame* say (u_plan), in the place of `draw_solid` and `draw_blended`. *keeps_depth*:
    /// sbGhostSolid of Anno 1800 writes its depth, that of Anno 117 does not. Decals, water and
    /// grounds are no part of it. How many parts.
    pub fn draw_planned(
        &mut self,
        frame: &Frame,
        look: Look,
        keeps_depth: bool,
    ) -> Result<usize, String> {
        let is_body = |at: &usize| {
            matches!(self.materials[self.blocks[*at].material].kind, Kind::Model | Kind::Glass)
        };
        let (is_plan, is_held) = (look.has_lines(), look == Look::Held);
        let all = 0..self.blocks.len();
        let is_seen = |at: &usize| !self.hidden[self.blocks[*at].material] && is_body(at);
        let order: Vec<usize> = all.filter(is_seen).collect();
        planned::begin(&self.gl, LEQUAL as u32, !is_plan || keeps_depth);
        // sbAlphaNoCull of what is built: both sides. The shade in corners is of the whole model.
        let sides = self.shows_inside;
        self.shows_inside |= !is_plan;
        let shade = std::mem::take(&mut self.shade);
        let contact = std::mem::take(&mut self.contact.1);
        // sbGhostDepth: the depth first, so that one looks through its nearest side alone.
        let colors = |gl: &Gl, on: u8| {
            (0..3).for_each(|own| gl.glColorMaski(own, on, on, on, on));
        };
        if is_held {
            colors(&self.gl, 0);
        }
        let laid = if is_held { self.draw(&order, frame, Writes::Depth) } else { Ok(0) };
        if is_held {
            colors(&self.gl, 1);
        }
        let done = laid.and_then(|_| self.draw(&order, frame, Writes::Light));
        (self.shows_inside, self.shade, self.contact.1) = (sides, shade, contact);
        self.gl.glDepthFunc(LESS);
        self.gl.glDepthMask(1);
        self.gl.glDisable(BLEND);
        done
    }

    /// Lay the hologram over what `draw_solid` has drawn, before `draw_blended`, with its line of
    /// light: only while it plays, which the settings of the *frame* say (u_scan). How many parts.
    /// The twin of GLMeshRenderer._draw_slice_edges.
    pub fn draw_edges(
        &mut self,
        frame: &Frame,
        view: &[f64; 16],
        middle: impl Fn(&Block) -> [f64; 3],
    ) -> Result<usize, String> {
        let mut order = self.gathered.solid.clone();
        order.extend(self.gathered.far_to_near(view, |at| middle(&self.blocks[at])));
        self.lay_over(&order, frame)
    }

    /// The same for the char and the embers of a burning hole (u_burn, u_glow).
    pub fn draw_char(&mut self, frame: &Frame) -> Result<usize, String> {
        let order = self.gathered.solid.clone();
        self.lay_over(&order, frame)
    }

    fn lay_over(&mut self, order: &[usize], frame: &Frame) -> Result<usize, String> {
        let one = |name: &str, own: f32| (name.to_owned(), Value::Floats(1, vec![own]));
        let mut settings = frame.settings.clone();
        settings.extend([one("u_flat", 1.0), one("u_slice_edge", EDGE_PIXELS)]);
        self.begin_blended();
        self.gl.glBlendFuncSeparate(ONE, ONE_MINUS_SRC_ALPHA, NONE, ONE);
        let done = self.edges(order, &Frame { settings: &settings, ..*frame });
        self.gl.glDepthMask(1);
        self.gl.glDisable(BLEND);
        done
    }

    /// Draw the line where a cut meets the walls, over the picture that has its colours already
    /// (between `Finish::colors` and `Finish::leave`). The settings of the *frame* say what is
    /// cut (u_slice, u_hole). How many parts.
    pub fn draw_cut(&mut self, frame: &Frame) -> Result<usize, String> {
        let order = self.gathered.solid.clone();
        let mut settings = frame.settings.clone();
        settings.extend([
            ("u_flat".to_owned(), Value::Floats(1, vec![1.0])),
            ("u_flat_color".to_owned(), Value::Floats(3, CUT_COLOR.to_vec())),
            ("u_slice_edge".to_owned(), Value::Floats(1, vec![EDGE_PIXELS])),
        ]);
        self.gl.glEnable(DEPTH_TEST);
        self.gl.glDepthFunc(LESS);
        self.gl.glDepthMask(1);
        self.gl.glDisable(BLEND);
        self.edges(&order, &Frame { settings: &settings, ..*frame })
    }

    /// Draw with the edge that the *frame* sets, which no other pass knows of.
    fn edges(&mut self, order: &[usize], frame: &Frame) -> Result<usize, String> {
        let set = Set { pull: Some(EDGES_PULL), ..Set::default() };
        let done = self.draw_with(order, frame, set);
        for program in self.programs.values_mut() {
            self.gl.glUseProgram(program.id);
            program.set_one(&self.gl, "u_slice_edge", &Value::Floats(1, vec![0.0]));
        }
        done
    }

    fn begin_blended(&self) {
        self.gl.glEnable(DEPTH_TEST);
        self.gl.glDepthFunc(LESS);
        self.gl.glDepthMask(0);
        self.gl.glEnable(BLEND);
        // The fourth number stays how much is covered: the finished picture asks for it.
        self.gl.glBlendFuncSeparate(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA);
    }

    fn end_blended(&self) {
        self.gl.glDepthMask(1);
        self.gl.glDisable(BLEND);
    }

    fn draw(&mut self, order: &[usize], frame: &Frame, writes: Writes) -> Result<usize, String> {
        self.draw_with(order, frame, Set { writes, ..Set::default() })
    }

    /// Draw the numbers of the materials in the place of colours, as the settings of the *frame*
    /// have to say (`marks`): each material alone, also those that look the same.
    fn draw_numbers(&mut self, order: &[usize], frame: &Frame) -> Result<usize, String> {
        self.draw_with(order, frame, Set { numbers: true, ..Set::default() })
    }

    fn draw_with(&mut self, order: &[usize], frame: &Frame, mut set: Set) -> Result<usize, String> {
        self.fills();
        Mesh::begin(&self.gl);
        self.gl.glDisable(CULL_FACE);
        self.gl.glDisable(POLYGON_OFFSET_FILL);
        if let Some((slope, units)) = set.pull {
            self.gl.glEnable(POLYGON_OFFSET_FILL);
            self.gl.glPolygonOffset(slope, units);
        }
        if let Some(burnt) = &self.burnt {
            burnt.bind(&self.gl);
        }
        if let Some(own) = self.collapse.as_ref().filter(|_| set.falls.is_some()) {
            own.bind(&self.gl);
        }
        if self.mesh.skinned {
            self.bones.bind(&self.gl);
        }
        if let Some((_, texture)) = fallen(&self.sun, &self.parts, &self.falls) {
            self.gl.glActiveTexture(TEXTURE0 + usual::unit("u_shadow_map").unwrap_or(0));
            self.gl.glBindTexture(TEXTURE_2D, texture);
            if self.stone_text.is_some() {
                self.depths_for_rocks(texture);
            }
        }
        // Without one the black dot of `fills`: the shader asks first whether there is one.
        let some = |own: u32| if own == 0 { self.empty } else { own };
        self.gl.glActiveTexture(TEXTURE0 + usual::unit("u_ssao").unwrap_or(0));
        self.gl.glBindTexture(TEXTURE_2D, some(self.shade));
        self.gl.glActiveTexture(TEXTURE0 + usual::unit("u_sss").unwrap_or(0));
        self.gl.glBindTexture(TEXTURE_2D, some(self.contact.0));
        let unit = usual::unit("u_wall_mirror").unwrap_or(0);
        self.gl.glActiveTexture(TEXTURE0 + unit);
        self.gl.glBindTexture(TEXTURE_2D, some(self.wall_mirror));
        if self.skin_light != 0 {
            let unit = usual::unit("u_skin_light").unwrap_or(0);
            self.gl.glActiveTexture(TEXTURE0 + unit);
            self.gl.glBindTexture(TEXTURE_2D, self.skin_light);
        }
        let picture = set.falls.is_none() && self.shows_only(frame);
        let picture = if picture { self.in_picture.take() } else { None };
        let rounds = std::mem::take(&mut self.rounds);
        let done: Result<(), String> = rounds::all(&rounds).try_for_each(|round| {
            rounds::begin(&self.gl, round, self.cuts);
            let draws = |at: &usize| {
                round.is_none_or(|own| own.draws(&self.blocks[*at].corners))
                    && picture.as_ref().is_none_or(|own| own.shows[*at])
            };
            let shown: Vec<usize> = order.iter().copied().filter(draws).collect();
            let alike = &self.alike;
            let same = if self.table.is_some() { &alike.states } else { &alike.looks };
            let same = |at: usize| match self.blocks[at].material {
                own if set.numbers || !self.verdicts.is_empty() => own,
                own => same[own],
            };
            let half = |a: usize, b: usize| self.half(a) == self.half(b);
            let runs = shown.chunk_by(|&a, &b| same(a) == same(b) && half(a, b));
            let runs: Vec<_> = runs.collect();
            let (mut commands, mut ends) = (Vec::new(), Vec::new());
            if let Some(table) = &self.table {
                (commands, ends) = things!(self).commands(runs.iter().copied(), false);
                table.take(&self.gl, &commands);
            }
            let mut ends = ends.into_iter().scan(0, |begins, end| {
                let own = *begins..end;
                *begins = end;
                Some(own)
            });
            runs.into_iter().try_for_each(|own| {
                self.draw_run(own, ends.next().map(|own| (own, &*commands)), frame, &mut set)
            })
        });
        self.rounds = rounds;
        self.in_picture = picture.or(self.in_picture.take());
        rounds::end(&self.gl);
        done?;
        self.gl.glDisable(POLYGON_OFFSET_FILL);
        self.gl.glActiveTexture(TEXTURE0);
        self.gl.glBindVertexArray(0);
        Ok(order.len())
    }

    /// Learn what the camera of the *frame* shows (`in_picture`), so that the rest need not be
    /// drawn. False: nobody knows where the parts are, or all are to be drawn.
    fn shows_only(&mut self, frame: &Frame) -> bool {
        let matrix = |name: &str| {
            let own = frame.settings.iter().find(|own| own.0 == name)?;
            let Value::Matrices4(own) = &own.1 else { return None };
            let own: [f32; 16] = own.get(..16)?.try_into().ok()?;
            Some(own.map(f64::from))
        };
        // What is being built sinks (as_planned in scene.vert).
        let sinks = frame.settings.iter().any(|own| own.0 == "u_plan" && !own.1.is_nothing());
        // Bones that the card poses are known to nobody here.
        let is_known = self.poses.is_none() && knows(things!(self), &self.rounds, frame);
        let Some((shape, view)) = matrix("u_proj").zip(matrix("u_view")) else { return false };
        if self.draws_beside || sinks || !is_known {
            return false;
        }
        let (into, of) = (times(&shape, &view), self.changes);
        if self.in_picture.as_ref().is_some_and(|own| own.into == into && own.of == of) {
            return true;
        }
        let picture = InPicture::of(&into);
        // Nothing to leave out while the whole object is in the picture. Who has walked away from
        // it since is drawn as well.
        if self.reach.is_whole_in(&picture) {
            return false;
        }
        self.stands();
        let shows = self.blocks.iter().enumerate().map(|(at, block)| {
            // The clouds of the world map stand above their sheet (u_sheet_lift).
            version_of(&self.materials[block.material]) == Version::Planet
                || self.reach.is_in(at, &picture)
        });
        self.in_picture = Some(InView { into, of, shows: shows.collect() });
        true
    }

    /// Learn where all things are, once for each change of the model.
    fn stands(&mut self) {
        if self.stood != Some(self.changes) {
            self.stood = Some(self.changes);
            self.settled += u64::from(self.reach.stand(self.bones.matrices()));
        }
    }

    /// Draw blocks that look the same, or that *range* of the commands that the table has taken.
    fn draw_run(
        &mut self,
        own: &[usize],
        range: Option<(Range<usize>, &[Command])>,
        frame: &Frame,
        set: &mut Set,
    ) -> Result<(), String> {
        let half = self.half(own[0]);
        let gl = &self.gl;
        let material = &self.materials[self.blocks[own[0]].material];
        let version = if set.falls.is_some() { Version::Falls } else { version_of(material) };
        let program = self
            .programs
            .get_mut(&(version, self.mesh.skinned, set.writes))
            .ok_or("a version is missing")?;
        if set.version != Some(version) {
            gl.glUseProgram(program.id);
            program.set(gl, frame.settings);
            match fallen(&self.sun, &self.parts, &self.falls) {
                Some((settings, _)) => program.set(gl, settings),
                None => program.set_one(gl, "u_shadow_radius", &Value::Floats(1, vec![0.0])),
            }
            if self.mesh.skinned {
                program.set_one(gl, "u_bone_count", &Value::Ints(1, vec![self.bones.count]));
            }
            let shaded = i32::from(self.shade != 0);
            program.set_one(gl, "u_shaded", &Value::Ints(1, vec![shaded]));
            program.set_one(gl, "u_sss_shown", &Value::Floats(1, vec![self.contact.1]));
            let scrolled = Value::Floats(1, vec![frame.scrolled as f32]);
            program.set_one(gl, "u_scrolled", &scrolled);
            program.set_one(gl, crate::films::SECONDS, &scrolled);
            let skin = if set.skin { 1 } else { 2 * i32::from(self.skin_light != 0) };
            program.set_one(gl, "u_skin_pass", &Value::Ints(1, vec![skin]));
            if let Some(offset) = set.falls {
                program.set_one(gl, collapse::OFFSET, &Value::Floats(1, vec![offset]));
            }
            set.version = Some(version);
        }
        if set.numbers {
            let number = marks::number(self.blocks[own[0]].material);
            program.set_one(gl, marks::NUMBER, &number);
        }
        if range.is_none() {
            program.set_material(gl, &material.settings, self.alike.model);
        }
        let verdict = self.verdicts.get(self.blocks[own[0]].material).copied().unwrap_or_default();
        program.set_one(gl, "u_verdict", &Value::Ints(1, vec![verdict as i32]));
        program.set_one(gl, "u_half_gone", &Value::Floats(1, vec![half]));
        let shaded = i32::from(self.shade != 0 && material.corner.takes);
        program.set_one(gl, "u_has_ssao", &Value::Ints(1, vec![shaded]));
        // The effects that take no shade of the corners take no mirrored scene either.
        let mirrors = i32::from(self.wall_mirror != 0 && material.corner.takes);
        program.set_one(gl, "u_has_wall_mirror", &Value::Ints(1, vec![mirrors]));
        let share = if material.corner.takes_contact { self.contact.1 } else { 0.0 };
        program.set_one(gl, "u_sss_factor", &Value::Floats(1, vec![share]));
        // Whole textures drop out, so that a long run keeps its precision.
        let scrolled = (material.scroll * frame.scrolled) % 1.0;
        program.set_one(gl, "u_uv_scroll", &Value::Floats(1, vec![scrolled as f32]));
        for &(unit, texture) in material.textures.iter().filter(|_| range.is_none()) {
            if set.textures.insert(unit, texture) != Some(texture) {
                gl.glActiveTexture(TEXTURE0 + unit);
                gl.glBindTexture(TEXTURE_2D, texture);
            }
        }
        program.set(gl, &material.apart);
        for &(unit, texture) in &material.apart_textures {
            set.textures.insert(unit, texture);
            gl.glActiveTexture(TEXTURE0 + unit);
            gl.glBindTexture(TEXTURE_2D, texture);
        }
        let bends = match set.writes {
            _ if set.falls.is_some() => 0,
            Writes::Light if material.bends_light() => 1,
            Writes::Normals | Writes::NormalsMoving if material.bends_light() => 2,
            _ => 0,
        };
        program.set_one(gl, "u_bends_light", &Value::Ints(1, vec![bends]));
        let bends = bends == 1;
        let decal = material.kind == Kind::Decal;
        // By metres a picture on the ground would cover the feet of what is drawn already.
        let fits = self.by_metres && (self.ground_first || material.turn > Turn::OverStreets);
        let nearer = if fits && !set.earth { material.nearer } else { [0.0; 3] };
        program.set_one(gl, "u_lays_ground", &Value::Ints(1, vec![set.earth.into()]));
        program.set_one(gl, "u_nearer", &Value::Floats(3, nearer.to_vec()));
        let decal = decal && nearer[0] == 0.0 && !set.earth;
        // The walls with rooms behind them are seen from outside alone, what flies off them from both sides.
        let hides =
            set.falls.map_or(material.hides_back_faces && !self.shows_inside, |own| own < 0.0);
        if hides {
            gl.glEnable(CULL_FACE);
        }
        if decal {
            gl.glEnable(POLYGON_OFFSET_FILL);
            gl.glPolygonOffset(DECAL_PULL.0, DECAL_PULL.1);
        }
        if bends {
            gl.glBlendFuncSeparate(DST_COLOR, NONE, NONE, ONE);
        }
        match (range, &self.table) {
            (Some((range, commands)), Some(table)) => {
                table.draw(gl, &self.mesh, commands, range, &mut set.array);
            }
            _ => self.mesh.draw(gl, own.iter().map(|&at| &self.blocks[at]), &mut set.array),
        }
        if decal {
            gl.glDisable(POLYGON_OFFSET_FILL);
        }
        if bends {
            let (from, rest) = (SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
            gl.glBlendFuncSeparate(from, rest, ONE, rest); // `begin_blended`
        }
        if hides {
            gl.glDisable(CULL_FACE);
        }
        // The next one says nothing of what only this one has.
        for (name, value) in &material.apart {
            if let Value::Ints(parts, own) = value {
                program.set_one(gl, name, &Value::Ints(*parts, vec![0; own.len()]));
            }
        }
        Ok(())
    }

    /// The sun's map again, as plain depths: linear, clamped to the edge (cLinearClampSampler).
    fn depths_for_rocks(&mut self, texture: u32) {
        let (gl, unit) = (&self.gl, usual::unit("u_stone_sun_map").unwrap_or(0));
        if self.plain == 0 {
            gl.makes_sampler(&mut self.plain);
            let ways = [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER].map(|own| (own, LINEAR));
            let ends = [WRAP_S, WRAP_T].map(|own| (own, CLAMP_TO_EDGE));
            for (what, value) in ways.into_iter().chain(ends).chain([(COMPARE_MODE, 0)]) {
                gl.glSamplerParameteri(self.plain, what, value);
            }
        }
        gl.glBindSampler(unit, self.plain); // nothing else is in this unit
        gl.glActiveTexture(TEXTURE0 + unit);
        gl.glBindTexture(TEXTURE_2D, texture);
    }

    /// Put a black dot into the units of pictures that only some materials have. It is the viewer's
    /// own and never seen: a material without such a picture does not read it. The games have a
    /// shader without it then; here the driver warns of a unit with nothing in it.
    fn fills(&mut self) {
        const SOME: [&str; 5] =
            ["u_alpha_fade", "u_height_fade", "u_cutout_mask", "u_window_wall", "u_window_mask"];
        let gl = &self.gl;
        for unit in SOME.into_iter().filter_map(usual::unit) {
            gl.glActiveTexture(TEXTURE0 + unit);
            if self.empty == 0 {
                gl.makes_texture(&mut self.empty);
                gl.glBindTexture(TEXTURE_2D, self.empty);
                let form = (RGBA, UNSIGNED_BYTE);
                gl.takes_flat(TEXTURE_2D, 0, RGBA8, [1; 2], form, &[0_u8; 4]);
                for way in [TEXTURE_MIN_FILTER, TEXTURE_MAG_FILTER] {
                    gl.glTexParameteri(TEXTURE_2D, way, NEAREST);
                }
            }
            gl.glBindTexture(TEXTURE_2D, self.empty);
        }
    }

    /// Give back what is on the card.
    pub fn forget(&mut self) {
        self.gl.deletes_sampler(self.plain);
        self.plain = 0;
        self.gl.deletes_texture(self.empty);
        self.empty = 0;
        self.no_programs();
        self.table.take().into_iter().for_each(|mut own| own.forget(&self.gl));
        self.parts.take().into_iter().for_each(|mut own| own.forget(&self.gl));
        self.sun_sort.take().into_iter().for_each(|mut own| own.forget(&self.gl));
        self.collapse.take().into_iter().for_each(|own| own.forget(&self.gl));
        self.no_corners();
        self.has_skin(None);
        self.gl.deletes_buffer(self.found);
        self.found = 0;
        self.sun.forget(&self.gl);
        self.mesh.forget(&self.gl);
        self.bones.forget(&self.gl);
        self.poses.take().into_iter().for_each(|mut own| own.forget(&self.gl));
        self.blocks.clear();
        self.casters.clear();
        self.lamp_casters.clear();
        self.gathered = Gathered::default();
    }
}

/// What `Renderer::draw_blended` needs so that water mirrors the scene.
pub struct Reflects<'a> {
    pub mirror: &'a mut Mirror,
    /// The projection and the view.
    pub camera: [&'a Matrix; 2],
    /// The projection without the shift of a picture that is smoothed over time.
    pub straight: &'a Matrix,
    /// The copies of the light and the depth of the scene, once *before_water* has made them.
    pub copied: &'a Cell<Option<[u32; 2]>>,
}

/// The same for the *simpler* meshes of a model with that *many* blocks.
fn fits_too(simpler: &Simpler, corners: &Corners, many: usize) -> bool {
    let count = simpler.numbers.len() / corners.each();
    let mut more = corners.more.iter().zip(&simpler.more);
    let all = simpler.first_like.len() as u32;
    simpler.levels.is_empty()
        || simpler.more.len() == corners.more.len()
            && more.all(|(of, own)| own.len() == count * of.each())
            && simpler.first_like.iter().all(|&own| (own as usize) < count)
            && simpler.levels.iter().all(|(block, own)| {
                *block < many && own.iter().all(|own| own.start <= own.end && own.end <= all)
            })
}

/// Whether nothing would be read past an end: the driver does not look.
fn fits(corners: &Corners, blocks: &[Block], materials: &[Material]) -> Result<(), String> {
    let count = corners.numbers.len() / corners.each();
    let whole = corners.numbers.len().is_multiple_of(corners.each())
        && corners.more.iter().all(|stream| stream.numbers.len() == count * stream.each());
    let named = corners.first_like.iter().all(|&number| (number as usize) < count);
    let inside = |part: &std::ops::Range<u32>, length: usize| {
        part.start <= part.end && part.end as usize <= length
    };
    let placed = blocks.iter().all(|block| {
        block.material < materials.len()
            && inside(&block.corners, corners.first_like.len())
            && block.copies.as_ref().is_none_or(|copies| inside(copies, corners.copies.len()))
    });
    if whole && named && placed {
        Ok(())
    } else {
        Err("the parts of the model do not fit together".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_solid_models_of_the_first_depth_are_drawn_once() {
        let mut own = Material::default();
        assert!(!is_laid_once(&own)); // a fish: its file keeps it out
        own.corner.fills = true;
        assert!(is_laid_once(&own));
        own.corner.limit = Some(0.5); // a prop with its own limit
        assert!(!is_laid_once(&own));
        own.corner.limit = None;
        own.alpha = Alpha::Mask;
        assert!(!is_laid_once(&own));
    }
    use crate::scene::Stream;

    /// A place that nobody filled ends the whole program, like the movement, and with it what smooths the edges.
    #[test]
    fn no_shader_of_the_scene_keeps_a_place_for_numbers() {
        use Version::{Burnt, Falls, Film, Ground, Planet, Stone, Surface, Water};
        use Writes::{Depth, Faces, Light, Movement, Normals, NormalsMoving};
        for version in [Surface, Ground, Water, Stone, Film, Planet, Burnt, Falls] {
            for writes in [Light, Normals, Depth, Movement, NormalsMoving, Faces] {
                for skinned in [false, true] {
                    let own = Own::default();
                    for text in scene_texts(None, version, skinned, writes, own) {
                        let left = text.lines().find(|own| own.trim_start().starts_with('@'));
                        assert_eq!(left, None, "{writes:?} {skinned}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_model_that_reads_past_an_end_is_refused() {
        let numbers = [0.0; 24];
        let good = Corners { numbers: &numbers, first_like: &[0, 1, 2], ..Corners::default() };
        let block = |corners, copies| Block { material: 0, corners, copies, middle: [0.0; 3] };
        let materials = [Material::default()];
        assert!(fits(&good, &[block(0..3, None)], &materials).is_ok());
        assert!(fits(&good, &[block(0..4, None)], &materials).is_err());
        assert!(fits(&good, &[block(0..3, Some(0..1))], &materials).is_err());
        assert!(fits(&good, &[block(0..3, None)], &[]).is_err());
        assert!(fits(&Corners { first_like: &[3], ..good }, &[], &materials).is_err());
        assert!(fits(&Corners { skinned: true, ..good }, &[], &materials).is_err());
        let short = [Stream { numbers: &numbers[..5], attributes: &[(9, 2)] }];
        assert!(fits(&Corners { more: &short, ..good }, &[], &materials).is_err());
    }
}
