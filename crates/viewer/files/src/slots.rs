//! The buildings of Anno 1800 that stand on a slot of an island: in the bed of a river or at the cliff of a mine. Their
//! asset names a `Slot/SlotType`.
//!
//! The shape of a slot is in no file of the building. So a part that stands on uneven ground (UNEVENTERRAIN_TRANSFORM)
//! keeps the height that its file has: the viewer's own choice (app/terrain_adapt.py).
use std::collections::HashSet;

use crate::catalogue::sources;
use crate::game::{Game, Which};
use crate::variants::{cfgs, key};

#[derive(Debug, Default)]
pub struct Slots(HashSet<String>);

fn has_slot(asset: &str) -> bool {
    let own = asset.split_once("<Slot>").and_then(|own| own.1.split_once("</Slot>"));
    let kind = own.and_then(|own| own.0.split_once("<SlotType>")?.1.split_once('<'));
    kind.is_some_and(|own| !own.0.trim().is_empty())
}

impl Slots {
    pub fn read(game: &Game) -> Result<Self, String> {
        if game.which != Which::Anno1800 {
            return Ok(Self::default());
        }
        let assets = game.together(sources(game.which).assets)?;
        Ok(Self::of(&String::from_utf8_lossy(&assets)))
    }

    fn of(assets: &str) -> Self {
        Self(assets.split("</Asset>").filter(|own| has_slot(own)).flat_map(cfgs).collect())
    }

    pub fn has(&self, cfg: &str) -> bool {
        self.0.contains(&key(cfg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_belongs_to_the_files_of_its_asset() {
        let own = Slots::of(
            "<Asset><Slot><SlotType>RiverSlot</SlotType></Slot><Filename>data/a/x.cfg</Filename></Asset>\
             <Asset><Slot /><Filename>data/a/y.cfg</Filename></Asset>\
             <Asset><Slot><SlotType></SlotType></Slot><Filename>data/a/z.cfg</Filename></Asset>",
        );
        assert!(own.has("data\\A\\x.cfg"));
        assert!(!own.has("data/a/y.cfg") && !own.has("data/a/z.cfg"));
    }

    /// ANNO_1800: the folder of the game. What the slot changes of the buildings that have one.
    #[test]
    #[ignore = "needs the game"]
    fn the_buildings_on_slots() {
        let game = Game::open(std::path::Path::new(&std::env::var("ANNO_1800").unwrap())).unwrap();
        let slots = Slots::read(&game).unwrap();
        let all = game.names().filter(|own| own.ends_with(".cfg") && slots.has(own));
        let mut all: Vec<String> = all.map(String::from).collect();
        all.sort();
        println!("{} files with a slot", all.len());
        for cfg in all {
            let of = |ground| {
                let wish = crate::parts::Wish {
                    play: Default::default(),
                    variant: 0,
                    ground,
                    random: &|| 1,
                };
                let own = crate::parts::whole(&cfg, &Default::default(), &wish, &game).all;
                own.iter().map(|own| (own.mesh.clone(), own.place.position[1])).collect::<Vec<_>>()
            };
            let (low, high) = (of(0.0), of(1.0));
            let goes = low.iter().zip(&high).filter(|own| (own.1.1 - own.0.1 - 1.0).abs() < 1e-6);
            let goes: Vec<_> = goes.map(|own| own.0).filter(|own| own.1.abs() > 0.05).collect();
            if !goes.is_empty() {
                let first = goes.iter().max_by(|one, other| one.1.abs().total_cmp(&other.1.abs()));
                println!("{cfg}: {} of {} away from the ground, {first:?}", goes.len(), low.len());
            }
        }
    }
}
