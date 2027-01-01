//! The numbers of the shadows of Anno 117's lamps, and what of the shipped shaders they need: the twin of
//! app/lamp_shadow_rules_117.py.
//!
//! PROVEN (tools/Anno117.exe): the game draws them at the lighting qualities 2 and 3 (ENABLE_LOCAL_SHADOWS). All maps
//! share one depth picture. How important a lamp is gives the level of its tile, and how full the picture is sets the
//! scale of all importances.
use crate::game::Game;
use crate::occlusion;
use crate::operands::{loads, written};
use crate::program::Program;
use crate::shader_text::ShaderText;
use crate::shadow::{find, words};

const MANAGER: u64 = 0x1_4258_9B06; // the shadow manager's constructor
const SAMPLES: (u64, usize) = (0x1_425E_5357, 0x1C3); // writes cShadowSampleOffsets number by number
const SAMPLES_FIELD: usize = 0x98; // of the constants' block: the first row
const SAMPLE_ROWS: usize = 16;
const EACH_ROW: usize = 16; // bytes

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numbers {
    /// Of the importances, before it is known how full the picture is.
    pub scale: f64,
    /// How important a lamp without a map has to be to get one.
    pub least: f64,
    /// How importance falls with the way beyond the lamp's reach.
    pub fall: f64,
    /// Levels that a tile may be off before it is changed.
    pub keep: f64,
    /// Squares of the maps of what stands still that a frame draws again (0x14247e33e).
    pub faces_a_frame: usize,
    /// Lamps that have a map of what moves, and the squares of these (0x14247dbac); how important such a lamp is.
    pub lamps_a_frame: usize,
    pub squares_a_frame: usize,
    pub moving: f64,
    /// Over how many reaches a lamp comes into the picture (0x14247fd69).
    pub beyond: f64,
    /// How far a lamp's place or direction may be off, along each axis, before it has moved (0x14232fa1c).
    pub slack: f64,
    /// Seconds in which a map of what stands still comes and goes, and one of what moves; and how steep that is
    /// (0x1424849e0): share x share x (steep - 2 x share).
    pub fades: [[f64; 2]; 2],
    pub steep: f64,
    /// 0: the largest tiles.
    pub levels: u32,
    /// How many tiles the faces of a lamp that shines all around take, across and down (SampleLocalShadowAtlas).
    pub cube: [i32; 2],
    /// The width of the smallest tile, and that of the picture.
    pub tile: i32,
    pub atlas: i32,
    /// The importance of the second level, and what is added to a level.
    pub nearest: f64,
    pub first: f64,
    /// The opening of a cone that needs no less, and over how much more it needs one level less.
    pub wide: f64,
    pub narrowing: f64,
    /// One smallest tile's part of the picture.
    pub cell_share: f64,
    pub crowded: f64,
    pub half: f64,
    pub losses: f64,
    pub roomy: f64,
    pub per_second: f64,
}

/// GLSL of the shipped shaders' own text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Texts {
    /// The nearest that a lamp casts a shadow at.
    pub near: f64,
    /// Samples and their radius in texels, for a lamp that shines to all sides and for a cone.
    pub point: (String, String),
    pub spot: (String, String),
    pub samples: Vec<[f64; 2]>,
    /// Needs u_lamp_atlas under its name there, and cShadowSampleOffsets.
    pub lookup: String,
    /// Moves positionWS; needs normalWS, the light's place and cLocalShadowBiasFactor.
    pub bias: String,
    /// Of each face of a cube: x, y and away.
    pub axes: Vec<[[i32; 3]; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShadowRules {
    pub numbers: Numbers,
    pub texts: Texts,
}

/// Whether the level of Lighting has them: +0x141 of the settings, which 0x14a1e7bf0 writes together with its neighbours.
/// None: NOT FOUND.
pub fn are_on(game: &Game) -> Option<bool> {
    let (at, code) = match occlusion::lighting(game.which) {
        0 | 1 => (0x1_4A1E_7D61, "66c78140010000????c68145010000"),
        2 => (0x1_4A1E_7CE0, "c78140010000????????c781d4010000"),
        _ => (0x1_4A1E_7CA4, "c78140010000????????66c78144010000"),
    };
    let second = if code.starts_with("66") { 8 } else { 7 };
    Some(Program::open(&game.exe()).ok()?.located(at, code)?.1[second] != 0)
}

impl ShadowRules {
    /// Of Anno 117 only. Err: what was NOT FOUND.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let mut texts = Texts::read(game)?;
        let cube = cube(&texts).ok_or("how the faces of a lamp lie in SampleLocalShadowAtlas")?;
        let numbers =
            Numbers::read(&program, cube).ok_or("the numbers of the lamps' shadows in the exe")?;
        texts.samples = samples(&program).ok_or("cShadowSampleOffsets in the exe")?;
        Ok(Self { numbers, texts })
    }
}

