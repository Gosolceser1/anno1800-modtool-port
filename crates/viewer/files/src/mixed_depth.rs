//! Which effects of Anno 1800 write their depth although something behind them shows: the first pass of a model takes
//! its second block of states for that, and that says it. In Anno 117 what is seen through is drawn by effects of its
//! own, whose blocks say FALSE.
use std::collections::BTreeSet;

use crate::game::{Game, Which};
use crate::shadow::words;

const EFFECTS: &str = "data/shaders/fx/";
const MODEL: &str = "data/shaders/fx/model_";
/// The blocks that an effect does not write itself stand there.
const SHARED: &str = "data/shaders/include/model_common.fxh";

/// Their file names. Err: the shared blocks were NOT FOUND.
pub fn read(game: &Game) -> Result<BTreeSet<String>, String> {
    if game.which != Which::Anno1800 {
        return Ok(BTreeSet::new());
    }
    let shared = words(&String::from_utf8_lossy(&game.bytes(SHARED)?));
    let all = game.all(|name| name.starts_with(MODEL) && name.ends_with(".fx"));
    let writes = all.into_iter().filter_map(|(name, text)| {
        let text = words(&String::from_utf8_lossy(&text.ok()?));
        writes_depth(&text, &shared).then(|| name.trim_start_matches(EFFECTS).to_owned())
    });
    Ok(writes.collect())
}

/// Nothing is taken for granted: the block has to say so.
fn writes_depth(effect: &[String], shared: &[String]) -> bool {
    let second =
        effect.windows(6).find(|own| own[0] == "SetStateBlock" && own[3] == "," && own[4] == "1");
    let Some(name) = second.map(|own| own[2].as_str()) else { return false };
    let block = |text: &[String]| {
        let first =
            text.windows(2).position(|own| own[0] == "renderstateblock" && own[1] == name)?;
        let own = text[first..].split(|own| own == "}").next()?;
        Some(own.windows(3).any(|own| own[0] == "ZWriteEnable" && own[2] == "TRUE"))
    };
    block(effect).or_else(|| block(shared)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHARED: &str = "renderstateblock sbSolid { ZWriteEnable = TRUE; }
        renderstateblock sbMixed { ZFunc = LESS_EQUAL; ZWriteEnable = TRUE; }";

    #[test]
    fn the_second_block_says_it() {
        let asked = |text: &str| writes_depth(&words(text), &words(SHARED));
        let pass = "pass p0 { SetStateBlock(sbSolid, 0); SetStateBlock(sbMixed, 1); }";
        assert!(asked(pass));
        assert!(!asked(&format!("renderstateblock sbMixed {{ ZWriteEnable = FALSE; }} {pass}")));
        assert!(!asked(&format!("renderstateblock sbMixed {{ CullMode = NONE; }} {pass}")));
        assert!(!asked("pass p0 { SetStateBlock(sbSolid); }"));
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn the_games_say_it() {
        let of = |folder: &str| read(&Game::open(folder.as_ref()).unwrap()).unwrap();
        let steam = "C:/Program Files (x86)/Steam/steamapps/common/";
        let own: Vec<String> = of(&format!("{steam}Anno 1800")).into_iter().collect();
        assert_eq!(
            own,
            ["icon", "impostor", "lowpoly", "pbr", "planet_water", "vertex_anim", "water"]
                .map(|own| format!("model_{own}.fx"))
        );
        assert!(of(&format!("{steam}Anno 117 - Pax Romana")).is_empty());
    }
}
