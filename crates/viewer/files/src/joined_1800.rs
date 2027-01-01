//! Which look and turn a piece of Anno 1800 gets from those that touch it: a pier of the docklands,
//! the pathway of the hacienda, a hedge.
//!
//! 0x140d198e0 asks it for a piece that was laid, and once more for each that touches it (from
//! 0x140c18770, which then sets look and turn). Read 2026-12-29; found again by the tags
//! `InfluencedVariationDirection` and `BuildingBlockPool` in the reader 0x14207af50, which fills
//! what it takes. With q the quarters of `Direction` that the piece is turned by:
//! - sides = the sum of 1 << n for each side n that is touched: +X, +Z, -X, -Z of the map
//!   (0x140d1a260 to 0x140d1a2b0: the middles of both sides are less than 0.1 of a tile apart, and
//!   the other is one of `InfluencedByNeighbors`);
//! - with `KeepRotationInBlock` they are told from the piece: ((sides << (4 - q)) | (sides >> q)) & 15
//!   (0x140d19c8d to 0x140d19ccf);
//! - entry number sides of `InfluencedVariationDirection` has a `Direction` and a `Type`. Without
//!   that entry, or of the type `DontCare`, nothing changes (0x140d19cf6, 0x140d19d0c);
//! - `BuildingBlockPool` has a list for each type. The first item with the look that the piece has
//!   counts (0x140d19e74), else one is drawn, each as likely as its `Weight` says, 1 at least
//!   (0x140d19eba, 0x140d19f0f);
//! - q = (`Direction` + the item's `DirectionOffet`) mod 4, but only without `KeepRotationInBlock`,
//!   on square ground and for no `Single` (0x140d19fa5 to 0x140d19fe6).
//!
//! Used for "Lay out its modules". Who touches whom is asked by the one who lays them.
use std::collections::HashMap;

use crate::cfg::Node;
use crate::ships::is_on;

const NOTHING: &str = "dontcare";
const ALONE: &str = "single";

/// One look that a piece of some type may have.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Item {
    /// `DirectionOffet`, as the game spells it, in quarters.
    turned: i32,
    look: usize,
    weight: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Joined {
    /// `InfluencedVariationDirection`: quarters and type, by the sides that are touched.
    sides: Vec<(i32, String)>,
    /// `BuildingBlockPool`, by the types.
    pools: HashMap<String, Vec<Item>>,
    /// `KeepRotationInBlock`.
    keeps: bool,
}

fn number(own: &Node, name: &str) -> i32 {
    own.value(name).trim().parse().unwrap_or(0)
}

impl Joined {
    pub(crate) fn of(building: &Node) -> Self {
        let sides = building.child("influencedvariationdirection");
        let sides = sides.into_iter().flat_map(|own| &own.children).map(|own| {
            let kind = own.value("type").trim().to_lowercase();
            let kind = if kind.is_empty() { NOTHING.to_owned() } else { kind };
            (number(own, "direction"), kind)
        });
        let pools = building.child("buildingblockpool");
        let pools = pools.into_iter().flat_map(|own| &own.children).map(|own| {
            let items = own.child("pool").into_iter().flat_map(|own| &own.children);
            let items = items.map(|own| Item {
                turned: number(own, "directionoffet"),
                look: usize::try_from(number(own, "variation")).unwrap_or(0),
                weight: number(own, "weight"),
            });
            (own.name.clone(), items.collect())
        });
        Self {
            sides: sides.collect(),
            pools: pools.collect(),
            keeps: is_on(building, "keeprotationinblock"),
        }
    }

    /// See `Built::joins`.
    pub(crate) fn joins(
        &self,
        sides: u8,
        look: usize,
        quarters: u8,
        is_square: bool,
        mut draw: impl FnMut(u32) -> u32,
    ) -> Option<(usize, u8)> {
        let (sides, quarters) = (u32::from(sides & 15), quarters & 3);
        let its = ((sides << (4 - quarters)) | (sides >> quarters)) & 15;
        let (turned, kind) = self.sides.get(if self.keeps { its } else { sides } as usize)?;
        let pool = self.pools.get(kind).filter(|own| kind != NOTHING && !own.is_empty())?;
        let own = pool.iter().find(|own| own.look == look).or_else(|| {
            let weight = |own: &Item| own.weight.max(1) as u32;
            let mut left = draw(pool.iter().map(weight).sum());
            pool.iter().find(|own| {
                let is_it = left < weight(own);
                left = left.saturating_sub(weight(own));
                is_it
            })
        })?;
        let turns = !self.keeps && is_square && kind != ALONE;
        let turned = (turned + own.turned).rem_euclid(4) as u8;
        let found = (own.look, if turns { turned } else { quarters });
        (found != (look, quarters)).then_some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(look: usize, turned: i32, weight: i32) -> Item {
        Item { turned, look, weight }
    }

    fn joined(pools: &[(&str, Vec<Item>)], sides: &[(i32, &str)], keeps: bool) -> Joined {
        Joined {
            sides: sides.iter().map(|own| (own.0, own.1.to_owned())).collect(),
            pools: pools.iter().map(|own| (own.0.to_owned(), own.1.clone())).collect(),
            keeps,
        }
    }

    #[test]
    fn the_sides_name_look_and_turn() {
        let pools = [
            ("mid", vec![item(0, 0, 0), item(5, 2, 3)]),
            ("corner", vec![item(1, 1, 0)]),
            ("single", vec![item(2, 1, 0)]),
        ];
        let sides = [(0, NOTHING), (3, "mid"), (3, "corner"), (1, "single"), (0, "end")];
        let own = joined(&pools, &sides, false);
        let none = |_: u32| -> u32 { panic!("nothing is drawn here") };
        // Its look is in the list: it keeps it, with the turn of that item.
        assert_eq!(own.joins(1, 0, 0, true, none), Some((0, 3)));
        assert_eq!(own.joins(1, 5, 0, true, none), Some((5, 1)));
        assert_eq!(own.joins(1, 0, 3, true, none), None);
        // Ground that is not square keeps its turn, and so does what stands alone.
        assert_eq!(own.joins(1, 0, 2, false, none), None);
        assert_eq!(own.joins(3, 0, 2, true, |_| 0), Some((2, 2)));
        assert_eq!(own.joins(2, 0, 0, true, |_| 0), Some((1, 0)));
        // One of 1 and one of 3: four numbers to draw from.
        let drawn = [0, 1, 3].map(|at| {
            own.joins(1, 9, 0, true, |many| {
                assert_eq!(many, 4);
                at
            })
        });
        assert_eq!(drawn, [Some((0, 3)), Some((5, 1)), Some((5, 1))]);
        // Nothing asked for, a type without a list, no such entry.
        assert_eq!([0, 4, 5].map(|sides| own.joins(sides, 0, 0, true, none)), [None; 3]);
    }

    #[test]
    fn what_keeps_its_turn_looks_from_itself() {
        let sides: Vec<_> =
            (0..16).map(|own| (0, if own == 1 { "end" } else { NOTHING })).collect();
        let own = joined(&[("end", vec![item(4, 0, 0)])], &sides, true);
        // Turned by q quarters, its own +X is side q of the map.
        for quarters in 0..4_u8 {
            for side in 0..4_u8 {
                let found = own.joins(1 << side, 0, quarters, true, |_| 0);
                assert_eq!(found, (side == quarters).then_some((4, quarters)));
            }
        }
    }
}
