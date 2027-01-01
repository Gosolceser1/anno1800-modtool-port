//! A model as the renderer takes it.
use std::ops::Range;

pub use anno_files::material::Turn;

/// Which shader of the games draws a material (gl_viewer.shader_kind).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    #[default]
    Model,
    Water,
    Glass,
    Decal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alpha {
    #[default]
    Opaque,
    Mask,
    Blend,
}

/// What a setting of a shader is set to: so many numbers for each of its elements.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Ints(u8, Vec<i32>),   // 1 to 3
    Floats(u8, Vec<f32>), // 1 to 4
    Uints4(Vec<u32>),
    Matrices3(Vec<f32>),
    Matrices4(Vec<f32>),
}

impl Value {
    /// Whether all its numbers are 0.
    pub fn is_nothing(&self) -> bool {
        match self {
            Self::Ints(_, own) => own.iter().all(|&own| own == 0),
            Self::Uints4(own) => own.iter().all(|&own| own == 0),
            Self::Floats(_, own) | Self::Matrices3(own) | Self::Matrices4(own) => {
                own.iter().all(|&own| own == 0.0)
            }
        }
    }
}

pub type Settings = Vec<(String, Value)>;

/// How a material casts shadows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caster {
    /// Into the map of the sun, and into those of the lamps.
    pub casts: bool,
    pub casts_lamps: bool,
    /// How far its grazing faces are pushed along the light.
    pub push: f32,
    /// Where the alpha of its texture is below that, it has a hole; 0: nowhere.
    pub limit: f32,
    pub lamp_limit: f32,
    /// The same in the other passes that write only depth, if its alpha is `Mask`.
    pub depth_limit: f32,
    /// Its faces that look away from the sun cast none.
    pub front_only: bool,
}

impl Caster {
    /// Whether one of its shadows can have holes.
    pub fn has_holes(&self) -> bool {
        self.limit > 0.0 || self.lamp_limit > 0.0
    }
}

impl Default for Caster {
    fn default() -> Self {
        Self {
            casts: true,
            casts_lamps: true,
            push: 0.0,
            limit: 0.0,
            lamp_limit: 0.0,
            depth_limit: 0.5,
            front_only: false,
        }
    }
}

/// How a material takes part in the shade in corners (`corner_shade`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corner {
    /// It is in the depth and the normals that the shade is made of.
    pub fills: bool,
    /// Its normals are laid over those of the others (decals of Anno 117).
    pub blends: bool,
    /// Its light takes the shade.
    pub takes: bool,
    /// And the contact shadows of Anno 117.
    pub takes_contact: bool,
    /// It lies where the game has its terrain, and stands in for its depth.
    pub is_ground: bool,
    /// Its alpha limit there; None: the usual one.
    pub limit: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Material {
    pub kind: Kind,
    pub alpha: Alpha,
    pub has_splat: bool,
    /// Its picture changes over time.
    pub is_film: bool,
    /// It is the sea of Anno 1800's world map, or the clouds over it (`planet`).
    pub is_planet: bool,
    /// It is drawn over all that is there, whatever stands before it.
    pub over_all: bool,
    pub stone: bool,
    /// Damage burns holes into it (`burnt`).
    pub is_burnt: bool,
    pub hides_back_faces: bool,
    /// It writes its depth also when what is behind it shows.
    pub mixed_depth: bool,
    /// Where it lets something through: when it is drawn among the others that do.
    pub turn: Turn,
    /// How far its game pulls it toward the camera (`anno_files::nearer`): metres; by how much the camera looks down, at
    /// least this, 0: that does not count; at most this share of the way, 0: as it is. All 0: `renderer::DECAL_PULL`.
    pub nearer: [f32; 3],
    /// How many textures' widths it moves in a second; 0: it stands.
    pub scroll: f64,
    /// What differs from `usual`.
    pub settings: Settings,
    pub caster: Caster,
    pub corner: Corner,
    /// The unit (`usual::unit`) and the OpenGL texture in it.
    pub textures: Vec<(u32, u32)>,
    /// What only its own version of the shader asks for, with the textures of that: water. It is
    /// not in the table, so that the other shaders stay the same for all models.
    pub apart: Settings,
    pub apart_textures: Vec<(u32, u32)>,
}

/// How much of the whole object is not seen: because it is mixed, by holes.
pub const THIN: &str = "u_thin";

impl Material {
    /// Whether what is behind it shows: those are drawn last, the far ones first.
    pub fn blends(&self) -> bool {
        self.shows_behind() || self.thins(0)
    }

