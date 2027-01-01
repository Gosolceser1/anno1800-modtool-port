//! Which pictures of a material a game reads without its sharpness at a slant: with cLinearWrapSampler in place of
//! cAnisoWrapSampler. The shader sources say it where they read them; each game's own.
use std::collections::BTreeSet;

use crate::game::{Game, Which};
use crate::shadow::words;

const SHARP: &str = "cAnisoWrapSampler";
const PLAIN: &str = "cLinearWrapSampler";
const FILES: [&str; 3] = [
    "data/shaders/include/functions_pbr.fxh",
    "data/shaders/include/model_common.fxh",
    "data/shaders/include/functions_terrain.fxh",
];

/// The place of the picture in the shader of the scene, and what the game calls it where it reads it.
const OF_1800: [(&str, &str); 4] = [
    ("u_mr_map", "cModelMetallicTex"),
    ("u_ao_map", "cSeparateAOTex"),
    ("u_night_glow_map", "cNightGlowMap"),
    ("u_stone_ice", "subSurfaceTex"),
];
/// The heights fade a surface so; its relief reads them sharply (model_common.fxh, heightMapIndex).
const OF_117: [(&str, &str); 13] = [
    ("u_mr_map", "modelMetallicTexIndex"),
    ("u_night_glow_map", "nightGlowMapIndex"),
    ("u_alpha_fade", "cAlphaTex"),
    ("u_height_fade", "cHeightMap"),
    ("u_splat_map", "cModelSplatMap"),
    ("u_splat_r", "cModelSplatDiffTexR"),
    ("u_splat_g", "cModelSplatDiffTexG"),
    ("u_splat_b", "cModelSplatDiffTexB"),
    ("u_splat_a", "cModelSplatDiffTexA"),
    ("u_splat_n_r", "cModelSplatNormalTexR"),
    ("u_splat_n_g", "cModelSplatNormalTexG"),
    ("u_splat_n_b", "cModelSplatNormalTexB"),
    ("u_splat_n_a", "cModelSplatNormalTexA"),
];

/// The places of those pictures. Err: one that the game reads in no way that is known; it keeps its sharpness.
pub fn read(game: &Game) -> Result<BTreeSet<&'static str>, String> {
    let mut all = Vec::new();
    for file in FILES {
        all.extend(words(&String::from_utf8_lossy(&game.bytes(file)?)));
    }
    let known: &[_] = match game.which {
        Which::Anno1800 => &OF_1800,
        Which::Anno117 => &OF_117,
    };
    plain(&all, known)
}

fn plain(all: &[String], known: &[(&'static str, &str)]) -> Result<BTreeSet<&'static str>, String> {
    let mut found = BTreeSet::new();
    for &(place, name) in known {
        // In one call the picture comes first, then how it is read.
        let ways = all.iter().enumerate().filter(|own| own.1 == name).filter_map(|(at, _)| {
            let call = all[at + 1..].iter().take_while(|own| *own != ";" && *own != name);
            call.map(String::as_str).find(|own| own.ends_with("Sampler"))
        });
        let ways: BTreeSet<&str> = ways.collect();
        match (ways.contains(PLAIN), ways.contains(SHARP)) {
            (true, false) => drop(found.insert(place)),
            (false, true) | (true, true) => {}
            (false, false) => return Err(format!("how {name} is read")),
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_never_read_sharply_is_plain() {
        let text = "a = S ( cOne , cLinearWrapSampler , uv ) ; b = S ( X ( M , cTwo ) , cAnisoWrapSampler , uv ) ; \
                    c = S ( cThree , cLinearWrapSampler , uv ) ; d = S ( cThree , cAnisoWrapSampler , uv ) ;";
        let all = words(text);
        let known = [("one", "cOne"), ("two", "cTwo"), ("three", "cThree")];
        assert_eq!(plain(&all, &known), Ok(BTreeSet::from(["one"])));
        assert!(plain(&all, &[("four", "cFour")]).is_err());
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn each_game_says_it_of_its_own() {
        for (name, count) in [("ANNO_1800", OF_1800.len()), ("ANNO_117", OF_117.len())] {
            let Ok(folder) = std::env::var(name) else { continue };
            let game = Game::open(std::path::Path::new(&folder)).unwrap();
            assert_eq!(read(&game).map(|own| own.len()), Ok(count), "{name}");
        }
    }
}
