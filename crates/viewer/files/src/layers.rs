//! What lies in or over the surface of a material: height map, further textures, water, ripples, rooms behind windows.
//!
//! Each is None where the material does not ask for it, and also where a value of it is neither in its file nor in the
//! shipped shaders. A plain default picture of the shaders (default_...) counts as none.
use crate::cycles::Cycle;
use crate::game::Which;
use crate::material::Material;
use crate::planet_clouds::{self, CloudSheet};
use crate::planet_water::{self, PlanetWater};
use crate::shaders::Shaders;
use crate::templates::Fields;

/// A file of the game by the field that names it.
pub(crate) type Shipped<'a> = &'a mut dyn FnMut(&str) -> Option<String>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layers {
    /// cHeightMap, where HEIGHT_MAP_ENABLED is on: relief, fade and second textures use it.
    pub height: Option<String>,
    pub relief: Option<Relief>,
    pub fade: Option<Fade>,
    pub splat: Option<Splat>,
    pub second: Option<Second>,
    /// By how many of its widths the texture moves in a second while a sequence runs (cTexScrollSpeed).
    pub scroll: Option<f64>,
    pub ripples: Option<Ripples>,
    pub water: Option<Box<Water>>,
    /// The sea of the world map of Anno 1800.
    pub planet: Option<Box<PlanetWater>>,
    /// The sheet of clouds over the same map.
    pub clouds: Option<Box<CloudSheet>>,
    pub cycle: Option<Box<Cycle>>,
    pub room: Option<Room>,
    pub pieces: Option<Pieces>,
    /// Anno 117: its textures run on over the ground, whatever places its corners have.
    pub world_tiling: Option<WorldTiling>,
    /// Anno 117: where a picture on the ground ends (decal_pbr.fx).
    pub edge: Option<Edge>,
}

/// GetWorldSpaceTilingTexCoord of functions_pbr.fxh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldTiling {
    /// Along the diagonals of the grid (XZtoAQ).
    pub is_diagonal: bool,
    /// How many units one picture covers.
    pub scale: f64,
}

/// How a picture on the ground fades beyond the whole fields that it covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub way: EdgeWay,
    /// Its half width and depth, and whether it lies across the grid. Whoever places it says so; without it nothing
    /// fades.
    pub stands: Option<([f64; 2], bool)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeWay {
    /// cExperimentalEnableAlphaBasedFade: how far beyond the fields it ends, and how long it fades before that.
    Soft { border: f64, fade: f64 },
    /// cEnableBorderFadeout: over that length; with a height map its low places go first, by threshold and falloff.
    Border { fade: f64, heights: Option<[f64; 2]> },
}

impl Edge {
    fn has_heights(&self) -> bool {
        matches!(self.way, EdgeWay::Border { heights: Some(_), .. })
    }
}

impl Layers {
    /// Whether anything of it looks at the height map.
    pub fn needs_height(&self) -> bool {
        self.relief.is_some()
            || self.second.is_some()
            || self.fade.is_some()
            || self.edge.is_some_and(|own| own.has_heights())
    }

    /// All pictures of them, but for water.
    pub fn pictures(&self) -> impl Iterator<Item = &String> {
        let needs_height = self.needs_height();
        let height = self.height.iter().filter(move |_| needs_height);
        let second = self.second.iter().flat_map(|own| [&own.diffuse, &own.normal]).flatten();
        let layers = self.splat.iter().flat_map(|own| own.layers.iter().flatten());
        let layers = layers.flat_map(|own| std::iter::once(&own.diffuse).chain(&own.normal));
        let fade = self.fade.iter().map(|own| &own.alpha);
        let ripples = self.ripples.iter().filter_map(|own| own.texture.as_ref());
        let cycle = self
            .cycle
            .iter()
            .flat_map(|own| own.colors.iter().chain(own.glow.iter().map(|own| &own.0)));
        height
            .chain(second)
            .chain(cycle)
            .chain(self.planet.iter().flat_map(|own| own.pictures()))
            .chain(self.clouds.iter().map(|own| &own.heights))
            .chain(fade)
            .chain(ripples)
            .chain(self.splat.iter().map(|own| &own.map))
            .chain(layers)
    }
}

/// Parallax mapping (functions_parallax.fxh).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Relief {
    pub scale: f64,
    /// The width of the surface by its depth: only a decal has another than 1, and whoever places it says so.
    pub aspect: f64,
    pub has_own_shadow: bool,
}