    /// The same for its material alone, whatever its object does.
    pub fn shows_behind(&self) -> bool {
        self.alpha == Alpha::Blend || self.kind != Kind::Model
    }

    /// Whether it asks how deep what lies behind it is.
    pub fn asks_depth(&self) -> bool {
        self.kind == Kind::Water || self.is_planet
    }

    /// Whether it paints no colour, only bends the light on what lies below it: some decals of Anno 117.
    pub fn bends_light(&self) -> bool {
        self.settings.iter().any(|(own, value)| {
            own == "u_leaves_below" && matches!(value, Value::Floats(_, own) if own.get(1).is_some_and(|&own| own > 0.0))
        })
    }

    /// Whether only a part of its object is seen (`THIN`); 0: mixed, 1: with holes.
    pub fn thins(&self, way: usize) -> bool {
        self.settings.iter().any(|(own, value)| {
            own == THIN && matches!(value, Value::Floats(_, own) if own.get(way).is_some_and(|&own| own > 0.0))
        })
    }

    /// Whether its corners go with the wind or by themselves.
    pub fn sways(&self) -> bool {
        let on = |own: &(String, Value)| {
            ["u_wind_on", "u_ripple_on", "u_pieces_on"].contains(&own.0.as_str())
                && matches!(&own.1, Value::Ints(_, own) if own.iter().any(|&own| own != 0))
        };
        self.settings.iter().any(on)
    }

    /// To compare: it casts as this program did before it went by the rules of the games.
    pub fn casts_by_alpha(&mut self) {
        let own = &mut self.caster;
        let limit = if self.alpha == Alpha::Mask { own.depth_limit } else { 0.0 };
        (own.limit, own.lamp_limit) = (limit, limit);
        own.casts = self.alpha != Alpha::Blend && self.kind == Kind::Model;
        own.casts_lamps = own.casts;
    }

    /// Whether its shadow has no holes and does not move for itself.
    pub fn is_wall(&self) -> bool {
        let on = |name: &str| {
            self.settings.iter().any(|(own, value)| {
                own == name
                    && !matches!(value, Value::Ints(_, own) if own.iter().all(|&at| at == 0))
            })
        };
        self.alpha != Alpha::Mask
            && !self.is_burnt
            && !self.caster.has_holes()
            && !self.thins(0)
            && !self.thins(1)
            && !on("u_ripple_on")
            && !on("u_pieces_on")
    }
}

/// The corners of one material.
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub material: usize,
    pub corners: Range<u32>,
    /// Its copies in `Corners::copies`; None: it is there once and has no numbers of its own.
    pub copies: Option<Range<u32>>,
    pub middle: [f64; 3],
}

/// The numbers of the corners.
#[derive(Clone, Copy, Debug, Default)]
pub struct Corners<'a> {
    /// Whether they hang on bones.
    pub skinned: bool,
    /// Place, texture place and normal of each: 8 together; with bones four joints and their
    /// weights too: 16.
    pub numbers: &'a [f32],
    /// For every corner of every triangle the number of the one that it is like.
    pub first_like: &'a [u32],
    pub more: &'a [Stream<'a>],
    /// Four numbers of each copy of a block: joint shift, share of the ground, piece, place.
    pub copies: &'a [[f32; 4]],
}

impl Corners<'_> {
    /// How many numbers of a corner are together.
    pub const fn each(&self) -> usize {
        if self.skinned { 16 } else { 8 }
    }
}

/// A block, and of each simpler level its corners in `Simpler::first_like`.
pub type Level = (usize, [Range<u32>; 4]);

/// Simpler meshes of some blocks, of which each picture can take one (`Renderer::takes`).
#[derive(Clone, Debug, Default)]
pub struct Simpler {
    /// As those of `Corners`, for corners of their own.
    pub numbers: Vec<f32>,
    /// Those of each of `Corners::more`.
    pub more: Vec<Vec<f32>>,
    /// The corners of the triangles, counted from the first in *numbers*.
    pub first_like: Vec<u32>,
    pub levels: Vec<Level>,
}

/// Further numbers of every corner: share of the ground, wind of a plant, more bones.
#[derive(Clone, Copy, Debug)]
pub struct Stream<'a> {
    pub numbers: &'a [f32],
    /// The attributes in the shader and how many numbers each has, one after the other.
    pub attributes: &'a [(u32, u8)],
}

impl Stream<'_> {
    pub fn each(&self) -> usize {
        self.attributes.iter().map(|&(_number, parts)| usize::from(parts)).sum()
    }
}
