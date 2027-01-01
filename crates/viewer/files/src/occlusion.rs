//! The shade in corners (ambient occlusion) of both games: the numbers that they give their data/shaders/fx/
//! ambient_ssao.fx. Anno1800.exe 0x141dc4120 and Anno117.exe 0x1423d6ce0 (older build) make them by the same formula out
//! of their own settings, and 0x141dc3db0 and 0x1423d6950 the table of turns in the same way. The twin of
//! app/occlusion_numbers.py.
use std::collections::BTreeSet;

use crate::cfg::Node;
use crate::game::{Game, Which};
use crate::gbuffer_117::Way;
use crate::material::{Alpha, Material};
use crate::shaders::Shaders;
use crate::{occlusion_117, occlusion_1800};

/// The settings and the numbers in the code of one game; all are read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Occlusion {
    /// Not so at the lowest level of Lighting.
    pub is_on: bool,
    pub radius: f64,
    pub bias: f64,
    pub power: f64,
    pub sharpness: f64,
    pub near_sharpness: f64,
    pub near_depth: f64,
    pub far_depth: f64,
    pub small_scale: f64,
    pub large_scale: f64,
    pub foreground: f64,
    pub background: f64,
    /// The range of the game's camera.
    pub nearest: f64,
    pub farthest: f64,
    pub code: InCode,
    pub directions: u32,
    pub steps: u32,
    pub kernel: u32,
    pub is_adaptive: bool,
    /// How many pixels of the picture, each way, have one of the shade: more than 1 at the lower levels of Anno 117.
    pub shrink: u32,
    /// Cosine, sine, start and one that is not used, for each of the 16 slices of the picture.
    pub turns: Vec<[f32; 4]>,
}

/// What the levels of Lighting change of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Counts {
    pub is_on: bool,
    pub directions: u32,
    pub steps: u32,
    pub kernel: u32,
    pub is_adaptive: bool,
    pub shrink: u32,
    /// None: that of the settings.
    pub radius: Option<f64>,
}

/// The level of Lighting that counts. In both games the best is the last.
pub(crate) fn lighting(which: Which) -> usize {
    crate::quality::level(which, "Lighting").unwrap_or(BEST).min(BEST)
}

const BEST: usize = 3;

/// What the function that fills the buffer has in its code.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InCode {
    pub one: f64,
    pub four: f64,
    pub minus_one: f64,
    pub epsilon: f64,
    pub half: f64,
    pub minus_two: f64,
    pub radius_scale: f64,
    pub fifth: f64,
    pub two_fifths: f64,
    pub power_max: f64,
    pub near_depth_scale: f64,
    pub large_factor: f64,
}

/// How the table of turns is made: srand(seed), and three times rand() for a row.
pub(crate) struct Dice {
    pub seed: u32,
    pub rows: u32,
    pub multiplier: u32,
    pub increment: u32,
    pub shift: u32,
    pub mask: u32,
    /// What the number of rand() is divided by.
    pub range: f64,
    pub two_pi: f64,
}

/// Err: what was not found.
pub fn read(game: &Game) -> Result<Occlusion, String> {
    match game.which {
        Which::Anno1800 => occlusion_1800::read(game),
        Which::Anno117 => occlusion_117::read(game),
    }
}

/// Which materials take part in the shade.
#[derive(Clone, Debug, PartialEq)]
pub enum Rule {
    Anno1800 {
        /// The ShaderIDs of the models that the game draws before its light.
        models: BTreeSet<u32>,
        /// The types of the props that it draws so, in lower case.
        props: BTreeSet<String>,
        /// The bit of RenderPropertyFlags that keeps a model out.
        skip: u32,
        /// The alpha limit there of the other props, whose .prp asks for it (<ForceZPrePass>).
        limit: f64,
    },
    Anno117,
}

/// How a material takes part.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corner {
    /// How it gets into the depth and the normals that the shade is made of; None: it does not.
    pub way: Option<Way>,
    /// Whether its light takes the shade.
    pub takes: bool,
    /// Its alpha limit there; None: the usual one.
    pub limit: Option<f64>,
}

impl Rule {
    /// Err: what was not found.
    pub fn read(game: &Game) -> Result<Self, String> {
        match game.which {
            Which::Anno1800 => occlusion_1800::rule(game),
            Which::Anno117 => Ok(Self::Anno117),
        }
    }

