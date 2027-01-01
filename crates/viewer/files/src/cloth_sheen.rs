//! The sheen of cloth: along its surface its own colour fades into cRimColor, in both games by the cloth.fx of each.
//! Not where Anno 117's cloth is metal; that of Anno 1800 does not ask.
use crate::game::{Game, Which};
use crate::shadow::{find, words};

const FILE: &str = "data/shaders/fx/cloth.fx";
const SEEN: &str =
    "float fresnel = saturate ( 1 - abs ( dot ( input . NormalWS , viewVecWS ) ) ) ;";
const METAL: &str = "rimIntensity * = 1.0 - metallic ;";

/// The power and the share that it has at the edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheen {
    pub power: f64,
    pub share: f64,
    /// Metal has none.
    pub spares_metal: bool,
}

pub fn read(game: &Game) -> Result<Sheen, String> {
    let text = words(&String::from_utf8_lossy(&game.bytes(FILE)?));
    numbers(&text, game.which).ok_or_else(|| format!("NOT FOUND: the sheen of cloth ({FILE})"))
}

fn numbers(text: &[String], which: Which) -> Option<Sheen> {
    let (power, spares_metal) = match which {
        Which::Anno1800 => ("fresnel = AbsPow ( fresnel , # ) * # ;", false),
        Which::Anno117 => ("fresnel = Pow# ( fresnel ) * # ;", true),
    };
    find(text, SEEN)?;
    if spares_metal {
        find(text, METAL)?;
    }
    let [power, share] = find(text, power)?.try_into().ok()?;
    Some(Sheen { power, share, spares_metal })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_shader_says_its_numbers() {
        let seen = "float fresnel = saturate(1 - abs(dot(input.NormalWS, viewVecWS)));";
        let old = words(&format!("{seen} fresnel = AbsPow(fresnel, 3) * 0.25;"));
        let own = Sheen { power: 3.0, share: 0.25, spares_metal: false };
        assert_eq!(numbers(&old, Which::Anno1800), Some(own));
        assert_eq!(numbers(&old, Which::Anno117), None);
        let new = words(&format!(
            "rimIntensity *= 1.0 - metallic; {seen} fresnel = Pow3(fresnel) * 0.25;"
        ));
        assert_eq!(numbers(&new, Which::Anno117), Some(Sheen { spares_metal: true, ..own }));
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn both_games_have_it() {
        for (folder, spares_metal) in [("Anno 117 - Pax Romana", true), ("Anno 1800", false)] {
            let steam = "C:/Program Files (x86)/Steam/steamapps/common/";
            let game = Game::open(format!("{steam}{folder}").as_ref()).unwrap();
            assert_eq!(read(&game), Ok(Sheen { power: 4.0, share: 0.5, spares_metal }));
        }
    }
}
