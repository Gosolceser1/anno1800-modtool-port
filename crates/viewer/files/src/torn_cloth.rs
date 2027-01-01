//! What damage does to cloth, in each game by its own shader (PROVEN in ClothShading of both `cloth.fx`): AddDamageRGB
//! and AddDamageAlpha. The holes are where the picture of the cloth is thin. Its shadow has none of them (psClothShadow
//! of Anno 117, psShadow of Anno 1800). The damage itself: 255 steps in Anno 1800 (0x140cedef0, 0x141c913ec), 15 in Anno
//! 117 (`hurt`).
use crate::casters::CLOTH as FILE;
use crate::game::{Game, Which};
use crate::shadow::{find, words};

/// What shows it, as a material names it.
pub const EFFECT: &str = "cloth.fx";
/// What is added to the damage twice, and what is taken away after that.
const DARKER: &str =
    "clamp ( alpha , 0 , damage + # ) ; l / = damage + # ; l = saturate ( l - # ) ;";
/// And what more is left than the alpha test asks for: in Anno 1800 that is a number of the material.
const THINNER_1800: &str = "damage = saturate ( damage - cAlphaRef - # ) ;";
const THINNER_117: &str = "damage = saturate ( damage - MATERIAL_ALPHA_REF - # ) ;";

/// The numbers of both, in this order.
pub fn read(game: &Game) -> Result<[f64; 4], String> {
    let text = words(&String::from_utf8_lossy(&game.bytes(FILE)?));
    numbers(game.which, &text)
        .ok_or_else(|| format!("NOT FOUND: what damage does to cloth ({FILE})"))
}

fn numbers(which: Which, text: &[String]) -> Option<[f64; 4]> {
    let thinner = match which {
        Which::Anno1800 => THINNER_1800,
        Which::Anno117 => THINNER_117,
    };
    [find(text, DARKER)?, find(text, thinner)?].concat().try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_says_the_numbers() {
        let text =
            "l = clamp(alpha, 0, damage + 0.5);\n l /= damage + 0.25; l = saturate(l - 0.125);
            damage = saturate(damage - MATERIAL_ALPHA_REF - 2.0);";
        assert_eq!(numbers(Which::Anno117, &words(text)), Some([0.5, 0.25, 0.125, 2.0]));
        // The other game has another limit there.
        assert_eq!(numbers(Which::Anno1800, &words(text)), None);
        let text = text.replace("MATERIAL_ALPHA_REF", "cAlphaRef");
        assert_eq!(numbers(Which::Anno1800, &words(&text)), Some([0.5, 0.25, 0.125, 2.0]));
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn both_games_have_their_own() {
        let of = |folder: &str| {
            let steam = "C:/Program Files (x86)/Steam/steamapps/common/";
            read(&Game::open(format!("{steam}{folder}").as_ref()).unwrap()).unwrap()
        };
        assert_eq!(of("Anno 117 - Pax Romana"), [0.3, 0.01, 0.75, 0.05]);
        assert_eq!(of("Anno 1800"), [0.3, 0.01, 0.75, 0.05]);
    }
}
