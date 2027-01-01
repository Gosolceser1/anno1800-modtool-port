//! What the scene around a particle does to it: how soon it thins out before what is behind it, and how much nearer to
//! the camera it is drawn. Each game has the numbers in its own shader; the twin of `rules` in app/particle_scene.py,
//! which names the code of the games.
use crate::game::{Game, Which};
use crate::operands::{float, loads, pointed};
use crate::program::Program;
use crate::shadow::{find, words};

/// How the light falls on a particle, by the numbers in the game's shader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shares {
    /// A pixel that covers less is left out.
    pub clear: f64,
    /// Of the light of the sky and of the sun (AMBIENT_FACTOR, DIFFUSE_FACTOR).
    pub ambient: f64,
    pub diffuse: f64,
    /// The power of the light that comes from the side.
    pub falls: f64,
    /// How round a flat square looks (SPHERE_NORMAL_CURVATURE).
    pub round: f64,
    /// How much an effect darkens itself (SELF_OCCLUSION_INFLUENCE).
    pub occludes: f64,
    /// Anno 1800: how much of the sun's colour is taken, the rest is white. Anno 117 takes all of it.
    pub sun: f64,
    /// Anno 117: a glow below that is none. Anno 1800 has no ramps that glow.
    pub least_glow: f64,
    /// The power that makes light of a stored colour (GammaToLinear).
    pub gamma: f64,
    /// Anno 117: the level of the ramps that is read, and below which length a way to a light is none.
    pub ramp_level: f64,
    pub least_way: f64,
}

impl Shares {
    /// *light*: the text with the light of the pixels; *common*: functions.fxh.
    fn of(which: Which, effect: &str, light: &str, common: &str) -> Option<Self> {
        let (effect, light, common) = (words(effect), words(light), words(common));
        let one = |all: &[String], pattern: &str| find(all, pattern).map(|own| own[0]);
        let falls =
            "nDotL = AbsPow ( mad ( dot ( normal , - cLgtDirection . xyz ) , 0.5 , 0.5 ) , # )";
        let (sun, least_glow, ramp_level, least_way) = match which {
            Which::Anno1800 => {
                (one(&light, "diffuseFactor = lerp ( 1.0 , cLgtDiffuse , # )")?, 0.0, 0.0, 0.0)
            }
            Which::Anno117 => {
                // particles.frag looks up the ramps by the root, and has one level for both.
                find(&common, "float3 FastLinearToGamma ( float3 x ) { return sqrt ( x ) ; }")?;
                let level = |of: &str, by: &str| {
                    let at =
                        format!("float2 ( FastLinearToGamma ( texSample ) . {by} , 0.5 ) , # )");
                    one(&effect, &format!("data . DrawCall . {of} , cPointClampSampler , {at}"))
                };
                let glows = level("EmissiveRampID", "g")?;
                let glow = one(
                    &effect,
                    "emissiveSample . a * = LinearStep ( # , 1.0 , emissiveSample . a )",
                )?;
                let way = one(&light, "if ( length ( lightDir ) < # )")?;
                (1.0, glow, level("AlbedoRampID", "r").filter(|own| *own == glows)?, way)
            }
        };
        Some(Self {
            clear: one(&effect, "clip ( particleColor . a - # )")?,
            ambient: one(&light, "define AMBIENT_FACTOR #")?,
            diffuse: one(&light, "define DIFFUSE_FACTOR #")?,
            falls: one(&light, falls)?,
            round: one(&effect, "define SPHERE_NORMAL_CURVATURE #")?,
            occludes: one(&effect, "define SELF_OCCLUSION_INFLUENCE #")?,
            sun,
            least_glow,
            gamma: one(
                &common,
                "float3 GammaToLinear ( float3 x ) { return AbsPow ( x , ToFloat3 ( # ) ) ; }",
            )?,
            ramp_level,
            least_way,
        })
    }
}