impl Numbers {
    fn read(program: &Program, cube: [i32; 2]) -> Option<Self> {
        let code = "c783c0000000???????? c783c4000000???????? c683c800000001 4489b3cc000000 c783d000000000000001 \
                    66c783d40000000100 c783d8000000???????? c783dc000000???????? c783e0000000???????? \
                    c783e4000000???????? c783e8000000???????? c783ec000000???????? c783f0000000???????? \
                    c783f4000000???????? c783f8000000???????? c783fc000000????????";
        let [
            scale,
            least,
            fall,
            keep,
            moving,
            squares,
            lamps,
            comes,
            goes,
            moving_comes,
            moving_goes,
            faces,
        ] = written(program, MANAGER, code, [6, 16, 59, 69, 79, 89, 99, 109, 119, 129, 139, 149])?;
        let float = |own| f64::from(f32::from_le_bytes(own));
        let bytes = |at, code: &str| Some(program.located(at, code)?.1);
        let levels = u32::from(*bytes(0x1_4247_E366, "4183f8??7224")?.get(3)?); // cmp r8d, 3; jb
        let [of_unit] = written(program, 0x1_4248_0F76, "b8????????412b4424d8", [1])?;
        let shifts = bytes(0x1_4248_0FB7, "c1e3??c1e7??")?;
        let size = bytes(0x1_4AA5_0B95, "c74587????????")?;
        let [across, down] =
            [3, 5].map(|at| i32::from(u16::from_le_bytes([size[at], size[at + 1]])));
        let is_whole =
            across == down && u32::from_le_bytes(of_unit) + 1 == levels && shifts[2] == shifts[5];
        let one = |at, code: &str| {
            let [own] = loads(program, at, &format!("{code}????????"), [8])?;
            Some(own)
        };
        is_whole.then_some(())?;
        Some(Self {
            scale: float(scale),
            least: float(least),
            fall: float(fall),
            keep: float(keep),
            moving: float(moving),
            beyond: one(0x1_4247_FD69, "c57a102d")?,
            faces_a_frame: u32::from_le_bytes(faces) as usize,
            lamps_a_frame: u32::from_le_bytes(lamps) as usize,
            squares_a_frame: u32::from_le_bytes(squares) as usize,
            slack: one(0x1_4232_FA1C, "c5fa1015")?,
            fades: [[comes, goes], [moving_comes, moving_goes]]
                .map(|own| own.map(|own| f64::from(u32::from_le_bytes(own)) / 1000.0)),
            steep: one(0x1_4248_4A53, "c5fa1005")?,
            levels,
            cube,
            tile: 1_i32.checked_shl(shifts[2].into())?,
            atlas: across,
            nearest: one(0x1_4247_DA2E, "c5fa1005")?,
            first: one(0x1_4247_DA87, "c5ca580d")?,
            wide: one(0x1_4247_DA61, "c5f25c15")?,
            narrowing: one(0x1_4247_DA69, "c5ea5e1d")?,
            cell_share: one(0x1_4247_E4FE, "c5fa591d")?,
            crowded: one(0x1_4247_E530, "c5e25e0d")?,
            half: one(0x1_4247_E51E, "c5fa1025")?,
            losses: one(0x1_4247_E55B, "c5fa5e0d")?,
            roomy: one(0x1_4247_E57D, "c5e25905")?,
            per_second: one(0x1_4247_E5B7, "c5ea5905")?,
        })
    }
}

/// `offx = face % 3; offy = face / 3;` with as many faces as GetCubemapProjection has.
fn cube(texts: &Texts) -> Option<[i32; 2]> {
    let own = words(&texts.lookup);
    let [across, by] = ["offx = face % #", "offy = face / #"]
        .map(|line| find(&own, line).map(|own| own[0] as usize));
    let across = across
        .filter(|own| *own > 0 && by == Some(*own) && texts.axes.len().is_multiple_of(*own))?;
    Some([across as i32, (texts.axes.len() / across) as i32])
}

/// The numbers that `mov [rbx + field], number` write there.
fn samples(program: &Program) -> Option<Vec<[f64; 2]>> {
    let code = program.read(SAMPLES.0, SAMPLES.1)?;
    let field = |at: usize| {
        let place = (SAMPLES_FIELD + at) as u32;
        let wanted: Vec<u8> = [0xC7, 0x83].into_iter().chain(place.to_le_bytes()).collect();
        let begins = code.windows(wanted.len()).position(|own| own == wanted)? + wanted.len();
        Some(f64::from(f32::from_le_bytes(code.get(begins..begins + 4)?.try_into().ok()?)))
    };
    (0..SAMPLE_ROWS).map(|row| Some([field(EACH_ROW * row)?, field(EACH_ROW * row + 4)?])).collect()
}

