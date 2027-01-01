//! The streets of Anno 1800 as a player lays them: from the tiles to the piece on each of them. A street, a rail, a canal
//! and the paving under a quay are all assets with `Street`, and one rule of the game picks for all of them
//! (0x140c68f00, 0x140c6aaa0, 0x140c6a3c0; the head of `quay_1800.rs` tells it).
//!
//! What one sees of a picture (0x140c660a0):
//! - a flat square of 1 x 1 on the ground with one cell of the picture of the street's .cfg (0x141dc5f60). The game leaves
//!   a rim out so that the neighbours do not shine in: U = column / columns + rim + (1 / columns - 2 rim) u with
//!   rim = texels / (256 columns), V the same with the rows (0x141dc8219, 0x141dcaa55);
//! - over it the prop that stands in that cell of the .cfg (0x141dc7350);
//! - with `RenderCfgAdditionInsteadOfDecal` neither, but the .cfg of that number in `CfgAdditionAtlas`, about the middle of
//!   the tile and turned with it (0x140c6d340).
use std::collections::HashMap;

use super::{Quays, Street};
use crate::cfg::Place;
use crate::game::Game;
use crate::inherited::{self, Assets};
use crate::program::Program;

/// Takes how many texels of a cell are left out on each side, before it divides them by the texels of the picture; and
/// just before it, how many bits a number of cells goes up to be texels.
const RIM: (u64, &str) = (
    0x1_41DC_81FE,
    "f3 0f 10 1d ?? ?? ?? ?? 0f 28 cb f3 0f 5e c8 66 41 0f 6e c1 0f 5b c0 f3 0f 5e d8 f3 0f 11 5b 28",
);
const CELL: (u64, &str) = (0x1_41DC_81CB, "83 e1 7f c1 e1 ?? 44 0f b6 43 22 41 8b c0 83 e0 7f");

/// What lies on one tile.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub tile: [i32; 2],
    pub street: i64,
    /// The number of the cell, row by row.
    pub picture: u8,
    /// How many quarters against the clock, x to the right and z up.
    pub turn: u32,
    /// The part of the picture that lies on the ground: left, top, right, bottom, from 0 to 1. None: nothing does.
    pub cell: Option<[f64; 4]>,
    /// What stands there, with its place on the raster of the map.
    pub stands: Option<(String, Place)>,
}

/// The pieces, the .cfg whose first decal has the picture of each street, and what cannot be laid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    pub pieces: Vec<Piece>,
    pub looks: HashMap<i64, String>,
    pub notes: Vec<String>,
}

/// All streets of the game.
#[derive(Default)]
pub struct Streets {
    own: Quays,
    /// The rim of a cell, as a part of the cell. None: NOT FOUND.
    rim: Option<f64>,
}

fn rim(program: &Program) -> Option<f64> {
    let (at, code) = program.located(RIM.0, RIM.1)?;
    let way = i32::from_le_bytes(code.get(4..8)?.try_into().ok()?);
    let texels = f32::from_le_bytes(program.exactly((at + 8).checked_add_signed(way.into())?)?);
    let bits = *program.located(CELL.0, CELL.1)?.1.get(5)?;
    Some(f64::from(texels) / f64::from(1_u32.checked_shl(bits.into())?))
}

/// Why nothing is seen of a street without a .cfg.
const UNSEEN: &str = "has no picture: the game draws nothing of it";

/// The turn of a tile as one of an object: a quarter against the clock from above (0x141dc7523).
fn turned(turn: u32) -> [f64; 4] {
    let half = -f64::from(turn) * std::f64::consts::FRAC_PI_4;
    [0.0, half.sin(), 0.0, half.cos()]
}

impl Street {
    fn cell(&self, picture: u8, rim: f64) -> Option<[f64; 4]> {
        let (rows, columns, own) = (self.rows, self.columns, usize::from(picture));
        if own >= rows.checked_mul(columns)? {
            return None;
        }
        let (row, column) = ((own / columns) as f64, (own % columns) as f64);
        let (rows, columns) = (rows as f64, columns as f64);
        Some([
            (column + rim) / columns,
            (row + rim) / rows,
            (column + 1.0 - rim) / columns,
            (row + 1.0 - rim) / rows,
        ])
    }
}

