//! Anno 117: the skin of the people in portraits (model_skin.fx, skin_blur.fx). The soft light on it is blurred over the
//! picture before the shine is added, and light comes through where it is thin.
use crate::game::Game;
use crate::shader_text::ShaderText;
use crate::shadow::{find, words};

const SKIN: &str = "data/shaders/fx/model_skin.fx";
const BLUR: &str = "data/shaders/fx/skin_blur.fx";
const RANDOM: &str = "data/shaders/include/functions_random.fxh";

#[derive(Clone, Debug, PartialEq)]
pub struct SkinRules {
    /// How far the blur reaches, for a picture of `height` dots, and with how many samples to each side.
    pub reach: f64,
    pub samples: f64,
    /// So many of them, the inner ones, are turned by chance.
    pub turned: f64,
    /// What the middle weighs.
    pub middle: f64,
    pub height: f64,
    /// The power that keeps the blur from what lies nearer or farther.
    pub apart: f64,
    /// What comes through: how much wider the sun's shadow is looked for, how far it goes round to the dark side, how
    /// much the normal map counts, and how much redder it gets.
    pub through: [f64; 4],
    /// InterleavedGradientNoise, as GLSL.
    pub noise: String,
}

impl SkinRules {
    pub fn read(game: &Game) -> Result<Self, String> {
        let text =
            |file: &str| Ok::<_, String>(words(&String::from_utf8_lossy(&game.bytes(file)?)));
        let noise = ShaderText::read(game, RANDOM)?.function("InterleavedGradientNoise")?;
        Self::of(&text(SKIN)?, &text(BLUR)?, noise)
            .ok_or_else(|| format!("NOT FOUND: the skin ({SKIN}, {BLUR})"))
    }

    fn of(skin: &[String], blur: &[String], noise: String) -> Option<Self> {
        let one = |text: &[String], pattern: &str| Some(find(text, pattern)?[0]);
        find(blur, "w = Pow2 ( w ) ;")?; // the shape of the blur
        find(blur, "blurDepthFactor = # / posVS . z ;")?;
        let turned = "saturate ( dot ( vertexNormalWS , cLgtDirectionUncapped . xyz ) + # )";
        Some(Self {
            reach: one(blur, "BASE_BLUR_DISTANCE = # ;")?,
            samples: one(blur, "KERNEL_RADIUS = # ;")?,
            turned: one(blur, "INNER_ROTATE_RADIUS = # ;")?,
            middle: one(blur, "CENTER_WEIGHT = # ;")?,
            height: one(blur, "cBackBufferSize . y / # ;")?,
            apart: one(blur, "w = AbsPow ( w , # ) ;")?,
            through: [
                one(skin, "GetShadow ( BRDF_SHADOW_RADIUS * # ,")?,
                one(skin, turned)?,
                one(skin, "sssThickness * # )")?,
                one(skin, "( 1 - sssThickness ) * # )")?,
            ],
            noise,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shaders_say_the_numbers_of_skin() {
        let skin = "const float shadow = GetShadow(BRDF_SHADOW_RADIUS * 5, 16, positionWS);
            a = saturate(dot(vertexNormalWS, cLgtDirectionUncapped.xyz) + 0.2);
            b = lerp(c, d, sssThickness * 0.4); e = AbsPow(f, 1 + (1 - sssThickness) * 7);";
        let blur = "w = AbsPow(w, 32); const float blurDepthFactor = 1.0 / posVS.z; x = cBackBufferSize.y / 720.0;
            BASE_BLUR_DISTANCE = 40.0; CENTER_WEIGHT = 2.0; KERNEL_RADIUS = 6; INNER_ROTATE_RADIUS = 2; w = Pow2(w);";
        let of = |blur: &str| SkinRules::of(&words(skin), &words(blur), String::new());
        let own = of(blur).unwrap();
        assert_eq!((own.reach, own.samples, own.turned, own.middle), (40.0, 6.0, 2.0, 2.0));
        assert_eq!((own.height, own.apart, own.through), (720.0, 32.0, [5.0, 0.2, 0.4, 7.0]));
        assert_eq!(of(&blur.replace("Pow2(w)", "exp(w)")), None);
    }

    #[test]
    #[ignore = "needs the installed game: ANNO_117"]
    fn the_shipped_shaders_have_skin() {
        let game = Game::open(std::env::var("ANNO_117").unwrap().as_ref()).unwrap();
        println!("{:?}", SkinRules::read(&game).unwrap());
    }
}