impl Texts {
    fn read(game: &Game) -> Result<Self, String> {
        let read = |name: &str| ShaderText::read(game, &format!("data/shaders/include/{name}.fxh"));
        let (lighting, lights) = (read("functions_lighting_base")?, read("functions_light")?);
        let near = lights.define("LOCAL_SHADOW_NEAR_PLANE")?;
        let near = near.split_whitespace().last().and_then(|own| own.parse().ok());
        let mut lookup = lights.structure("ShadowAtlasSlot")?
            + &read("functions_random")?.function("RandomFromPos")?;
        for name in ["GetCubemapProjection", "ViewZToDepth", "SampleLocalShadowAtlas"] {
            lookup.push('\n');
            lookup += &lighting.function(name)?;
        }
        // GLSL's const is for what is known beforehand, and one number has no x.
        let lookup = lookup.replace("const ", "").replace("slot.Size.x", "slot.Size");
        let taken = |light: &str| {
            let own = lighting.function_giving("SplitLightingResult", light)?;
            let last = |name: &str| {
                let (_, rest) = own.rsplit_once(name)?;
                Some(
                    rest.trim_start()
                        .strip_prefix('=')?
                        .split_once(';')?
                        .0
                        .trim()
                        .trim_end_matches('u')
                        .to_owned(),
                )
            };
            let both = last(" sampleCount ")
                .or_else(|| last(" sampleCount\t"))
                .zip(last(" sampleRadius "));
            both.filter(|own| [&own.0, &own.1].iter().all(|own| own.parse::<f64>().is_ok()))
                .ok_or(format!("how {light} looks into the maps"))
        };
        Ok(Self {
            near: near.ok_or("LOCAL_SHADOW_NEAR_PLANE")?,
            point: taken("GetPointLighting")?,
            spot: taken("GetSpotLighting")?,
            samples: Vec::new(),
            axes: axes(&lookup).ok_or("the faces of GetCubemapProjection")?,
            lookup,
            bias: read("model_footer")?
                .passage("float3 fromLight", "ldir * zBias;")?
                .replace("const ", ""),
        })
    }
}

/// Of `suv = vec2(-dir.z, -dir.y) / dir.x; return 0;` and so on what each part goes along.
fn axes(text: &str) -> Option<Vec<[[i32; 3]; 3]>> {
    let mut found = Vec::new();
    for own in text.split("suv = vec2(").skip(1).take(6) {
        let (across, rest) = own.split_once(',')?;
        let (down, rest) = rest.split_once(')')?;
        let (away, rest) = rest.trim_start().strip_prefix('/')?.split_once(';')?;
        let face: usize =
            rest.trim_start().strip_prefix("return ")?.split_once(';')?.0.trim().parse().ok()?;
        (face == found.len()).then_some(())?;
        let mut face = [[0; 3]; 3];
        for (own, text) in face.iter_mut().zip([across, down, away]) {
            let text = text.trim();
            let (sign, name) = text.strip_prefix('-').map_or((1, text), |own| (-1, own));
            own[["dir.x", "dir.y", "dir.z"].iter().position(|own| *own == name)?] = sign;
        }
        found.push(face);
    }
    (found.len() == 6).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_faces_lie_as_the_shader_looks_for_them() {
        let of = |lines: &str, faces: usize| {
            cube(&Texts {
                lookup: lines.into(),
                axes: vec![[[0; 3]; 3]; faces],
                ..Texts::default()
            })
        };
        assert_eq!(of("uint offx = face % 3; uint offy = face / 3;", 6), Some([3, 2]));
        assert_eq!(of("uint offx = face % 2; uint offy = face / 2;", 6), Some([2, 3]));
        assert_eq!(of("uint offx = face % 3; uint offy = face / 2;", 6), None);
        assert_eq!(of("uint offx = face % 4; uint offy = face / 4;", 6), None);
        assert_eq!(of("uint offy = face / 3;", 6), None);
    }

    #[test]
    #[ignore = "reads the installed game"]
    fn the_game_says_how_the_faces_lie() {
        let folder = "C:/Program Files (x86)/Steam/steamapps/common/Anno 117 - Pax Romana";
        let own = ShadowRules::read(&Game::open(folder.as_ref()).unwrap()).unwrap();
        assert_eq!(own.numbers.cube, [3, 2]);
    }
}
