//! How far each game pulls what lies on something else toward the camera, in metres, so that it does not flicker
//! against what it lies on (ApplyDepthBias of both functions.fxh: only the depth changes, not the place in the picture).
//!
//! PROVEN: the metres stand in the shaders; `cDepthBiasFactor` in the exe: Anno 1800 0x141e6860e (+0xec), Anno 117
//! 0x14256634e (+0x7c), 1.0 as long as a switch is off that the ordinary view has not (bit 33 of [0x1462d7748]+0x310,
//! bit 35 of [0x14746f0c8]+0x220; both begin with 0 in Anno 117).
use crate::game::{Game, Which};
use crate::material::Turn;
use crate::operands::loads;
use crate::program::Program;
use crate::shadow::{find, words};

const PICTURES: &str = "data/shaders/fx/decal_pbr.fx";
const PLATES: &str = "data/shaders/fx/model_decal.fx";
const STREETS: &str = "data/shaders/fx/model_street.fx";
const OCEAN: &str = "data/shaders/fx/model_ocean_decal.fx";
const FUNCTIONS: &str = "data/shaders/include/functions.fxh";

/// One pull, as the vertex shader takes it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pull {
    pub metres: f64,
    /// Anno 117: they are divided by how much the camera looks down, and by this at least.
    pub least_down: Option<f64>,
    /// Anno 117: not more than this share of the way to the camera.
    pub most: Option<f64>,
}

/// The pulls of one game, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulls {
    picture: f64,
    /// Of what a vehicle leaves behind.
    track: f64,
    street: f64,
    plate: f64,
    /// With cHigherDepthBias.
    high: f64,
    /// Anno 117: of what floats on the sea (model_ocean_decal.fx:61). It has no turn of its own among the plates.
    ocean: Option<f64>,
    least_down: Option<f64>,
    most: Option<f64>,
}

impl Pulls {
    pub fn read(game: &Game) -> Result<Self, String> {
        let text =
            |file: &str| Ok::<_, String>(words(&String::from_utf8_lossy(&game.bytes(file)?)));
        let program = Program::open(&game.exe())?;
        let factor =
            factor(&program, game.which).ok_or("NOT FOUND: cDepthBiasFactor, in the exe")?;
        let (pictures, plates) = (text(PICTURES)?, text(PLATES)?);
        let found = match game.which {
            Which::Anno1800 => of_1800(&pictures, &plates, factor),
            Which::Anno117 => {
                let ocean = find(
                    &text(OCEAN)?,
                    "ApplyDepthBias ( cameraID , output . Position , output . PositionWS , # ) ;",
                );
                of_117(&pictures, &plates, &text(STREETS)?, &text(FUNCTIONS)?, factor)
                    .and_then(|own| Some(Pulls { ocean: Some(ocean?[0]), ..own }))
            }
        };
        found.ok_or_else(|| "NOT FOUND: how far a picture on the ground is pulled".into())
    }

    /// That of what is drawn in that *turn* with that *effect*; *is_high*: cHigherDepthBias. None: it is not pulled by
    /// metres.
    pub fn of(&self, turn: Turn, effect: &str, is_high: bool) -> Option<Pull> {
        let metres = match turn {
            Turn::Last if effect == OCEAN => self.ocean?,
            // Painted into the terrain: there is no pull. The rest is no picture on something.
            Turn::Baked | Turn::Last => return None,
            Turn::Decal | Turn::OverStreets => self.picture,
            Turn::Tracks => self.track,
            Turn::Street => self.street,
            Turn::BeforeDecals | Turn::OnModels if is_high => self.high,
            Turn::BeforeDecals | Turn::OnModels => self.plate,
        };
        Some(Pull { metres, least_down: self.least_down, most: self.most })
    }
}

fn of_1800(pictures: &[String], plates: &[String], factor: f64) -> Option<Pulls> {
    let picture = find(pictures, "float bias = # * cDepthBiasFactor ;")?[0] * factor;
    let plate =
        find(plates, "ApplyDepthBias ( output . Position , output . PositionWS , # ) ;")?[0];
    // It has neither the tracks and streets of the other game nor its two kinds of plates.
    Some(Pulls {
        picture,
        track: picture,
        street: picture,
        plate,
        high: plate,
        ocean: None,
        least_down: None,
        most: None,
    })
}