/// Edges that fade by a texture of their own (functions_pbr.fxh, ALPHA_TEXTURE_ENABLED).
#[derive(Clone, Debug, PartialEq)]
pub struct Fade {
    /// Its green is the alpha.
    pub alpha: String,
    /// The height map between these two decides where it fades; None: evenly.
    pub heights: Option<[f64; 2]>,
}

/// Up to four tiled textures, mixed by the channels of a map (model_common.fxh GetSplatMapShading).
#[derive(Clone, Debug, PartialEq)]
pub struct Splat {
    pub map: String,
    /// One for each channel of the map; None takes no share.
    pub layers: [Option<SplatLayer>; 4],
    pub is_tiled_in_world: bool,
    /// Anno 117 (SPLAT_SCALE_INVARIANT): on something larger the tiles stay as large as they are; there are more.
    pub keeps_size: bool,
    /// The diffuse and the normal texture of the model stay below.
    pub mixes_albedo: bool,
    pub mixes_normal: bool,
}

impl Splat {
    /// The same on something that is so much larger along its axes (model_common.fxh:1269 to 1290 of Anno 117: the
    /// mean of the three). None: that changes nothing.
    fn sized(&self, scale: [f64; 3]) -> Option<Self> {
        let mean = scale.map(f64::abs).iter().sum::<f64>() / 3.0;
        if !self.keeps_size || mean == 1.0 {
            return None;
        }
        let mut own = self.clone();
        own.layers.iter_mut().flatten().for_each(|layer| layer.tiling *= mean);
        Some(own)
    }
}

/// These materials on something that is so much larger along its axes. None: they are the same there.
pub(crate) fn sized(all: &[Material], scale: [f64; 3]) -> Option<Vec<Material>> {
    let of = |own: &Material| own.layers.splat.as_ref()?.sized(scale);
    if all.iter().all(|own| of(own).is_none()) {
        return None;
    }
    let mut found = all.to_vec();
    for own in &mut found {
        if let Some(splat) = of(own) {
            own.layers.splat = Some(splat);
        }
    }
    Some(found)
}

#[derive(Clone, Debug, PartialEq)]
pub struct SplatLayer {
    pub diffuse: String,
    pub normal: Option<String>,
    pub tiling: f64,
}

/// A second set of textures, mixed in by the vertex colours (MATERIAL_BLEND_ENABLED).
#[derive(Clone, Debug, PartialEq)]
pub struct Second {
    pub diffuse: Option<String>,
    /// Where MATERIAL_BLEND_NORMAL_MAP_ENABLED is on.
    pub normal: Option<String>,
    pub modifier: f64,
}

/// Small waves that the wind draws through the normals.
#[derive(Clone, Debug, PartialEq)]
pub struct Ripples {
    pub texture: Option<String>,
    pub tiling: f64,
    pub speed: f64,
    pub normal_intensity: f64,
    pub kind: RippleKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RippleKind {
    /// cloth.fx: the picture is taken twice, moved by the speed times these two.
    Cloth { scroll: [f64; 2] },
    /// The mesh moves too. *by_color*: the vertex colours say how much.
    Model { mesh_intensity: f64, by_color: bool },
}

/// model_water.fx. A number is None where the game's own shader does not have it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Water {
    pub flow_normal_intensity: Option<f64>,
    pub tex_scale: Option<f64>,
    pub distortion: Option<f64>,
    pub depth_fade: Option<f64>,
    /// Anno 1800.
    pub depth: Option<f64>,
    /// Anno 1800.
    pub base_reflectivity: Option<f64>,
    pub foam: Option<f64>,
    pub has_foam_by_color: bool,
    /// Anno 117.
    pub absorption: Option<f64>,
    /// Anno 117.
    pub scattering: Option<f64>,
    pub flow_speed: Option<f64>,
    /// None: it flows everywhere the same way.
    pub flow: Option<String>,
    /// The small waves of the game in place of the normal texture, with their scale.
    pub small_waves: Option<f64>,
    pub has_diffuse: bool,
    /// The alpha of the diffuse texture shows its solid parts. Always so in Anno 1800.
    pub is_solid_by_alpha: bool,
    /// Anno 117.
    pub solid_alpha: Option<f64>,
    /// Anno 117: the diffuse texture is a film.
    pub film: Option<Film>,
    /// Algae or dirt on the water, and their normals.
    pub detail: Option<[Option<String>; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Film {
    pub columns: f64,
    pub rows: f64,
    pub frames: f64,
    /// Seconds for one of them.
    pub frame_duration: f64,
    pub tiling: [f64; 2],
}

/// Anno 117: a wall behind the windows that the night glow map shows (functions_pbr.fxh ApplyWindowInterior). The wall
/// itself is `Shaders::rooms`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub distance: f64,
    pub scale: f64,
    pub offset: [f64; 2],
}

/// What all rooms share.
#[derive(Clone, Debug, PartialEq)]
pub struct Rooms {
    /// The picture that the exe binds as cWindowInteriorTex.
    pub wall: String,
    /// The blurred level of the window map, what the lit spot is multiplied by, the wall beside it, and the light added
    /// when one looks steeply down.
    pub mip: f64,
    pub boost: f64,
    pub darkest: f64,
    pub top_down: f64,
}

/// Anno 117: broken pieces that fly apart (functions_vat2.fxh, the rigid kind). A row of the pictures is a key frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Pieces {
    pub position: String,
    pub rotation: String,
    pub positions: [f64; 2],
    pub pivots: [f64; 2],
    pub frames: f64,
    pub speed: f64,
    pub axis: u8,
    pub is_z_flipped: bool,
    pub is_v_flipped: bool,
    pub is_looped: bool,
    pub is_smooth: bool,
}

