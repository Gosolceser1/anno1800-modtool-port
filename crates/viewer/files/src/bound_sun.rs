//! The sun that goes with the camera: the option "Fix Sun Position" of both games when it is off (LightBoundToCamera of
//! engine.ini, bit 2 of the scene's flags, GCF_BOUND_LIGHT in the shaders of Anno 117). It then keeps one side of the
//! camera at every hour, and its height. Each game by its own exe and its own shader.
use crate::daylight::Document;
use crate::game::Which;
use crate::program::Program;
use crate::shadow::find;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bound {
    /// CamYRotOffset2, in radians: by how much the light goes to the left of where the camera looks.
    pub beside: f64,
    /// By how much the sky stands turned against the one that was worked out, about the axis that goes up. None: it
    /// goes with the light.
    pub sky: Option<f64>,
    /// Where the water takes the light from: to the right, up and ahead of the camera; then how far up in the world.
    pub water: [f64; 4],
}

/// The place where the angle is added, and the test of the bit before it.
fn is_there(program: &Program, which: Which) -> bool {
    match which {
        // test byte [rcx+30h],2; je; addss xmm9,[rsi+750h]
        Which::Anno1800 => program.located(0x141E44785, "f64130020f84????????f3440f588e50070000"),
        // test byte [rbx+28h],2; je; vsubss xmm0,xmm8,xmm0; vaddss xmm6,xmm0,[rdi+1F0h]
        Which::Anno117 => {
            program.located(0x14247525E, "f64328020f84????????c5ba5cc0c5fa58b7f0010000")
        }
    }
    .is_some()
}

impl Bound {
    /// *water*: the words of the game's functions_water.fxh. Err: what was not found.
    pub(crate) fn read(
        program: &Program,
        which: Which,
        own: &Document,
        water: &[String],
        sky: Option<f64>,
    ) -> Result<Self, String> {
        if !is_there(program, which) {
            return Err("its place in the exe".into());
        }
        let beside = own.number("camyrotoffset2").ok_or("CamYRotOffset2")?;
        let water = of_water(water).ok_or("GetWaterSunDirectionWS")?;
        Ok(Self { beside, sky, water })
    }
}

fn of_water(words: &[String]) -> Option<[f64; 4]> {
    let from = find(words, "dirVS = normalize ( float3 ( # , # , # ) )")?;
    let up = find(words, "normalize ( dirWS . xyz + float3 ( 0 , # , 0 ) )")?;
    Some([from[0], from[1], from[2], up[0]])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use crate::shadow::words;

    #[test]
    fn the_water_takes_the_light_from_the_right() {
        let own = "float3 dirVS = normalize(float3(1, 0, 1.8)); // from\ndirWS = normalize(dirWS.xyz + float3(0, 1.4, 0));";
        assert_eq!(of_water(&words(own)), Some([1.0, 0.0, 1.8, 1.4]));
        assert_eq!(of_water(&words("float3 dirVS = normalize(float3(1, 0, 1.8));")), None);
    }

    fn told(folder: &str, which: Which, document: &str) -> Bound {
        println!("{document}");
        let game = Game::open(folder.as_ref()).expect("the game is installed");
        assert_eq!(game.which, which);
        let program = Program::open(&game.exe()).expect("its exe");
        let bytes = |path: &str| game.bytes(path).unwrap_or_else(|_| panic!("{path}"));
        let water = bytes("data/shaders/include/functions_water.fxh");
        let own = Document::read(&game, document).expect("the light document");
        Bound::read(&program, which, &own, &words(&String::from_utf8_lossy(&water)), None)
            .expect("all of it")
    }

    #[test]
    #[ignore = "needs the installed games"]
    fn the_games_say_where_the_bound_sun_stands() {
        let folder =
            |variable: &str| std::env::var(variable).unwrap_or_else(|_| panic!("{variable}"));
        let old = told(
            &folder("ANNO_1800"),
            Which::Anno1800,
            "data/config/engine/ambientsettings/local/moderate_01_day_night.xml",
        );
        let new = told(
            &folder("ANNO_117"),
            Which::Anno117,
            "data/base/config/engine/ambientsettings/amb_roman_01.xml",
        );
        // 65 degrees: from behind the viewer; -140: towards them.
        assert!((old.beside.to_degrees() - 65.0).abs() < 0.1, "{old:?}");
        assert!((new.beside.to_degrees() + 140.0).abs() < 0.1, "{new:?}");
        assert!(old.water[0] > 0.0 && new.water[0] > 0.0, "from the right in both");
    }
}
