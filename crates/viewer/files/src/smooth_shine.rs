//! How many normals of its normal map a pixel takes, so that small highlights do not flicker (SHADER_AA_SAMPLES, in the
//! effects that define ENABLE_SHADER_AA). In Anno 1800 the level of Shader says it, in Anno 117 the level of Lighting,
//! and there one is enough while TAA smooths the picture. Where they lie in the pixel, and what their spread takes from
//! the gloss, is in the shaders (defines.fxh, functions.fxh ResolveShaderAANormal).
use crate::game::{Game, Which};
use crate::occlusion::lighting;
use crate::operands::written;
use crate::program::Program;
use crate::quality;
use crate::shadow::{find, words};

const PLACES: &str = "data/shaders/include/defines.fxh";
const SPREAD: &str = "data/shaders/include/functions.fxh";

type Code = (u64, &'static str);

/// 1 << min(level, 2).
const COUNT_1800: Code = (0x1_41E9_8777, "b9????????3bd90f42cbbb????????d3e3488d15");
/// What the levels of Lighting store at +0x148 (0x14a1e7bf0): the two best, the second, the lowest.
const BEST_117: Code = (0x1_4A1E_7C54, "4183e8010f84????????c78148010000????????c781c8010000");
const SECOND_117: Code = (0x1_4A1E_7D00, "c6814301000001c78148010000????????c781c8010000");
const LOWEST_117: Code = (0x1_4A1E_7D49, "c78148010000????????c68198010000??c681fc");
/// And after that, where the level of Anti-Aliasing is 0.
const TAA_117: Code = (0x1_4A1E_7D88, "83796c00750cc78148010000????????eb07c681450100");

#[derive(Clone, Debug, PartialEq)]
pub struct SmoothShine {
    /// Where the normals are taken: pixels to the right and down from the middle of the pixel.
    pub places: Vec<[f64; 2]>,
    /// What their mean spread is raised to: the pixel is at least so rough.
    pub exponent: f64,
}

impl SmoothShine {
    pub(crate) fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let count = match game.which {
            Which::Anno1800 => count_1800(&program),
            Which::Anno117 => count_117(&program),
        };
        let count = count.ok_or("how many normals a pixel takes for its shine, in the exe")?;
        let text = |file| Ok::<_, String>(words(&String::from_utf8_lossy(&game.bytes(file)?)));
        let places = places(&text(PLACES)?, count);
        let spread = find(&text(SPREAD)?, "roughness = AbsPow ( roughness , # )");
        Ok(Self {
            places: places
                .ok_or_else(|| format!("where {count} normals of a pixel lie, in {PLACES}"))?,
            exponent: spread
                .ok_or_else(|| format!("what the spread of normals does, in {SPREAD}"))?[0],
        })
    }
}

fn count_1800(program: &Program) -> Option<u32> {
    let [most, first] =
        written(program, COUNT_1800.0, COUNT_1800.1, [1, 11])?.map(u32::from_le_bytes);
    let level = quality::level(Which::Anno1800, "Shader").and_then(|own| u32::try_from(own).ok());
    first.checked_shl(level.unwrap_or(most).min(most))
}

fn count_117(program: &Program) -> Option<u32> {
    let ((place, code), at) = match lighting(Which::Anno117) {
        _ if quality::level(Which::Anno117, "AA") == Some(0) => (TAA_117, 12),
        0 => (LOWEST_117, 6),
        1 => (SECOND_117, 13),
        _ => (BEST_117, 16),
    };
    written(program, place, code, [at]).map(|[own]| u32::from_le_bytes(own))
}

/// `shaderAAOffsets, float2, count) float2(-0.125, -0.375), ...`
fn places(words: &[String], count: u32) -> Option<Vec<[f64; 2]>> {
    let count = count.to_string();
    let before = ["shaderAAOffsets", ",", "float2", ",", &count, ")"];
    let begins = words.windows(before.len()).position(|own| own.iter().eq(before))? + before.len();
    let end = words[begins..].iter().position(|own| own == ";")?;
    let list = words[begins..begins + end].concat();
    let own = list.split("float2(").skip(1).map(|own| {
        let (right, down) = own.split_once(')')?.0.split_once(',')?;
        Some([right.parse().ok()?, down.parse().ok()?])
    });
    own.collect::<Option<Vec<_>>>().filter(|own| own.len().to_string() == count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_places_of_the_right_number() {
        let own = words(
            "#if SHADER_AA_SAMPLES == 1\nCONST_ARRAY_BEGIN(shaderAAOffsets, float2, 1)\n\tfloat2(0.0, 0.0)\n\
             CONST_ARRAY_END;\n#endif\nCONST_ARRAY_BEGIN(shaderAAOffsets, float2, 2) // two\n\
             \tfloat2(0.25, -0.5), float2(-0.25, .5)\nCONST_ARRAY_END;",
        );
        assert_eq!(places(&own, 1), Some(vec![[0.0; 2]]));
        assert_eq!(places(&own, 2), Some(vec![[0.25, -0.5], [-0.25, 0.5]]));
        assert_eq!(places(&own, 4), None);
    }

    /// `ANNO_GAMES`: folders with a game, `;` between them.
    #[test]
    #[ignore = "needs the games"]
    fn the_levels_of_the_shine() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let is_117 = game.which == Which::Anno117;
            let at = |levels: &[(&str, usize)]| {
                quality::takes(
                    game.which,
                    levels.iter().map(|own| (own.0.to_string(), own.1)).collect(),
                );
                SmoothShine::read(&game).unwrap()
            };
            let name = if is_117 { "Lighting" } else { "Shader" };
            let own = [0, 1, 2, 3].map(|level| at(&[(name, level), ("AA", 2)]).places.len());
            assert_eq!(own, [1, 2, 4, 4]);
            let best = at(&[]);
            assert_eq!(
                (best.places[0], best.places.len(), best.exponent),
                ([-0.125, -0.375], 4, 0.4)
            );
            assert_eq!(at(&[("AA", 0)]).places.len(), if is_117 { 1 } else { 4 });
            quality::takes(game.which, Vec::new());
        }
    }
}
