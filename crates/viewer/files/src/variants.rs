//! Which variant of a building of Anno 117 is seen (`VisibleFlags`; app/variant_flags_117.py).
//!
//! An entry of a .cfg with such bits (read by 0x14a4b6580, +0x30) is there when it shares one with those of the object.
//! A building whose asset has `UseRandomVariationVisibleFlags` (0x1429afa90, +0x5f) raises one of the
//! `UsableVariationVisibleFlags`; the game takes it by the place on the map. How the bits are compared, and that they
//! are 0 without such an asset, was proven in the older exe that Python names, not again in this one.
//!
//! Here nothing stands on a map: the first usable one is seen, the viewer's own choice, and always one that the game
//! could have made. So it is for a file that no asset names, as the inner house of an estate.
use std::collections::HashMap;

use crate::catalogue::sources;
use crate::game::{Game, Which};

const DATASETS: &str = "data/base/config/game/datasets.xml";
const SET: &str = "<Name>VariationVisibleFlag</Name>";
const RANDOM: &str = "<UseRandomVariationVisibleFlags>";
const USABLE: &str = "<UsableVariationVisibleFlags>";

#[derive(Debug, Default)]
pub struct Variants {
    /// The bits of what no asset names.
    first: u32,
    /// By the name of a .cfg behind its first folder: under data/ and shared/ it is the same.
    all: HashMap<String, u32>,
}

/// The text up to the next tag behind *what*, and what follows it.
fn after<'a>(text: &'a str, what: &str) -> Option<(&'a str, &'a str)> {
    let rest = text.split_once(what)?.1;
    let (own, _) = rest.split_once('<')?;
    Some((own.trim(), rest))
}

pub(crate) fn key(cfg: &str) -> String {
    let cfg = cfg.replace('\\', "/").to_lowercase();
    cfg.split_once('/').map_or(String::new(), |own| own.1.into())
}

/// Every .cfg that stands alone in an element.
pub(crate) fn cfgs(text: &str) -> impl Iterator<Item = String> {
    text.split('<').filter_map(|own| {
        let own = own.split_once('>')?.1.trim_end();
        let ending = own.len().checked_sub(4).and_then(|at| own.get(at..))?;
        ending.eq_ignore_ascii_case(".cfg").then(|| key(own.trim_start()))
    })
}

/// The names of the variants and their numbers.
fn numbers(datasets: &str) -> HashMap<&str, u32> {
    let own = datasets.split_once(SET).map_or("", |own| own.1);
    let own = own.split_once("</DataSet>").map_or("", |own| own.0);
    let item = |own| {
        let (name, rest) = after(own, "<Name>")?;
        Some((name, after(rest, "<Id>")?.0.parse().ok().filter(|&own| own < u32::BITS)?))
    };
    own.split("<Item>").filter_map(item).collect()
}

impl Variants {
    pub fn read(game: &Game) -> Result<Self, String> {
        if game.which != Which::Anno117 {
            return Ok(Self::default());
        }
        let assets = game.together(sources(game.which).assets)?;
        let datasets = game.bytes(DATASETS)?;
        Ok(Self::of(&String::from_utf8_lossy(&assets), &String::from_utf8_lossy(&datasets)))
    }

    fn of(assets: &str, datasets: &str) -> Self {
        let numbers = numbers(datasets);
        let first = numbers.values().min().map_or(0, |own| 1 << own);
        let mut all: HashMap<String, u32> = cfgs(assets).map(|own| (own, 0)).collect();
        let mut left = assets;
        while let Some((is_random, rest)) = after(left, RANDOM) {
            left = rest;
            let own = rest.split_once("</Asset>").map_or(rest, |own| own.0);
            let Some((names, rest)) = after(own, USABLE).filter(|_| is_random == "1") else {
                continue;
            };
            if let Some(number) = names.split(';').find_map(|own| numbers.get(own.trim())) {
                all.extend(cfgs(rest).map(|own| (own, 1 << number)));
            }
        }
        Self { first, all }
    }

    /// The bits that the object *cfg* raises.
    pub fn of_object(&self, cfg: &str) -> u32 {
        self.all.get(&key(cfg)).copied().unwrap_or(self.first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_building_shows_its_first_usable_variant() {
        let sets = "<DataSet><Name>Other</Name><Item><Name>One</Name><Id>9</Id></Item></DataSet>\
                    <DataSet><Name>VariationVisibleFlag</Name><Item><Name>One</Name><Id>1</Id></Item>\
                    <Item><Name>Two</Name><Id>4</Id></Item></DataSet>";
        let assets = r"<Asset><F>data\a\plain.cfg</F></Asset><Asset>
            <UseRandomVariationVisibleFlags>1</UseRandomVariationVisibleFlags>
            <UsableVariationVisibleFlags>Two;One</UsableVariationVisibleFlags><F> data/a/House.CFG </F></Asset>
            <Asset><F>data/a/last.cfg</F></Asset>";
        let own = Variants::of(assets, sets);
        let bits =
            ["data/a/plain.cfg", "shared/a/house.cfg", "data/a/last.cfg", "data/a/inner.cfg"];
        assert_eq!(bits.map(|cfg| own.of_object(cfg)), [0, 16, 0, 2]);
    }

    /// The reader for whole assets finds the same bits as the quick one, asset by asset.
    #[test]
    #[ignore = "reads the installed game"]
    fn whole_assets_say_the_same() {
        use crate::cfg::Node;
        let game = "C:/Program Files (x86)/Steam/steamapps/common/Anno 117 - Pax Romana";
        let game = Game::open(game.as_ref()).unwrap();
        let own = Variants::read(&game).unwrap();
        let text = |name: &str| String::from_utf8_lossy(&game.bytes(name).unwrap()).into_owned();
        let (assets, datasets) = (text(sources(game.which).assets), text(DATASETS));
        let numbers = numbers(&datasets);
        assert_eq!(own.first, 1 << numbers.values().min().unwrap());
        // Of a file that several assets name the last one with variants counts.
        let mut wanted: HashMap<String, u32> = HashMap::new();
        for asset in assets.split("</Asset>") {
            let Some((_, asset)) = asset.rsplit_once("<Asset>") else { continue };
            let node = Node::read(&format!("<Asset>{asset}</Asset>"));
            let said = |name: &str| node.find(name).map_or("", |own| own.text.trim()).to_owned();
            let is_random = said("userandomvariationvisibleflags") == "1";
            let usable = said("usablevariationvisibleflags");
            let bits = usable.split(';').find_map(|own| numbers.get(own.trim()));
            for file in cfgs(asset) {
                match bits.filter(|_| is_random) {
                    Some(bits) => _ = wanted.insert(file, 1 << bits),
                    None => _ = wanted.entry(file).or_insert(0),
                }
            }
        }
        let many = wanted.values().filter(|own| **own != 0).count();
        println!("{} files, {many} with variants", wanted.len());
        assert!(many > 0);
        let other: Vec<_> =
            wanted.iter().filter(|(name, bits)| own.all.get(*name) != Some(*bits)).collect();
        assert!(other.is_empty(), "{other:?}");
        // The quick one also has files of assets inside of others; none of those has variants.
        assert!(own.all.iter().all(|(name, bits)| *bits == 0 || wanted.contains_key(name)));
    }
}
