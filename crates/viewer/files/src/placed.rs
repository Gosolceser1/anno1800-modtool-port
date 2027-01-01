//! What Anno 1800 tells its render engine about an object that stands on an island: its condition bits.
//!
//! RenderConditionIDs of properties.xml numbers them from 1; the exe raises bit number - 1 (0x141b4fa14 to 0x141b4fa1d
//! from the global settings +0x834, 0x141b4fa44 from +0x838). That function changes the ground decal of an object:
//! from GroundDecalDefault to GroundDecalVariation and back, and an object with none of them gets the first. The files
//! of the islands have that one up on all 29,124 objects that have any.
//!
//! PROVEN: an object begins with the first of them up. The constructor sets it (0x1410640fb), and so does the loader for
//! one that has neither (0x141067777 to 0x141067799). What is shown alone here begins as such an object does.
use crate::cfg::Node;
use crate::game::{Game, Which};

const NUMBERS: &str = "RenderConditionIDs";
const DECAL: &str = "grounddecaldefault";
/// What it has instead, or when it is a ruin.
const OTHERS: [&str; 2] = ["grounddecalvariation", RUIN];
const RUIN: &str = "ruin";

/// Those numbers out of the *text*.
fn numbers(text: &str) -> Option<Node> {
    let inside = text.split_once(&format!("<{NUMBERS}>"))?.1;
    Some(Node::read(inside.split_once(&format!("</{NUMBERS}>"))?.0))
}

pub(crate) fn bit(numbers: &Node, name: &str) -> Option<u32> {
    let number: u32 = numbers.value(name).parse().ok()?;
    1_u32.checked_shl(number.checked_sub(1)?)
}

/// Those numbers of Anno 117: most stand in properties.xml, two in assets.xml.
pub(crate) fn numbers_of(game: &Game) -> Result<Vec<Node>, String> {
    let from = crate::catalogue::sources(game.which);
    let mut found = Vec::new();
    for name in [from.properties, from.assets] {
        found.extend(numbers(&String::from_utf8_lossy(&game.together(name)?)));
    }
    Ok(found)
}

/// `Play::placed` and `Play::fates`. Err: NOT FOUND, then an object has none up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placed {
    pub placed: u32,
    pub fates: u32,
    /// The one of them that a ruin has up too: 0x140cf05f0 to 0x140cf060c raises it (read 2026-12-27).
    pub ruin: u32,
}

pub(crate) fn read(game: &Game) -> Result<Placed, String> {
    if game.which == Which::Anno117 {
        // What a building shows by its health: `health_117`. A ruin has its own bit there (0x14375fe70), but no shipped
        // .cfg of a building waits for it: in all 162 that do, it is a rod or an axe in somebody's hand, as
        // 0x8000000 is a broom. OPEN: the bits of an object that burns.
        return Ok(Placed::default());
    }
    let name = crate::catalogue::sources(game.which).properties;
    let bytes = game.bytes(name)?;
    let found = numbers(&String::from_utf8_lossy(&bytes));
    let found = found.ok_or_else(|| format!("{NUMBERS} in {name}"))?;
    let own = |name: &str| bit(&found, name).ok_or_else(|| format!("{NUMBERS}/{name}"));
    let placed = own(DECAL)?;
    let mut fates = placed;
    for name in OTHERS {
        fates |= own(name)?;
    }
    Ok(Placed { placed, fates, ruin: own(RUIN)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_begin_with_one() {
        let text = "<Name>RenderConditionIDs</Name><RenderConditionIDs><Ruin>26</Ruin>\
                    <GroundDecalDefault>28</GroundDecalDefault></RenderConditionIDs>";
        let own = numbers(text).unwrap();
        assert_eq!([bit(&own, DECAL), bit(&own, "ruin")], [Some(1 << 27), Some(1 << 25)]);
        assert_eq!(bit(&own, OTHERS[0]), None);
    }
}