/// None: NOT FOUND, and that part is left out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParticleRules {
    /// A share of the width of the particle, and metres at most.
    pub soft: Option<[f64; 2]>,
    /// Metres nearer to the camera (UseDepthBias).
    pub pull: Option<f64>,
    /// The same with UseVeryHighDepthBias; only Anno 1800 has it.
    pub strong_pull: Option<f64>,
    /// How far the wind carries one, for a millisecond.
    pub wind: Option<f64>,
    /// Anno 117: how large a lamp is itself when it lights smoke, of its reach (LIGHT_RADIUS_RANGE_FACTOR),
    /// and the least for a spot light (LIGHT_RADIUS_RANGE_MIN).
    pub lamp_size: Option<[f64; 2]>,
    /// Anno 117: what is left of the alpha of a material with DistanceFade: from which distance of the camera to which,
    /// and how much is left at the one and at the other.
    pub fade: Option<[f64; 4]>,
    /// One that covers less than this is not drawn at all (vsMain moves its corners together).
    pub least_alpha: Option<f64>,
    /// None: no particle is drawn.
    pub shares: Option<Shares>,
    /// So many steps there are by which effects that go on for ever run out of step, each by its number among the
    /// entries of its file, and the share of the effect that one step is.
    pub out_of_step: Option<[f64; 2]>,
    /// So many seconds an Invincible effect takes to go when it is switched off, and one that goes on for ever to come.
    pub comes_and_goes: Option<f64>,
}

/// The number of an entry is cut to twelve bits; what is left of it by `imul eax, eax, 25h` is multiplied by the share.
fn out_of_step(game: &Game) -> Option<[f64; 2]> {
    let program = Program::open(&game.exe()).ok()?;
    let (address, code) = match game.which {
        Which::Anno1800 => (
            0x1_41CB_495F,
            "81 e1 ff 0f 00 00 b8 4d 91 cf ba f7 e1 0f 57 c0 8b c1 2b c2 d1 e8 03 c2 c1 e8 05 6b c0 ?? \
 2b c8 8b c1 f3 48 0f 2a c0 f3 0f 59 05 ?? ?? ?? ??",
        ),
        Which::Anno117 => (
            0x1_424C_4FA8,
            "81 e1 ff 0f 00 00 b8 4d 91 cf ba f7 e1 8b c1 2b c2 d1 e8 03 c2 c1 e8 05 6b c0 ?? \
 c5 f8 57 c0 2b c8 8b c1 c4 e1 fa 2a c0 c5 fa 59 05 ?? ?? ?? ??",
        ),
    };
    let (at, found) = program.located(address, code)?;
    let end = found.len();
    let share = float(pointed(&program, at, &found, end, end)?);
    let steps = f64::from(*found.get(match game.which {
        Which::Anno1800 => 29,
        Which::Anno117 => 26,
    })?);
    Some([steps, share])
}

/// The milliseconds by which both divide the age of the timer at +0x54 and +0x3c.
fn comes_and_goes(game: &Game) -> Option<f64> {
    let program = Program::open(&game.exe()).ok()?;
    let [own] = match game.which {
        Which::Anno1800 => loads(
            &program,
            0x1_41CB_4A44,
            "48 8b 2d ?? ?? ?? ?? f3 0f 10 2d ?? ?? ?? ?? f3 0f 10 1d ?? ?? ?? ??",
            [15],
        ),
        Which::Anno117 => {
            loads(&program, 0x1_424C_5378, "c5 fa 10 2d ?? ?? ?? ?? c5 fa 10 1d ?? ?? ?? ??", [8])
        }
    }?;
    Some(own / 1000.0)
}

