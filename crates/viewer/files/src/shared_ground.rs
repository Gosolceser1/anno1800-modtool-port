//! How much ground each lumberjack, hunter or beekeeper has where several buildings stand: what lies on its circle takes
//! tiles away, and two circles of the same kind share theirs. The count itself is the game's (`work_area::Areas::counted`;
//! Anno 1800 0x140d5ca40, Anno 117 0x14372995f); here it is told what stands where.
use std::collections::HashSet;

use crate::placement::Placement;
use crate::plot::{Piece, Quarter};
use crate::work_area::{Areas, Counted, Near};

/// A building, a field or an ornament on the map.
#[derive(Clone, Copy, Debug)]
pub struct Stands<'a> {
    pub guid: i64,
    pub cfg: &'a str,
    pub piece: &'a Piece,
    /// Its middle on the map.
    pub place: [f64; 2],
    /// How many eighths it is turned.
    pub eighths: i32,
}

/// The tile of that point of the map, and which of its quarters: +x, +z, -x, -z.
fn quarter(at: [f64; 2]) -> Quarter {
    let tile = at.map(f64::floor);
    let [x, z] = [0, 1].map(|axis| at[axis] - tile[axis] - 0.5);
    let own = match (x.abs() > z.abs(), x > 0.0, z > 0.0) {
        (true, true, _) => 0,
        (true, false, _) => 2,
        (false, _, true) => 1,
        (false, _, false) => 3,
    };
    (tile.map(|own| own as i64), own)
}

/// What the building *at* that place of *all* makes of its ground. *streets*: the tiles on which a street lies that takes
/// them; in Anno 1800 the paving of a quay does not (0x140d5d306). None: it works on no ground, or the game does not say
/// how much it needs.
///
/// All are taken for buildings of the same player. NOT here: water, rock and the edge of the island; items that change how
/// much is needed.
pub fn worked(
    areas: &Areas,
    by: &Placement,
    all: &[Stands],
    streets: &HashSet<[i64; 2]>,
    at: usize,
) -> Option<Counted> {
    // Several assets show the same file, each with its own circle.
    let number = |one: &Stands| {
        let known = areas.all.iter().position(|area| area.guid == one.guid);
        known.or_else(|| areas.number(one.cfg))
    };
    let own = all.get(at)?;
    let area = &areas.all[number(own)?];
    let takes = |one: &Stands| one.piece.takes(by, one.place, one.eighths).unwrap_or_default();
    let others = all.iter().filter(|one| !areas.leaves_free(area, one.guid));
    let taken: HashSet<Quarter> = others.flat_map(takes).collect();
    let is_taken = |from: [f64; 2]| {
        let place = quarter([0, 1].map(|axis| own.place[axis] + from[axis]));
        streets.contains(&place.0) || taken.contains(&place)
    };
    let near = all.iter().enumerate().filter(|one| one.0 != at).filter_map(|(_, one)| {
        let middle = [0, 1].map(|axis| one.place[axis] - own.place[axis]);
        Some(Near { middle, area: number(one)? })
    });
    let is_on_line = own.place.map(|own| (own - own.round()).abs() < 0.25);
    areas.counted(area, is_on_line, is_taken, &near.collect::<Vec<_>>())
}

