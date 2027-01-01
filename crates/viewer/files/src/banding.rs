//! The noise of both games against steps of colour (FixBanding); it is the picture of `shadow_parts::noise`.
//! Anno 1800, posteffect_aa_bloom.fx: after the tone map the shader adds `(noise * 2 - 1) / 128` to the colour of the
//! screen, from the second level of Shader on (`#if (SHADER_QUALITY >= 1)`). The twin of app/banding_1800.py.
//! Anno 117, tonemap.fxh: Tonemap ends with it, in every quality, and adds a 512th in linear light; composite.fx turns
//! that into the colour of the screen afterwards.
use crate::game::{Game, Which};
use crate::quality;
use crate::shadow::{find, words};

const EFFECT: &str = "data/shaders/fx/posteffect_aa_bloom.fx";
const FILE_117: &str = "data/shaders/include/tonemap.fxh";

/// The most that the noise adds or takes away. None: not found.
pub fn strength(game: &Game) -> Option<f64> {
    if game.which == Which::Anno117 {
        return said_117(&String::from_utf8_lossy(&game.bytes(FILE_117).ok()?));
    }
    let text = String::from_utf8_lossy(&game.bytes(EFFECT).ok()?).into_owned();
    if quality::shader_is_below(&words(&text))? { Some(0.0) } else { said(&text) }
}

fn said_117(text: &str) -> Option<f64> {
    let words = words(text);
    find(&words, "FixBanding ( color , screenPos ) ;")?;
    find(&words, "color . rgb + = ( ( noise * 2 - 1 ) / scale ) * color . a ;")?;
    let scale = *find(&words, "const float scale = # ;")?.first()?;
    (scale > 0.0).then_some(1.0 / scale)
}

fn said(text: &str) -> Option<f64> {
    let divisor = *find(&words(text), "( noise * 2 - 1 ) / #")?.first()?;
    (divisor > 0.0).then_some(1.0 / divisor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strength_is_one_over_the_divisor() {
        assert_eq!(said("color += (noise * 2 - 1) / 64.0;"), Some(1.0 / 64.0));
        assert_eq!(said("// (noise * 2 - 1) / 64.0"), None);
        assert_eq!(said("color += (noise * 2 - 1) / 0;"), None);
    }

    #[test]
    fn anno_117_names_the_divisor() {
        let text = "const float scale = 256.0; color.rgb += ((noise * 2 - 1) / scale) * color.a; }\n\
                    float4 Tonemap() { FixBanding(color, screenPos); }";
        assert_eq!(said_117(text), Some(1.0 / 256.0));
        assert_eq!(said_117(&text.replace("FixBanding(", "// FixBanding(")), None);
        assert_eq!(said_117(&text.replace("256.0", "0")), None);
    }

    #[test]
    #[ignore = "needs the installed game: ANNO_117"]
    fn the_noise_of_anno_117_is_there() {
        let game = Game::open(std::env::var_os("ANNO_117").unwrap().as_ref()).unwrap();
        let strength = strength(&game).unwrap();
        let noise = crate::shadow_parts::noise(&game).unwrap();
        println!("1 / {} of the light, noise of {:?}", 1.0 / strength, noise.size);
        assert!(strength > 0.0 && strength < 0.01);
        let code =
            String::from_utf8_lossy(&game.bytes("data/shaders/include/constants.fxh").unwrap())
                .into_owned();
        let side = find(&words(&code), "BLUE_NOISE_TEX_SIZE #").unwrap()[0] as i32;
        assert_eq!(noise.size, [side; 2]);
    }
}