const SPLATS: [[&str; 4]; 4] = [
    ["splat_red_enabled", "cmodelsplatdifftexr", "cmodelsplatnormaltexr", "csplattiling.x"],
    ["splat_green_enabled", "cmodelsplatdifftexg", "cmodelsplatnormaltexg", "csplattiling.y"],
    ["splat_blue_enabled", "cmodelsplatdifftexb", "cmodelsplatnormaltexb", "csplattiling.z"],
    ["splat_alpha_enabled", "cmodelsplatdifftexa", "cmodelsplatnormaltexa", "csplattiling.w"],
];

/// Kinds of moving pieces that no shipped material has and that `Pieces` cannot tell.
const OTHER_PIECES: [&str; 4] = [
    "vtx_anim_double_tex",
    "vtx_anim_pad_pow_2",
    "vtx_anim_skip_first_frame",
    "vtx_anim_random_animation_offset",
];

impl Layers {
    pub(crate) fn of(
        fields: &Fields,
        effect: &str,
        which: Which,
        shaders: &Shaders,
        shipped: Shipped,
    ) -> Self {
        let is_drawn_by = |name: &str| effect.rsplit('/').next() == Some(name);
        let is_asked = fields.is_on("height_map_enabled");
        let height = is_asked.then(|| shipped("cheightmap")).flatten();
        // Both games calculate with a map that is not there as well, Anno 1800 with one that is named (`zeros`).
        let is_named = fields.counts("cheightmap") && !fields.node.value("cheightmap").is_empty();
        let has_height = height.is_some() || (is_asked && (which == Which::Anno117 || is_named));
        Self {
            relief: has_height.then(|| relief(fields)).flatten(),
            fade: fade(fields, has_height, shipped),
            splat: splat(fields, shipped),
            second: second(fields, shipped),
            scroll: fields.number("ctexscrollspeed").filter(|&speed| speed != 0.0),
            ripples: cloth_ripples(fields, shaders, shipped).or_else(|| ripples(fields, shipped)),
            water: is_drawn_by("model_water.fx").then(|| Box::new(Water::of(fields, shipped))),
            planet: shaders
                .planet
                .as_ref()
                .filter(|_| is_drawn_by(planet_water::EFFECT))
                .and_then(|written| {
                    PlanetWater::of(fields, written, |own| shaders.linear(own), shipped)
                })
                .map(Box::new),
            clouds: shaders
                .clouds
                .as_ref()
                .filter(|_| is_drawn_by(planet_clouds::EFFECT))
                .and_then(|written| {
                    CloudSheet::of(fields, written, |own| shaders.linear(own), shipped)
                })
                .map(Box::new),
            cycle: is_drawn_by("model_frame_cycle.fx")
                .then(|| Cycle::of(fields, which, shaders.alpha_limit, shipped))
                .flatten()
                .map(Box::new),
            room: room(fields).filter(|_| shaders.traits(effect).has_rooms),
            pieces: if is_drawn_by("model_vat2.fx") { pieces(fields, shipped) } else { None },
            world_tiling: world_tiling(fields).filter(|_| shaders.is_tiled(effect)),
            edge: edge(fields, has_height).filter(|_| is_drawn_by("decal_pbr.fx")),
            height,
        }
    }
}

/// No file of Anno 1800 has these tags, nor have its shaders. Of Anno 117 four effects know them (`Shaders::is_tiled`).
fn world_tiling(fields: &Fields) -> Option<WorldTiling> {
    let scale = fields.number("cworldspacetilingscale").filter(|&scale| scale > 0.0)?;
    let is_diagonal = fields.is_on("cenableaqtiling");
    fields.is_on("cenableworldspacetiling").then_some(WorldTiling { is_diagonal, scale })
}