impl ParticleRules {
    /// What was not found goes to *without*.
    pub fn read(game: &Game, without: &mut Vec<String>) -> Self {
        let text = |name: &str| {
            game.bytes(name)
                .map(|own| String::from_utf8_lossy(&own).into_owned())
                .unwrap_or_default()
        };
        let (effect, functions) = match game.which {
            Which::Anno1800 => {
                ("data/shaders/fx/particle.fx", "data/shaders/include/functions_particle.fxh")
            }
            Which::Anno117 => {
                ("data/shaders/fx/particle_bindless.fx", "data/shaders/fx/particle_bindless.fx")
            }
        };
        let mut own = Self::of(game.which, &text(effect), &text(functions));
        let light = match game.which {
            Which::Anno1800 => effect,
            Which::Anno117 => "data/shaders/include/functions_particles.fxh",
        };
        own.out_of_step = out_of_step(game);
        own.comes_and_goes = comes_and_goes(game);
        own.shares = Shares::of(
            game.which,
            &text(effect),
            &text(light),
            &text("data/shaders/include/functions.fxh"),
        );
        if game.which == Which::Anno117 {
            let lamps = words(&text("data/shaders/include/functions_lighting_base.fxh"));
            let one = |name: &str| find(&lamps, &format!("define {name} #")).map(|own| own[0]);
            own.lamp_size = one("LIGHT_RADIUS_RANGE_FACTOR")
                .zip(one("LIGHT_RADIUS_RANGE_MIN"))
                .map(|(a, b)| [a, b]);
        }
        let mut needs = |is_there: bool, what: &str| {
            if !is_there {
                without.push(format!("{what} of particles"));
            }
        };
        needs(own.soft.is_some(), "the soft edges");
        needs(own.wind.is_some(), "the wind");
        needs(own.lamp_size.is_some() || game.which == Which::Anno1800, "the light of lamps");
        needs(own.fade.is_some() || game.which == Which::Anno1800, "the fading with the distance");
        needs(own.pull.is_some(), "the pull to the camera");
        needs(own.least_alpha.is_some(), "the least alpha");
        needs(own.out_of_step.is_some(), "the being out of step");
        needs(own.comes_and_goes.is_some(), "how long an effect takes to come and go");
        needs(own.shares.is_some(), "NOT DRAWN: the light");
        needs(
            own.strong_pull.is_some() || game.which == Which::Anno117,
            "the strong pull to the camera",
        );
        own
    }