    pub fn corner(&self, own: &Material, shaders: &Shaders) -> Corner {
        let effect = shaders.corners(&own.effect);
        let origin = &own.origin;
        match self {
            Self::Anno1800 { models, props, skip, limit } => {
                let is_kept_out = origin.flags & skip != 0;
                let is_usual = origin.prop.as_ref().is_some_and(|own| props.contains(own));
                // The ground is the game's terrain, which is not here: its decals stand in for it.
                let casts = match &origin.prop {
                    Some(_) => is_usual || origin.is_first,
                    None => {
                        origin.is_ground
                            || own.shader.is_some_and(|own| models.contains(&own)) && !is_kept_out
                    }
                };
                Corner {
                    way: casts.then_some(Way::Fills),
                    takes: effect.takes && (origin.prop.is_some() || !is_kept_out),
                    limit: (origin.prop.is_some() && !is_usual).then_some(*limit),
                }
            }
            // A model that blends is drawn later, with the transparent things: it only takes the shade if its light
            // does (functions_pbr.fxh SetModelPbrBrdfFlags).
            Self::Anno117 => {
                let way = effect.way.filter(|&way| way != Way::Fills || own.alpha != Alpha::Blend);
                Corner {
                    way,
                    takes: way.is_some() || effect.way.is_none() && effect.takes,
                    limit: None,
                }
            }
        }
    }
}

/// How far the camera sees at a *level* of ViewDistance in the settings file *name*; None: at the highest.
pub(crate) fn view_distance(game: &Game, name: &str, level: Option<u8>) -> Result<f64, String> {
    let root = Node::read(&String::from_utf8_lossy(&game.bytes(name)?));
    let levels = root.find("viewdistance").into_iter().flat_map(|own| &own.children);
    let numbered = levels.filter_map(|own| {
        let number: u8 = own.name.to_lowercase().strip_prefix("qualitylevel")?.parse().ok()?;
        Some((number, own.number("viewdistance")?))
    });
    let found =
        numbered.filter(|own| level.is_none_or(|level| own.0 == level)).max_by_key(|own| own.0);
    found.map(|own| own.1).ok_or_else(|| format!("ViewDistance in {name}"))
}

/// The table of turns for so many *directions*.
pub(crate) fn turns(dice: &Dice, directions: u32) -> Vec<[f32; 4]> {
    let mut state = dice.seed;
    let mut roll = || {
        state = state.wrapping_mul(dice.multiplier).wrapping_add(dice.increment);
        (f64::from(state >> dice.shift & dice.mask) / dice.range) as f32
    };
    let row = |_| {
        let [turn, start, unused] = [roll(), roll(), roll()];
        let whole = (f64::from(turn) * dice.two_pi) as f32;
        let angle = f64::from((f64::from(whole) / f64::from(directions)) as f32);
        [angle.cos() as f32, angle.sin() as f32, start, unused]
    };
    (0..dice.rows).map(row).collect()
}