/// The first of the two ways has the say where both are on, as in DecalShading.
fn edge(fields: &Fields, has_height: bool) -> Option<Edge> {
    let number = |name| fields.number(name);
    let way = if fields.is_on("cexperimentalenablealphabasedfade") {
        let border = number("cexperimentalalphafadeoutborderdistance")?;
        EdgeWay::Soft { border, fade: number("cexperimentalalphafadeoutfadedistance")? }
    } else if fields.is_on("cenableborderfadeout") {
        let heights = if has_height {
            Some([number("cheightmapfadeoutthreshold")?, number("cheightmapfadeoutfalloff")?])
        } else {
            None
        };
        EdgeWay::Border { fade: number("cfadeoutdiastance")?, heights }
    } else {
        return None;
    };
    Some(Edge { way, stands: None })
}

fn relief(fields: &Fields) -> Option<Relief> {
    let scale = fields.number("cparallaxscale").filter(|&scale| scale > 0.0)?;
    let has_own_shadow = fields.is_on("self_shadowing_enabled");
    fields.is_on("parallax_mapping_enabled").then_some(Relief {
        aspect: 1.0,
        scale,
        has_own_shadow,
    })
}

fn fade(fields: &Fields, has_height: bool, shipped: Shipped) -> Option<Fade> {
    if !fields.is_on("alpha_texture_enabled") {
        return None;
    }
    let heights = if has_height && fields.is_on("heightmap_based_alpha_blending") {
        Some([fields.number("cheightmaplowestpoint")?, fields.number("cheightmaphighestpoint")?])
    } else {
        None
    };
    Some(Fade { alpha: shipped("calphatex")?, heights })
}

fn splat(fields: &Fields, shipped: Shipped) -> Option<Splat> {
    if !fields.is_on("splat_map_enabled") {
        return None;
    }
    let map = shipped("cmodelsplatmap")?;
    let layers = SPLATS.map(|[switch, diffuse, normal, tiling]| {
        let tiling = fields.number(tiling).filter(|_| fields.is_on(switch))?;
        Some(SplatLayer { diffuse: shipped(diffuse)?, normal: shipped(normal), tiling })
    });
    layers.iter().any(Option::is_some).then(|| Splat {
        map,
        layers,
        is_tiled_in_world: fields.is_on("csplatworldtiling"),
        keeps_size: fields.is_on("splat_scale_invariant"),
        mixes_albedo: fields.is_on("csplatmixalbedo"),
        mixes_normal: fields.is_on("csplatmixnormal"),
    })
}

fn second(fields: &Fields, shipped: Shipped) -> Option<Second> {
    if !fields.is_on("material_blend_enabled") {
        return None;
    }
    let modifier = fields.number("cmaterialblendmodifier")?;
    let normal = fields
        .is_on("material_blend_normal_map_enabled")
        .then(|| shipped("c2ndmodelnormaltex"))
        .flatten();
    Some(Second { diffuse: shipped("c2ndmodeldifftex"), normal, modifier })
}

fn cloth_ripples(fields: &Fields, shaders: &Shaders, shipped: Shipped) -> Option<Ripples> {
    if !fields.is_on("ripples_enabled") {
        return None;
    }
    Some(Ripples {
        texture: shipped("cclothrippletex"),
        tiling: fields.number("crippletiling")?,
        speed: fields.number("cripplespeed")?,
        normal_intensity: fields.number("cripplenormalintensity")?,
        kind: RippleKind::Cloth { scroll: shaders.ripple_scroll? },
    })
}

fn ripples(fields: &Fields, shipped: Shipped) -> Option<Ripples> {
    if !fields.is_on("wind_ripples_enabled") {
        return None;
    }
    Some(Ripples {
        texture: shipped("cwindrippletex"),
        tiling: fields.number("cwindrippletiling")?,
        speed: fields.number("cwindripplespeed")?,
        normal_intensity: fields.number("cwindripplenormalintensity")?,
        kind: RippleKind::Model {
            mesh_intensity: fields.number("cwindripplemeshintensity")?,
            by_color: fields.is_on("vertex_color_wind_ripples_enabled"),
        },
    })
}