impl Streets {
    /// From assets.xml, the *text*. None: not readable.
    pub fn read(text: &[u8], game: &Game) -> Option<Self> {
        let usual = inherited::usual(game, &["street"])?;
        let rest = inherited::defaults(game)?;
        let mut assets = Assets::read(text, b"<DecalMapping>")?;
        assets.with_templates(&usual, |_| true);
        let mut own = Quays { numbers: super::Numbers::read(game), ..Quays::default() };
        for line in assets.with_tag() {
            let Some(street) = assets.whole(&line, &["street"], &usual) else { continue };
            own.streets.insert(line[0], Street::of(&street));
        }
        own.fills(inherited::default(&rest, "defaultvalues", "street"));
        let rim = Program::open(&game.exe()).ok().and_then(|own| rim(&own));
        Some(Self { own, rim })
    }

    /// Every street, by its number.
    pub fn all(&self) -> Vec<i64> {
        let mut all: Vec<i64> = self.own.streets.keys().copied().collect();
        all.sort_unstable();
        all
    }

    /// What lies on each tile of *tiles*, which say of which street they are: x and z on the raster of the map. Tiles of
    /// other streets beside one another have to be asked for together, as they change each other.
    pub fn lay(&self, tiles: &HashMap<[i32; 2], i64>, game: &Game) -> Way {
        let mut found = Way::default();
        let streets = tiles.iter().map(|(own, street)| ((own[0], own[1]), *street)).collect();
        let picks = self.own.picks(&streets, &mut found.notes, game);
        if self.rim.is_none() {
            found.notes.push("which part of a street's picture is seen is NOT FOUND".into());
        }
        let mut props = HashMap::new();
        for (tile, own) in picks {
            let street = &self.own.streets[&own.street];
            let picture = own.picture;
            let mut place = Place {
                position: [f64::from(tile.0) + 0.5, 0.0, f64::from(tile.1) + 0.5],
                rotation: turned(own.turn),
                ..Place::default()
            };
            let mut piece = Piece {
                tile: [tile.0, tile.1],
                street: own.street,
                picture,
                turn: own.turn,
                cell: None,
                stands: None,
            };
            if street.is_of_cfgs {
                let file = street.additions.get(usize::from(picture));
                piece.stands = file.filter(|own| game.has(own)).map(|own| (own.clone(), place));
                if piece.stands.is_none() {
                    found.notes.push(format!(
                        "the street {}: its CfgAdditionAtlas has no .cfg for the picture {picture}",
                        own.street
                    ));
                }
            } else if street.cfg.is_empty() {
                // The tile gets the look 0, that of no .cfg (0x140c662cf), and what sets a look up does nothing for that one
                // (0x141dc8077). So it is with the ground under bridges and courtyards: what one sees is the bridge.
                found.notes.push(format!("the street {} {UNSEEN}", own.street));
            } else {
                piece.cell = self.rim.and_then(|rim| street.cell(picture, rim));
                let props = props.entry(own.street).or_insert_with(|| street.props(game));
                piece.stands = props.get(&picture.into()).map(|(file, inner)| {
                    place.then(*inner);
                    (file.clone(), place)
                });
                found.looks.entry(own.street).or_insert_with(|| street.cfg.clone());
            }
            found.pieces.push(piece);
        }
        found.notes.sort();
        found.notes.dedup();
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;
    use crate::game::Which;
    use crate::quay_1800::ELSEWHERE;
    use std::path::Path;

    #[test]
    fn a_cell_lies_inside_its_part_of_the_picture() {
        let street = Street { rows: 9, columns: 4, ..Street::default() };
        let near = |own: [f64; 4], wanted: [f64; 4]| {
            assert!(own.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-12), "{own:?}");
        };
        near(street.cell(0, 0.0).unwrap(), [0.0, 0.0, 0.25, 1.0 / 9.0]);
        near(street.cell(5, 0.25).unwrap(), [1.25 / 4.0, 1.25 / 9.0, 1.75 / 4.0, 1.75 / 9.0]);
        assert_eq!((street.cell(36, 0.0), Street::default().cell(0, 0.0)), (None, None));
    }