/// What holds the building back, in words; "": nothing does.
pub fn held_back(own: &Counted) -> String {
    if own.productivity >= 1.0 {
        return String::new();
    }
    let free = (own.free * 10.0).round() / 10.0;
    format!("only {free} of the {} free tiles that it needs", (own.needed * 10.0).round() / 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::footprints::Rules;
    use crate::game::{Game, Which};
    use crate::markers::Markers;
    use crate::work_area::{Needed, on_lines};
    use std::path::Path;

    #[test]
    fn a_point_names_its_quarter() {
        let all = [[0.9, 0.5], [0.5, 0.9], [0.1, 0.5], [0.5, 0.1]].map(quarter);
        assert_eq!(all, [0, 1, 2, 3].map(|own| ([0, 0], own)));
        assert_eq!(quarter([-0.1, 2.5]), ([-1, 2], 0));
    }

    #[test]
    fn what_holds_it_back_is_said() {
        let own = |free, productivity| Counted { free, all: 256.0, needed: 204.8, productivity };
        assert_eq!(
            held_back(&own(193.0, 0.9424)),
            "only 193 of the 204.8 free tiles that it needs"
        );
        assert_eq!(held_back(&own(240.0, 1.0)), "");
    }

    /// Each such building alone, and beside another of its own that stands on its circle. In Anno 1800 the numbers are
    /// counted a second time here, tile by tile as the formula is written down.
    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn two_circles_share_their_tiles() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            let areas = Areas::read(&game).unwrap();
            let (rules, by) = (Rules::read(&game).unwrap(), Placement::read(&game).unwrap());
            let (mut many, mut fewer) = (0, 0);
            for area in &areas.all {
                let Some(cfg) = area.files.first() else { continue };
                let markers = Markers::read(cfg, &game);
                let piece = Piece::of(&markers, area.guid, &rules, game.which);
                let Some(line) = on_lines(&markers, Which::Anno1800).filter(|_| piece.has_ground())
                else {
                    println!("  {}: no ground", area.name);
                    continue;
                };
                let middle = line.map(|own| if own { 0.0 } else { 0.5 });
                let far = area.radius.floor();
                let stands = |x: f64| {
                    let place = [middle[0] + x, middle[1]];
                    Stands { guid: area.guid, cfg, piece: &piece, place, eighths: 0 }
                };
                let none = HashSet::new();
                let Some(alone) = worked(&areas, &by, &[stands(0.0)], &none, 0) else { continue };
                let two = [stands(0.0), stands(far)];
                let both = [0, 1].map(|own| worked(&areas, &by, &two, &none, own).unwrap());
                assert!(both[0].free <= alone.free && both[0].all == alone.all);
                many += 1;
                fewer += usize::from(both[0].productivity < alone.productivity);
                let percent = |own: Counted| (own.productivity * 1000.0).round() / 10.0;
                println!(
                    "  {}: radius {}, {} of {} tiles, {} needed, {} %; two {far} apart: {}, {} %",
                    area.name,
                    area.radius,
                    alone.free,
                    alone.all,
                    alone.needed,
                    percent(alone),
                    both[0].free,
                    percent(both[0])
                );
                if game.which == Which::Anno1800 {
                    let own: HashSet<[i64; 2]> = two
                        .iter()
                        .flat_map(|own| piece.takes(&by, own.place, 0).unwrap())
                        .map(|own| own.0)
                        .collect();
                    // The circle of the other has its middle on a tile, half a tile further where it is on a line; its own
                    // has not (0x140d5d675 to 0x140d5d73f). So two that are alike do not count alike.
                    let add = line.map(|own| if own { 0.5 } else { 0.0 });
                    let radius = area.radius.trunc().min(30.0);
                    let is_in = |x: i64, z: i64, far: f64, add: [f64; 2]| {
                        let [dx, dz] = [
                            x as f64 + 0.5 - middle[0] - add[0] - far,
                            z as f64 + 0.5 - middle[1] - add[1],
                        ];
                        dx * dx + dz * dz <= radius * radius
                    };
                    // Seen from each of the two; the other stands *beyond* it.
                    for (its, beyond) in both.iter().zip([[0.0, far], [far, 0.0]]) {
                        let (mut worth, mut tiles) = (0.0, 0);
                        for (x, z) in (-40..40).flat_map(|x| (-40..40).map(move |z| (x, z))) {
                            if is_in(x, z, beyond[0], [0.0; 2]) {
                                tiles += 1;
                                let users = 1.0 + f64::from(u8::from(is_in(x, z, beyond[1], add)));
                                worth += if own.contains(&[x, z]) { 0.0 } else { 1.0 / users };
                            }
                        }
                        let Some(Needed::Percent(needed)) = area.needed else { panic!() };
                        let share = worth * 100.0 / f64::from(tiles);
                        let least = area.least + (1.0 - area.least) * (share / needed).min(1.0);
                        assert!((worth - its.free).abs() < 1e-9, "{}: {worth}", area.name);
                        assert!((least - its.productivity).abs() < 1e-9, "{}", area.name);
                    }
                }
            }
            println!("{:?}: {many} buildings, {fewer} make less beside another", game.which);
            // The buildings of Anno 117 need far less ground than their circles hold.
            assert_eq!(fewer > 0, game.which == Which::Anno1800);
        }
    }
}