impl Water {
    fn of(fields: &Fields, shipped: Shipped) -> Self {
        let number = |name| fields.number(name);
        let is_on = |name| fields.is_on(name);
        let film = is_on("flipbook_enabled").then(|| Film::of(fields)).flatten();
        // model_water.fx: a film turns the flow map off.
        let has_flow = is_on("flow_map_enabled") && film.is_none();
        Self {
            flow_normal_intensity: number("cflownormalintensity"),
            tex_scale: number("cwatertexscale"),
            distortion: number("cwaterdistortion"),
            depth_fade: number("cwaterdepthfade"),
            depth: number("cwaterdepth"),
            base_reflectivity: number("cbasereflectivity"),
            foam: number("cwaterfoam"),
            has_foam_by_color: is_on("vertex_color_foam"),
            absorption: number("cabsorption"),
            scattering: number("cscattering"),
            flow_speed: number("cflowspeed"),
            flow: has_flow.then(|| shipped("cwaterflowtex")).flatten(),
            small_waves: number("csmallwavetexscale").filter(|_| is_on("use_small_wave_texture")),
            has_diffuse: is_on("diffuse_enabled"),
            is_solid_by_alpha: fields.value("calphablendsopaque") != "0",
            solid_alpha: number("copaquealpha"),
            film,
            detail: is_on("detail_map_enabled")
                .then(|| ["cwaterdetailtex", "cwaterdetailnormtex"].map(&mut *shipped)),
        }
    }
}

impl Film {
    fn of(fields: &Fields) -> Option<Self> {
        Some(Self {
            columns: fields.number("cnumsubimagesx")?,
            rows: fields.number("cnumsubimagesy")?,
            frames: fields.number("cnumframes")?,
            frame_duration: fields.number("cframeduration")?,
            tiling: [fields.number("cflipbooktiling.x")?, fields.number("cflipbooktiling.y")?],
        })
    }
}

fn room(fields: &Fields) -> Option<Room> {
    if !fields.is_on("window_interior_enabled") || !fields.is_on("night_glow_enabled") {
        return None;
    }
    Some(Room {
        distance: fields.number("cwindowinteriordistance")?,
        scale: fields.number("cwindowinteriorscale")?,
        offset: [
            fields.number("cwindowinterioroffset.x")?,
            fields.number("cwindowinterioroffset.y")?,
        ],
    })
}

fn pieces(fields: &Fields, shipped: Shipped) -> Option<Pieces> {
    let is_rigid = fields.is_on("vtx_animation_textures_enabled")
        && fields.is_on("vtx_animation_textures_type");
    if !is_rigid || OTHER_PIECES.iter().any(|name| fields.is_on(name)) {
        return None;
    }
    let numbers = |least: &str, most: &str| Some([fields.number(least)?, fields.number(most)?]);
    Some(Pieces {
        positions: numbers("cvtxanimposmin", "cvtxanimposmax")?,
        pivots: numbers("cvtxanimpivmin", "cvtxanimpivmax")?,
        frames: fields.number("cvtxanimnumframes").filter(|&frames| frames >= 1.0)?,
        speed: fields.number("cvtxanimspeed").filter(|&speed| speed > 0.0)?,
        axis: fields.value("vtx_anim_axis_mode").parse().ok()?,
        is_z_flipped: fields.is_on("vtx_anim_flip_z"),
        is_v_flipped: fields.is_on("vtx_anim_flip_uv2_y"),
        is_looped: fields.is_on("vtx_anim_looped"),
        is_smooth: fields.is_on("vtx_anim_interpolate_key_frames"),
        position: shipped("cvtxanimpostex")?,
        rotation: shipped("cvtxanimrottex")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_keep_their_size_on_something_larger() {
        let layer = SplatLayer { diffuse: "a.psd".into(), normal: None, tiling: 2.0 };
        let splat = |keeps_size| Splat {
            map: "b.psd".into(),
            layers: [Some(layer.clone()), None, None, None],
            is_tiled_in_world: false,
            keeps_size,
            mixes_albedo: false,
            mixes_normal: false,
        };
        let of = |keeps_size| {
            let layers = Layers { splat: Some(splat(keeps_size)), ..Layers::default() };
            vec![Material::default(), Material { layers, ..Material::default() }]
        };
        let tiling = |all: Vec<Material>| {
            all[1].layers.splat.as_ref()?.layers[0].as_ref().map(|own| own.tiling)
        };
        assert_eq!(sized(&of(true), [8.0; 3]).and_then(tiling), Some(16.0));
        assert_eq!(sized(&of(true), [-1.0, 2.0, 3.0]).and_then(tiling), Some(4.0));
        assert!(sized(&of(true), [1.0; 3]).is_none() && sized(&of(false), [8.0; 3]).is_none());
    }
}
