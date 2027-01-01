//! Trees that a player paints: which there are to choose from, and which tiles under the brush get one. Both games,
//! each by its own assets.xml and its own exe.
//!
//! What can be painted: the assets whose `Constructable/ConstructionMode` is `Tree` (15 in Anno 1800, 3 in Anno 117).
//! How dense it gets stands with the region: the first entry of `Region/Trees` that names the asset (`PlantPercent`).
//!
//! Which tiles: x and z are its whole numbers, all sums in 32 bits without a sign (confirmed 2026-12-31):
//!
//! ```text
//! a = seed * 45247 + (z << 16) + x;   b = a + !(a << 15);   c = (b ^ (b >> 10)) * 9
//! d = c ^ (c >> 6);   e = d + !(d << 11);   the tile gets a tree if (e ^ (e >> 16)) % 100 < PlantPercent
//! ```
//!
//! - Anno 1800: 0x140b41173, in 0x140b40d50, which goes over the tiles of the brush, shows the trees and counts them.
//!   That x is the one that is not shifted, the call after it says: the tile goes to 0x140298c70 (whether it is free)
//!   as x, z, and there z / 16 counts the rows of the map.
//! - Anno 117: 0x143513ae6, in 0x143513790, which does the same there; the test of the tile is 0x142d3ab50. The
//!   program stops before it plants (`cloth-and-plants.md`, job 229): to plant by hand in Anno 117 is ours.
//!
//! The tile in the middle of the brush gets one always (0x140b41160, 0x143513ad2). After an update of a game the bytes
//! in `Rule::of` find the place again; if they do not, nothing is painted, and that is told.
use crate::catalogue::sources;
use crate::cfg::{Node, resolved};
use crate::game::{Game, Which};
use crate::inherited::{Assets, defaults};
use crate::modules::{Part, name};
use crate::operands::written;
use crate::program::Program;
use crate::ships::down;

const TAGS: &[u8] = b"<ConstructionMode>\n<Trees>";
const MODE: &str = "Tree";

const HASH_1800: (u64, &str) = (
    0x1_40B4_1173,
    "8bc7c1e0104169c9????????4103c603c88bc1c1e00ff7d003c88bc1c1e80a33c18d0cc08bc1c1e80633c8\
     8bc1c1e00bf7d003c88bc1c1e81033c8b81f85eb51f7e1c1ea056bc2642bc8413bc80f83",
);
const HASH_117: (u64, &str) = (
    0x1_4351_3AE6,
    "8bc7c1e0104169d2????????03c603d08bcac1e10ff7d103ca8bc1c1e80a33c18d04c08bc8c1e90633c8\
     8bc1c1e00bf7d003c8448bc141c1e8104433c1b81f85eb5141f7e0c1ea056bc264442bc0453bc173",
);
/// Where the number that the seed is multiplied by stands in both.
const SEED_BY: usize = 8;

/// One kind of trees for the brush, in one region.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    pub guid: i64,
    pub name: String,
    /// `RegionID` of the region that has it, as "Moderate".
    pub region: String,
    /// Its objects, in the order of the asset; the game takes any of them.
    pub looks: Vec<String>,
    /// `PlantPercent`; None: the region does not say it.
    pub percent: Option<f64>,
    /// `Tree/BuildSound`, played once for all that are planted together; None: it has none.
    pub build_sound: Option<i64>,
}

/// Which tiles get a tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    seed_by: u32,
}

impl Rule {
    /// Err: not found in the exe; then nothing can be painted.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe()).map_err(|own| own.to_string())?;
        let (address, code) = match game.which {
            Which::Anno1800 => HASH_1800,
            Which::Anno117 => HASH_117,
        };
        let [own] = written(&program, address, code, [SEED_BY])
            .ok_or("which tiles a painted tree stands on: not found in the exe")?;
        Ok(Self { seed_by: u32::from_le_bytes(own) })
    }

    /// Whether the *tile*, its whole x and z, gets a tree. The one in the middle of the brush does always.
    pub fn is_painted(&self, [x, z]: [i32; 2], percent: f64, seed: u32) -> bool {
        let own = seed.wrapping_mul(self.seed_by).wrapping_add((z as u32) << 16);
        let own = own.wrapping_add(x as u32);
        let own = own.wrapping_add(!(own << 15));
        let own = (own ^ (own >> 10)).wrapping_mul(9);
        let own = own ^ (own >> 6);
        let own = own.wrapping_add(!(own << 11));
        // The games have PlantPercent as a whole number.
        (own ^ (own >> 16)) % 100 < percent.max(0.0) as u32
    }
}