    fn of(which: Which, effect: &str, functions: &str) -> Self {
        let (effect, functions) = (words(effect), words(functions));
        let one = |all: &[String], pattern: &str| find(all, pattern).map(|own| own[0]);
        let share = one(&effect, "define SOFT_DELTA_THRESHOLD #");
        let most = one(&functions, "softThresholdVS = min ( # ,");
        let soft = share.zip(most).map(|own| [own.0, own.1]);
        let impact = match which {
            Which::Anno1800 => {
                "cParticlePerConfig [ cParticleOffsets . y ] . ParticleWindImpactPerFrame * #"
            }
            Which::Anno117 => "data . PerConfig . WindImpactPerFrame * #",
        };
        let wind = one(&effect, &format!("windOffsetPerFrame = {impact}"));
        let (pull, strong_pull) = match which {
            Which::Anno1800 => {
                let both = find(&effect, "BIAS_AMOUNT_WS = UseVeryHighDepthBias ( ) ? # : #");
                (both.as_ref().map(|own| own[1]), both.map(|own| own[0]))
            }
            Which::Anno117 => (one(&effect, "BIAS_AMOUNT_WS = #"), None),
        };
        let fade = find(&effect, "distanceFade = RemapClamp ( camDist , # , # , # , # )");
        let fade = fade.filter(|_| which == Which::Anno117).and_then(|own| own.try_into().ok());
        let least_alpha = one(&effect, "if ( output . Color . a < # ) { positionWS = 0 ;");
        Self {
            soft,
            pull,
            strong_pull,
            wind,
            lamp_size: None,
            fade,
            least_alpha,
            shares: None,
            out_of_step: None,
            comes_and_goes: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_game_has_its_own_words() {
        let functions = "x = SOFT; softThresholdVS   = min(4.0, softThresholdVS);";
        let effect = "#define SOFT_DELTA_THRESHOLD 0.3 // no\nBIAS_AMOUNT_WS = UseVeryHighDepthBias() ? 7.0 : 2.0;";
        let own = ParticleRules::of(Which::Anno1800, effect, functions);
        assert_eq!(
            own,
            ParticleRules {
                soft: Some([0.3, 4.0]),
                pull: Some(2.0),
                strong_pull: Some(7.0),
                wind: None,
                lamp_size: None,
                fade: None,
                least_alpha: None,
                shares: None,
                out_of_step: None,
                comes_and_goes: None,
            }
        );
        let own = ParticleRules::of(
            Which::Anno117,
            "BIAS_AMOUNT_WS = 3.0; windOffsetPerFrame = data.PerConfig.WindImpactPerFrame * 0.5;
             float distanceFade = RemapClamp(camDist, 20, 500, 1, 0.1);
             if (output.Color.a < 0.25) { positionWS = 0; }",
            functions,
        );
        assert_eq!(
            own,
            ParticleRules {
                soft: None,
                pull: Some(3.0),
                strong_pull: None,
                wind: Some(0.5),
                lamp_size: None,
                fade: Some([20.0, 500.0, 1.0, 0.1]),
                least_alpha: Some(0.25),
                shares: None,
                out_of_step: None,
                comes_and_goes: None,
            }
        );
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn both_games_know_their_steps() {
        let mut without = Vec::new();
        for name in ["Anno 1800", "Anno 117 - Pax Romana"] {
            let folder = format!("C:/Program Files (x86)/Steam/steamapps/common/{name}");
            let game = Game::open(std::path::Path::new(&folder)).unwrap();
            assert_eq!(comes_and_goes(&game), Some(1.2));
            let [steps, share] = out_of_step(&game).unwrap();
            let own = ParticleRules::read(&game, &mut without);
            println!("{name} {:?} {:?}", own.shares, own.lamp_size);
            assert!(without.is_empty(), "{without:?}");
            assert!(steps > 1.0 && (steps * share - 1.0).abs() < 1e-6, "{steps} {share}");
        }
    }

    #[test]
    fn the_light_has_its_numbers() {
        let both = "#define AMBIENT_FACTOR 0.6\n#define DIFFUSE_FACTOR 1.5\n#define SELF_OCCLUSION_INFLUENCE 0.9\n
             #define SPHERE_NORMAL_CURVATURE 0.7\nclip(particleColor.a - 0.01);
             float nDotL = AbsPow(mad(dot(normal, -cLgtDirection.xyz), 0.5, 0.5), 3.5);";
        let common = "float3 GammaToLinear(float3 x) { return AbsPow(x, ToFloat3(2.4)); }
             float3 FastLinearToGamma(float3 x) { return sqrt(x); }";
        assert_eq!(Shares::of(Which::Anno1800, both, both, common), None);
        let more = "float3 diffuseFactor = lerp(1.0, cLgtDiffuse, 0.3);
             emissiveSample.a *= LinearStep(0.2, 1.0, emissiveSample.a);
             R(data.DrawCall.EmissiveRampID, cPointClampSampler, float2(FastLinearToGamma(texSample).g, 0.5), 3);
             R(data.DrawCall.AlbedoRampID, cPointClampSampler, float2(FastLinearToGamma(texSample).r, 0.5), 3);
             if (length(lightDir) < 0.3)";
        let text = format!("{both}{more}");
        let own = |which| Shares::of(which, &text, &text, common).unwrap();
        let (one, other) = (own(Which::Anno1800), own(Which::Anno117));
        assert_eq!((one.sun, one.least_glow, other.sun, other.least_glow), (0.3, 0.0, 1.0, 0.2));
        assert_eq!([one.clear, one.ambient, one.diffuse, one.falls], [0.01, 0.6, 1.5, 3.5]);
        assert_eq!([one.round, one.occludes, one.gamma], [0.7, 0.9, 2.4]);
        assert_eq!([other.ramp_level, other.least_way], [3.0, 0.3]);
    }
}