    /// The shapes that a player lays, each with its tiles.
    fn shapes() -> Vec<(&'static str, Vec<[i32; 2]>)> {
        let row = |many: i32| (0..many).map(|x| [x, 0]);
        let up = |x: i32, many: i32| (1..=many).map(move |z| [x, z]);
        let down = |x: i32, many: i32| (1..=many).map(move |z| [x, -z]);
        vec![
            ("one tile", vec![[0, 0]]),
            ("straight", row(5).collect()),
            ("upright", up(0, 5).collect()),
            ("bend", row(3).chain(up(2, 3)).collect()),
            ("T", row(5).chain(up(2, 2)).collect()),
            ("X", row(5).chain(up(2, 2)).chain(down(2, 2)).collect()),
            ("two wide", row(4).chain((0..4).map(|x| [x, 1])).collect()),
            ("square", (0..9).map(|own| [own % 3, own / 3]).collect()),
        ]
    }

    fn turned_alike(own: &Streets, game: &Game, street: i64, (name, tiles): (&str, &[[i32; 2]])) {
        let lay = |tiles: &[[i32; 2]]| -> HashMap<[i32; 2], (u8, u32)> {
            let all = tiles.iter().map(|own| (*own, street)).collect();
            own.lay(&all, game)
                .pieces
                .iter()
                .map(|own| (own.tile, (own.picture, own.turn)))
                .collect()
        };
        let first = lay(tiles);
        let ends = |[x, z]: [i32; 2]| {
            let beside = [[x + 1, z], [x, z + 1], [x - 1, z], [x, z - 1]];
            beside.map(|own| tiles.contains(&own))
        };
        for quarters in 1..4 {
            let turn = |at: [i32; 2]| (0..quarters).fold(at, |[x, z], _| [-z, x]);
            let then = lay(&tiles.iter().map(|own| turn(*own)).collect::<Vec<_>>());
            for (tile, (picture, was)) in &first {
                let (now, is) = then[&turn(*tile)];
                // A piece that looks alike from two sides or from all may lie either way.
                let [right, up, left, down] = ends(*tile);
                let same = match (right == left && up == down, right == up) {
                    (true, true) => 1,
                    (true, false) => 2,
                    _ => 4,
                };
                let is_as_far = (was + quarters) % same == is % same;
                assert!(now == *picture && is_as_far, "{street} {name} {tile:?} by {quarters}");
            }
        }
    }

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn every_street_of_the_game_has_a_piece_for_every_shape() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            if game.which != Which::Anno1800 {
                continue;
            }
            let text = game.bytes(catalogue::sources(game.which).assets).unwrap();
            let own = Streets::read(&text, &game).unwrap();
            println!("{} streets, rim {:?}", own.all().len(), own.rim);
            let mut faults = HashMap::<String, usize>::new();
            let (mut good, mut flat, mut stands, mut unseen) = (0, 0, 0, 0);
            for street in own.all() {
                let (mut is_good, mut is_told) = (true, true);
                for (name, tiles) in shapes() {
                    let all: HashMap<_, _> = tiles.iter().map(|own| (*own, street)).collect();
                    let way = own.lay(&all, &game);
                    is_good &= way.pieces.len() == all.len() && way.notes.is_empty();
                    let is_why = |own: &String| own.ends_with(ELSEWHERE) || own.ends_with(UNSEEN);
                    is_told &= !way.notes.is_empty() && way.notes.iter().all(is_why);
                    way.notes.into_iter().for_each(|own| *faults.entry(own).or_default() += 1);
                    flat += way.pieces.iter().filter(|own| own.cell.is_some()).count();
                    stands += way.pieces.iter().filter(|own| own.stands.is_some()).count();
                    if [1000178, 1010136, 112842].contains(&street) {
                        let mut all: Vec<_> = way.pieces.iter().collect();
                        all.sort_by_key(|own| (own.tile[1], own.tile[0]));
                        let all: Vec<_> =
                            all.iter().map(|own| (own.tile, own.picture, own.turn)).collect();
                        println!("{street} {name}: {all:?}");
                    }
                }
                good += usize::from(is_good);
                unseen += usize::from(is_told);
                // Two whose pieces nothing changes by chance: a shape turned by quarters has the same pieces, turned as far.
                if [1000178, 1010136].contains(&street) {
                    for (name, tiles) in shapes() {
                        turned_alike(&own, &game, street, (name, &tiles));
                    }
                }
            }
            println!(
                "{good} streets have a piece everywhere; {flat} flat, {stands} with an object"
            );
            let mut faults: Vec<_> = faults.into_iter().collect();
            faults.sort();
            faults.iter().for_each(|own| println!("  {} times: {}", own.1, own.0));
            // Each is laid, or the game itself draws nothing of it.
            assert!(good > 0 && good + unseen == own.all().len(), "{good} and {unseen}");
        }
    }
}