/// All that can be painted, region by region.
pub fn trees(game: &Game) -> Result<Vec<Tree>, String> {
    let from = sources(game.which);
    let text = game.bytes(from.assets)?;
    let fails = |path: &str| format!("{path}: not readable");
    let mut assets = Assets::read(&text, TAGS).ok_or_else(|| fails(from.assets))?;
    let all = defaults(game).ok_or_else(|| fails(from.properties))?;
    let part = |path| Part::new(path, game, &all);
    let (mode, region, tree) = (part("constructable")?, part("region")?, part("tree")?);
    let lines = assets.with_tag();
    let mut kinds = Vec::new();
    for line in &lines {
        let own = mode.of(&mut assets, line);
        if own.is_some_and(|own| own.value("constructionmode").trim() == MODE) {
            kinds.push(line.clone());
        }
    }
    let looks = |own: &Node| {
        let list = down(own, &["values", "object", "variations"]);
        let files = list.into_iter().flat_map(|own| &own.children);
        let files = files.map(|own| own.value("filename").trim());
        files.filter(|own| !own.is_empty()).map(|own| resolved("", own)).collect()
    };
    let mut found: Vec<Tree> = Vec::new();
    for line in &lines {
        if assets.node(line[0]).is_none_or(|own| own.value("template") != "Region") {
            continue;
        }
        let Some(own) = region.of(&mut assets, line) else { continue };
        let of = own.value("regionid").trim().to_owned();
        for row in own.child("trees").into_iter().flat_map(|own| &own.children) {
            let guid = row.value("guid").trim().parse::<i64>().ok();
            let Some(line) = kinds.iter().find(|own| Some(own[0]) == guid) else { continue };
            if found.iter().any(|own| own.guid == line[0] && own.region == of) {
                continue; // the first entry counts
            }
            let own = tree.of(&mut assets, line);
            let sound = own.and_then(|own| own.value("buildsound").trim().parse().ok());
            found.push(Tree {
                guid: line[0],
                name: name(&mut assets, line[0]),
                region: of.clone(),
                looks: assets.first(line, looks),
                percent: row.number("plantpercent"),
                build_sound: sound.filter(|own| *own != 0),
            });
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn both_games_have_trees_to_paint() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let rule = Rule::read(&game).unwrap();
            let all = trees(&game).unwrap();
            println!("{:?} {rule:?}", game.which);
            for own in &all {
                let has = own.looks.iter().filter(|own| game.has(own)).count();
                let Tree { guid, name, region, percent, build_sound, looks } = own;
                println!(
                    "  {guid} {name:?} {region} {percent:?} {build_sound:?} {has}/{}",
                    looks.len()
                );
                assert!(has > 0 && percent.is_some(), "{own:?}");
            }
            let count = all.iter().map(|own| own.guid).collect::<BTreeSet<_>>().len();
            assert_eq!(count, if game.which == Which::Anno1800 { 15 } else { 3 });
            // As dense as asked for, whatever the seed.
            for (seed, percent) in [(0, 50.0), (7, 80.0), (123_456, 60.0), (9, 0.0), (9, 100.0)] {
                let tiles = (0..200).flat_map(|x| (0..200).map(move |z| [x, z]));
                let many = tiles.filter(|own| rule.is_painted(*own, percent, seed)).count();
                let share = many as f64 / 400.0;
                assert!((share - percent).abs() < 1.5, "{seed}: {share} of {percent}");
            }
        }
    }
}