impl Occlusion {
    /// cbSSAOGlobal for a picture of *size*, by name. *scales*: the first and the sixth number of the projection.
    /// *near* and *far* are those of the depth that is read; what shapes the shade keeps the range of the game's camera.
    pub fn constants(
        &self,
        size: [f64; 2],
        scales: [f64; 2],
        [near, far]: [f64; 2],
    ) -> Vec<(&'static str, Vec<f64>)> {
        let code = &self.code;
        let [across, down] = scales.map(|own| code.one / own.abs());
        let [wide, high] = size;
        let mut radius = code.epsilon.max(self.radius * code.radius_scale);
        let mut small_factor = code.one;
        if !self.is_adaptive {
            radius *= code.half;
            small_factor = code.large_factor;
        }
        let bias = self.bias.clamp(0.0, code.half);
        let gain = code.one / (code.one - bias);
        let to_screen = radius * code.half / down * high;
        let (eye, reach) = (self.nearest, self.farthest);
        let sharp = self.sharpness.max(0.0) * code.four;
        let scale = |own: f64| own.clamp(0.0, code.four) * gain;
        let small = scale(self.small_scale);
        let pixels = |least: f64, share: f64, part: f64| {
            to_screen / code.epsilon.max(least).max(share * reach * part)
        };
        vec![
            ("cInvQuarterRes", vec![code.one / wide * code.four, code.one / high * code.four]),
            ("cInvFullRes", vec![code.one / wide, code.one / high]),
            ("cUVToView0", vec![across + across, down * code.minus_two]),
            ("cUVToView1", vec![across * code.minus_one, down]),
            ("cLinearizeDepth0", vec![code.one / far - code.one / near]),
            ("cLinearizeDepth1", vec![code.one / near]),
            ("cNegInvRadius2", vec![code.minus_one / (radius * radius)]),
            ("cRadiusToScreen", vec![to_screen]),
            ("cNDotVBias", vec![bias]),
            ("cPowerExponent", vec![self.power.max(code.one).min(code.power_max)]),
            ("cBlurSharpnessFar", vec![sharp]),
            ("cBlurSharpnessNear", vec![self.near_sharpness.max(code.one) * sharp]),
            (
                "cBlurSharpnessNearDepth",
                vec![(reach - eye) * self.near_depth * code.near_depth_scale + eye],
            ),
            (
                "cBlurSharpnessFarDepth",
                vec![(reach - eye) * self.far_depth * code.fifth + eye + code.epsilon],
            ),
            ("cSmallScaleAOFac", vec![(small + small) * small_factor]),
            ("cLargeScaleAOFac", vec![scale(self.large_scale) * code.large_factor]),
            ("cForegroundRadiusPixels", vec![pixels(eye, self.foreground, code.fifth)]),
            ("cBackgroundRadiusPixels", vec![pixels(eye + eye, self.background, code.two_fifths)]),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ANNO_GAMES`: folders with a game, `;` between them. What the levels of Lighting switch, as the code was read
    /// by hand: the shade, the darkening and the thrown back light of the probes, the mirror.
    #[test]
    #[ignore = "needs the games"]
    fn the_levels_of_lighting() {
        use crate::{mirror_rules, probes::ProbeRules, quality};
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let is_117 = game.which == Which::Anno117;
            for level in 0..=BEST {
                quality::takes(game.which, vec![("Lighting".into(), level)]);
                let own = read(&game).unwrap();
                let counts = [own.directions, own.steps, own.kernel];
                assert_eq!(own.is_on, level > 0);
                assert_eq!(counts, if level < 2 { [6, 2, 2] } else { [8, 4, 4] });
                assert_eq!(own.is_adaptive, level > 1);
                assert_eq!(own.shrink, if is_117 && (1..BEST).contains(&level) { 2 } else { 1 });
                if is_117 {
                    assert_eq!(own.radius, if level < 2 { 2.0 } else { 4.0 });
                    assert_eq!(mirror_rules::is_on(&game), level > 1);
                    assert_eq!(crate::lamp_shadow_117::are_on(&game), Some(level > 1));
                }
                let mirror = mirror_rules::MirrorRules::read(&game).unwrap().size;
                let probes = ProbeRules::read(&game).unwrap();
                assert_eq!(probes.strength > 0.0, level > if is_117 { 2 } else { 1 });
                assert_eq!(probes.bounce > 0.0, !is_117 && level > 2);
                println!("{:?} {level}: radius {} {mirror:?}", game.which, own.radius);
            }
            quality::takes(game.which, Vec::new());
        }
    }

    #[test]
    fn the_turns_are_those_of_the_c_library() {
        // The first numbers of rand() after srand(0) in Microsoft's library: 38, 7719, 21238.
        let dice = Dice {
            seed: 0,
            rows: 2,
            multiplier: 214_013,
            increment: 2_531_011,
            shift: 16,
            mask: 0x7FFF,
            range: 32768.0,
            two_pi: std::f64::consts::TAU,
        };
        let own = turns(&dice, 8);
        assert_eq!(own.len(), 2);
        assert_eq!((own[0][2], own[0][3]), ((7719.0 / 32768.0) as f32, (21238.0 / 32768.0) as f32));
        assert!(
            (f64::from(own[0][1]) - (38.0 / 32768.0 * std::f64::consts::TAU / 8.0).sin()).abs()
                < 1e-7
        );
    }
}