fn of_117(
    pictures: &[String],
    plates: &[String],
    streets: &[String],
    functions: &[String],
    factor: f64,
) -> Option<Pulls> {
    // The first is that of VEHICLE_DECAL. On a flat socket there is none: nothing here lies on one.
    let line = "const float bias = lerp ( # , 0.0 , placedOnMinHeight ) ;";
    let both = pictures.windows(line.split(' ').count()).filter_map(|own| find(own, line));
    let [track, picture] = both.map(|own| own[0]).collect::<Vec<_>>().try_into().ok()?;
    let [high, plate] = find(plates, "cHigherDepthBias ) ? # : # )")?.try_into().ok()?;
    let street = find(streets, "output . PositionWS , # * cDepthBiasFactor ) ;")?[0];
    let least = find(
        functions,
        "float bias = depthBias / max ( # , dot ( float3 ( 0 , 1 , 0 ) , dir ) ) ;",
    )?[0];
    let most = find(functions, "positionWS - min ( depthBias / camDist , # ) * camDir")?[0];
    let [picture, track, street] = [picture, track, street].map(|own| own * factor);
    Some(Pulls {
        picture,
        track,
        street,
        plate,
        high,
        ocean: None,
        least_down: Some(least),
        most: Some(most),
    })
}

/// cDepthBiasFactor of the ordinary view: the number that is loaded for it, where the code still stores it so.
fn factor(program: &Program, which: Which) -> Option<f64> {
    let (load, stored) = match which {
        // movss xmm15, [1.0]; and, if the switch is off, that goes to +0xec.
        Which::Anno1800 => (
            (0x1_41E6_7997, "f3 44 0f 10 3d ?? ?? ?? ?? 49 8b 80 60 4d 00 00", 9),
            (0x1_41E6_8600, "f6 c1 01 74 09 f3 44 0f 10 3d ?? ?? ?? ?? f3 44 0f 11 bf ec 00 00 00"),
        ),
        // vmovss xmm7, [1.0]; and, where the switch is 0, vblendvps takes xmm7 for +0x7c.
        Which::Anno117 => (
            (0x1_4256_4EF3, "c5 fa 10 3d ?? ?? ?? ?? c5 fa 11 47 58", 8),
            (0x1_4256_6344, "c4 e3 71 4a c7 20 c5 f1 ef c9 c5 fa 11 47 7c"),
        ),
    };
    program.located(stored.0, stored.1)?;
    let (address, code, end) = load;
    Some(loads(program, address, code, [end])?[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_has_its_own_pull() {
        let pictures = words(
            "#ifdef VEHICLE_DECAL\n const float bias = lerp(0.25, 0.0, placedOnMinHeight);\n#else
             const float bias = lerp(3.0, 0.0, placedOnMinHeight);\n#endif",
        );
        let plates = words("MATERIAL_CONSTANT(ModelDecal, cHigherDepthBias) ? 5.0 : 0.5);");
        let streets =
            words("Apply(cameraID, output.Position, output.PositionWS, 4.0 * cDepthBiasFactor);");
        let functions = words(
            "positionWS - min(depthBias / camDist, 0.75) * camDir;
             float bias = depthBias / max(0.125, dot(float3(0,1,0), dir));",
        );
        let own = of_117(&pictures, &plates, &streets, &functions, 2.0).unwrap();
        let own = Pulls { ocean: Some(1.5), ..own };
        let metres = |turn, is_high| own.of(turn, PLATES, is_high).map(|own| own.metres);
        assert_eq!(own.of(Turn::Last, OCEAN, false).map(|own| own.metres), Some(1.5));
        assert_eq!(metres(Turn::Decal, false), Some(6.0));
        assert_eq!(metres(Turn::Tracks, false), Some(0.5));
        assert_eq!(metres(Turn::Street, false), Some(8.0));
        // The factor is not for plates.
        assert_eq!(
            [metres(Turn::OnModels, false), metres(Turn::OnModels, true)],
            [Some(0.5), Some(5.0)]
        );
        assert_eq!([metres(Turn::Baked, false), metres(Turn::Last, false)], [None; 2]);
        assert_eq!((own.least_down, own.most), (Some(0.125), Some(0.75)));
        assert_eq!(of_117(&plates, &plates, &streets, &functions, 2.0), None);
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn the_games_say_how_far() {
        let steam = "C:/Program Files (x86)/Steam/steamapps/common/";
        let of = |name: &str| Pulls::read(&Game::open(format!("{steam}{name}").as_ref()).unwrap());
        let old = Pulls {
            picture: 0.8,
            track: 0.8,
            street: 0.8,
            plate: 0.01,
            high: 0.01,
            ocean: None,
            least_down: None,
            most: None,
        };
        assert_eq!(of("Anno 1800"), Ok(old));
        let new = Pulls {
            picture: 0.2,
            track: 0.002,
            street: 0.2,
            plate: 0.01,
            high: 0.2,
            ocean: Some(0.1),
            least_down: Some(0.1),
            most: Some(0.5),
        };
        assert_eq!(of("Anno 117 - Pax Romana"), Ok(new));
    }
}
