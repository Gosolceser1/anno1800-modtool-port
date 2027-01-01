//! Where a building or a module may be put down, as the two games count it: the slanted grid of
//! Anno 117, and how far a module may be from its building. Read again in both exes on
//! 2026-12-28; the tiles themselves are in `footprints`.
//!
//! **The slanted grid** (Anno 117). A piece stands in one of eight directions: `Direction` /
//! (pi/4), to the nearest (so the note of job 104 has it from 0x142266620, not read again; the
//! farms stand by eighths already); the odd ones are the slanted ones. There
//! - it takes round(n / 0.707106769) steps for n tiles, along and up (0x14229e170), so 3 for 2;
//! - its first corner is scaled along with it and turned by an eighth (0x14229e310), and then
//!   goes to the nearest crossing of the tiles or to the nearest middle of a tile, whichever is
//!   nearer, the middle if both are as near (0x1422a0c30);
//! - the steps count along x + z and z - x (0x14229fee0), so one step is a tile's diagonal / 2.
//!
//! Which of the two grids it is on is told by one corner, the one that is the first when the
//! piece is not turned (0x14352b073): the sum of its two steps is even on the grid of `AllowAQ00`
//! and odd on that of `AllowAQ10` (0x14352b0b4 to 0x14352b0f9). A crossing of the tiles is even,
//! a middle odd. With both allowed nothing is asked, with neither a slanted piece turns back to a
//! straight one (0x1434fd2ad); without `AllowXZ` a straight one to a slanted one (0x1434fd26a).
//!
//! **The radius** (`ModuleBuildRadius`, in tiles). It counts from the place of the building, and
//! 0 sets no radius (0x140b360b7, 0x143604fc6).
//! - Anno 1800 (0x14108f3b0): of the tiles in the box around the module at least as many have
//!   their middle within the radius, the line itself included, as have it outside.
//! - Anno 117 (0x143604fb0, 0x143604d90): the radius grows by half the longer side of the largest
//!   of its modules, cut to whole tiles; the middle of the tile (least + most) / 2 of the module,
//!   cut to a whole one, has to be within it. For a slanted module the box of tiles comes from a
//!   function that was not read (0x14a171ec0): NOT KNOWN, and told so (`plot`: told only where one
//!   tile more or less makes no difference).
use crate::footprints::{Ground, Rule};
use crate::game::{Game, Which};
use crate::modules::Owner;
use crate::operands::loads;
use crate::program::Program;

/// Divides the tiles of a piece by the length of a step.
const STEP: (u64, &str) = (0x1_4229_E1B0, "c5fa5e0d????????c5e055d9c4e37908c300");
/// Takes half a tile from the corner that goes to the middle of one.
const MIDDLE: (u64, &str) = (0x1_4229_E5A1, "c5f25c0d????????c5f857c0c5fa2a4004");
/// Adds half a tile to that of the module: its middle. By game.
const HALF_1800: (u64, &str) = (0x1_4108_F47E, "f30f102d????????4c89a424c0000000448b22");
const HALF_117: (u64, &str) = (0x1_4360_4ED7, "c5fa580d????????c5fa1007c5fa5ce1");

/// The two slanted grids of Anno 117.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slant {
    /// `AllowAQ00`: the first corner is a crossing of the tiles.
    Crossing,
    /// `AllowAQ10`: it is the middle of a tile.
    Middle,
}

/// What a piece takes of the slanted grid. A step along the first number leads by half a tile to +x
/// and +z, one along the second by half a tile to -x and +z.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slanted {
    pub grid: Slant,
    pub from: [i64; 2],
    /// The first ones past it.
    pub to: [i64; 2],
}

impl Slanted {
    /// Whether two pieces take a step of the grid both.
    pub fn is_on(&self, other: &Self) -> bool {
        (0..2).all(|axis| self.from[axis] < other.to[axis] && other.from[axis] < self.to[axis])
    }

    /// Whether an asset with that *rule* may stand so. False also for one that names no grids.
    pub fn may_be(&self, rule: &Rule) -> bool {
        rule.grids.is_some_and(|own| self.is_allowed(own))
    }

    /// The same by the three grids of `Rule::grids`.
    pub(crate) fn is_allowed(&self, [_, crossing, middle]: [bool; 3]) -> bool {
        match self.grid {
            Slant::Crossing => crossing,
            Slant::Middle => middle,
        }
    }
}

/// How far the modules of one building may be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reach {
    /// The asset sets no radius.
    Free,
    /// Anywhere in the harbour of the building (`AllowModulesInSameHarbor`): then no radius counts.
    SameHarbour,
    /// In tiles, from the place of the building; in Anno 117 with what its modules add.
    Tiles(i64),
}

/// The numbers of the exe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    which: Which,
    /// How long a step of the slanted grid is, and half a tile there. None: Anno 1800 has none.
    slant: Option<[f64; 2]>,
    half: f64,
}

/// The least corner of a piece that is not placed yet, and how wide it is.
fn span(ground: &Ground) -> Option<([f64; 2], [f64; 2])> {
    let all = || ground.outlines.iter().flatten();
    let least = [0, 1].map(|axis| all().map(|own| own[axis]).fold(f64::INFINITY, f64::min));
    let most = [0, 1].map(|axis| all().map(|own| own[axis]).fold(f64::NEG_INFINITY, f64::max));
    let wide = [most[0] - least[0], most[1] - least[1]];
    wide.iter().all(|own| *own > 0.0 && own.is_finite()).then_some((least, wide))
}

impl Placement {
    /// The numbers of Anno 117 as its exe has them, for tests without the game.
    #[cfg(test)]
    pub(crate) fn of_117() -> Self {
        tests::OF_117
    }

    /// Err: what of the exe was not found.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let one = |(address, code): (u64, &str), end, what: &str| {
            let own = loads(&program, address, code, [end]).map(|[own]| own);
            own.ok_or_else(|| format!("{what}: NOT FOUND in the exe"))
        };
        let (half, slant) = match game.which {
            Which::Anno1800 => (one(HALF_1800, 8, "the middle of a tile")?, None),
            Which::Anno117 => {
                let step = one(STEP, 8, "the step of the slanted grid")?;
                let middle = one(MIDDLE, 8, "the middle of a tile in the slanted grid")?;
                (one(HALF_117, 8, "the middle of a tile")?, Some([step, middle]))
            }
        };
        Ok(Self { which: game.which, slant, half })
    }

    /// The corner to which a slanted piece goes, the way there, and how many steps it takes.
    fn corner(
        &self,
        ground: &Ground,
        place: [f64; 2],
        quarters: i32,
    ) -> Option<([f64; 2], [f64; 2], [f64; 2])> {
        let [step, middle] = self.slant?;
        let (least, wide) = span(&ground.turned(quarters))?;
        let steps = wide.map(|own| (own / step).round());
        let scaled = [0, 1].map(|axis| 0.5 * steps[axis] / wide[axis] * least[axis]);
        let corner = [place[0] + scaled[0] - scaled[1], place[1] + scaled[0] + scaled[1]];
        let near = |past: f64| {
            let to = corner.map(|own| (own - past).round() + past);
            (to, (corner[0] - to[0]).hypot(corner[1] - to[1]))
        };
        let (crossing, middle) = (near(0.0), near(middle));
        let to = if middle.1 <= crossing.1 { middle.0 } else { crossing.0 };
        Some((to, [0, 1].map(|axis| to[axis] - corner[axis]), steps))
    }

    /// Where a slanted piece comes to stand that is held at *place*. None: as for `slanted`.
    pub fn snapped(&self, ground: &Ground, place: [f64; 2], eighths: i32) -> Option<[f64; 2]> {
        let eighths = eighths.rem_euclid(8);
        let (_, way, _) = self.corner(ground, place, eighths / 2).filter(|_| eighths % 2 != 0)?;
        Some([0, 1].map(|axis| place[axis] + way[axis]))
    }

    /// What a piece takes that is put down at *place* and turned by *eighths* of `Direction`. None:
    /// it is not slanted then, or the game has no slanted grid.
    pub fn slanted(&self, ground: &Ground, place: [f64; 2], eighths: i32) -> Option<Slanted> {
        let eighths = eighths.rem_euclid(8);
        if eighths % 2 == 0 {
            return None;
        }
        let quarters = eighths / 2;
        let ([x, z], _, steps) = self.corner(ground, place, quarters)?;
        let from = [(x + z).round() as i64, (z - x).round() as i64];
        let to = [from[0] + steps[0] as i64, from[1] + steps[1] as i64];
        let first = match quarters {
            0 => from,
            1 => [to[0], from[1]],
            2 => to,
            _ => [from[0], to[1]],
        };
        let is_even = (first[0] + first[1]) % 2 == 0;
        let grid = if is_even { Slant::Crossing } else { Slant::Middle };
        Some(Slanted { grid, from, to })
    }

    /// How far the modules of *owner* may be, which has that *rule*.
    pub fn reach(&self, owner: &Owner, rule: Option<&Rule>, game: &Game) -> Reach {
        if rule.is_some_and(|own| own.same_harbour) {
            return Reach::SameHarbour;
        }
        let radius = owner.radius.unwrap_or_default() as i64;
        if radius == 0 {
            return Reach::Free;
        }
        if self.which == Which::Anno1800 {
            return Reach::Tiles(radius);
        }
        // The first look of each; what is added once is not asked by the game.
        let built = owner.modules.iter().filter(|own| own.folder.is_none() && !own.is_added);
        let half = built.filter_map(|own| {
            let (_, wide) = span(&Ground::read(own.looks.first()?, game)?)?;
            Some(wide[0].max(wide[1]) as i64 / 2)
        });
        Reach::Tiles(radius + half.max().unwrap_or_default())
    }

    /// Whether the middle of a tile is within the radius around *owner*. None: as for `is_near`.
    pub(crate) fn is_tile_near(
        &self,
        reach: Reach,
        owner: [f64; 2],
        tile: [i64; 2],
    ) -> Option<bool> {
        let radius = match reach {
            Reach::Free => return Some(true),
            Reach::SameHarbour => return None,
            Reach::Tiles(own) => own,
        };
        let far = [0, 1].map(|axis| owner[axis] - (tile[axis] as f64 + self.half));
        Some(far[0] * far[0] + far[1] * far[1] <= (radius * radius) as f64)
    }

    /// Whether a module, turned already, may be put down at *place* for a building at *owner*, both
    /// on the map. None: *reach* asks for the harbour, which a map alone tells.
    pub fn is_near(
        &self,
        reach: Reach,
        owner: [f64; 2],
        module: &Ground,
        place: [f64; 2],
    ) -> Option<bool> {
        if !matches!(reach, Reach::Tiles(_)) {
            return (reach == Reach::Free).then_some(true);
        }
        let (least, wide) = span(module)?;
        let from = [0, 1].map(|axis| (place[axis] + least[axis]).floor() as i64);
        let to = [0, 1].map(|axis| (place[axis] + least[axis] + wide[axis]).ceil() as i64);
        let is_in = |tile| self.is_tile_near(reach, owner, tile) == Some(true);
        if self.which == Which::Anno117 {
            return Some(is_in([0, 1].map(|axis| (from[axis] + to[axis]).div_euclid(2))));
        }
        let all = (from[0]..to[0]).flat_map(|x| (from[1]..to[1]).map(move |z| [x, z]));
        let (near, far): (Vec<_>, Vec<_>) = all.partition(|own| is_in(*own));
        Some(near.len() >= far.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::footprints::Rules;
    use crate::layouts::{Layout, cities, islands, stamps};
    use crate::markers::{BUILDS, Markers};
    use crate::modules::Owners;
    use std::collections::HashMap;
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
    use std::path::Path;

    pub(super) const OF_117: Placement = Placement {
        which: Which::Anno117,
        slant: Some([std::f64::consts::FRAC_1_SQRT_2, 0.5]),
        half: 0.5,
    };

    fn ground(wide: f64, high: f64) -> Ground {
        let [x, z] = [wide / 2.0, high / 2.0];
        let outlines = vec![(BUILDS, vec![[-x, -z], [x, -z], [x, z], [-x, z]])];
        Ground::of(&Markers { outlines, ..Markers::default() }, Which::Anno117).unwrap()
    }

    #[test]
    fn a_slanted_piece_goes_to_the_nearer_grid() {
        // 2 by 2 takes 3 by 3; its first corner is 1.5 below its middle in z.
        let own = OF_117.slanted(&ground(2.0, 2.0), [10.0, 11.5], 1).unwrap();
        assert_eq!(own, Slanted { grid: Slant::Crossing, from: [20, 0], to: [23, 3] });
        let own = OF_117.slanted(&ground(2.0, 2.0), [10.5, 11.0], 1).unwrap();
        assert_eq!(own, Slanted { grid: Slant::Middle, from: [20, -1], to: [23, 2] });
        assert_eq!(OF_117.slanted(&ground(2.0, 2.0), [10.0, 11.5], 2), None);
        // A quarter further on the same place, its first corner is another one.
        let own = OF_117.slanted(&ground(2.0, 2.0), [10.0, 11.5], 3).unwrap();
        assert_eq!((own.grid, own.from), (Slant::Middle, [20, 0]));
    }

    #[test]
    fn each_game_counts_its_radius_its_way() {
        let of_1800 = Placement { which: Which::Anno1800, slant: None, half: 0.5 };
        let (own, reach) = (ground(2.0, 2.0), Reach::Tiles(3));
        // From a building at 0: tiles 2.5 and 3.5 away, half of them inside.
        assert_eq!(of_1800.is_near(reach, [0.0; 2], &own, [3.0, 0.0]), Some(true));
        assert_eq!(of_1800.is_near(reach, [0.0; 2], &own, [4.0, 0.0]), Some(false));
        // The tile past the middle alone: 3.5 on this side, 2.5 on the other.
        assert_eq!(OF_117.is_near(reach, [0.0; 2], &own, [3.0, 0.0]), Some(false));
        assert_eq!(OF_117.is_near(reach, [0.0; 2], &own, [-3.0, 0.0]), Some(true));
        assert_eq!(OF_117.is_near(Reach::Free, [0.0; 2], &own, [99.0, 0.0]), Some(true));
        assert_eq!(OF_117.is_near(Reach::SameHarbour, [0.0; 2], &own, [0.0; 2]), None);
    }

    fn eighths(turn: f32) -> i32 {
        (turn / FRAC_PI_4).round() as i32
    }

    /// The pieces of one farm on the slanted grid, the building first.
    fn pieces(
        own: &Layout,
        owners: &Owners,
        game: &Game,
        by: &Placement,
    ) -> Vec<(i64, Slanted, f64)> {
        let [x, _, z] = own.stands.map(f64::from);
        let owner = owners.numbered(own.owner).unwrap();
        let first = (own.owner, Ground::read(&owner.files[0], game).unwrap(), [x, z], own.turn);
        let rest = own.placed.iter().map(|one| {
            let its = Ground::read(own.file(owners, one).unwrap(), game).unwrap();
            let place = [x + f64::from(one.place[0]), z + f64::from(one.place[2])];
            (one.guid, its, place, one.turn)
        });
        let all = std::iter::once(first).chain(rest);
        let laid = |(guid, its, place, turn): (i64, Ground, [f64; 2], f32)| {
            let [x, z] = by.corner(&its, place, eighths(turn) / 2)?.1;
            let off = x.hypot(z);
            Some((guid, by.slanted(&its, place, eighths(turn))?, off))
        };
        all.filter_map(laid).collect()
    }

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn the_farms_of_the_games_stand_as_their_games_allow() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            let by = Placement::read(&game).unwrap();
            println!("PLACEMENT {:?}: {by:?}", game.which);
            let (owners, rules) = (Owners::read(&game).unwrap(), Rules::read(&game).unwrap());
            let all = [stamps, cities, islands].map(|read| read(&game, &owners)).concat();
            let mut told: HashMap<String, usize> = HashMap::new();
            let mut reaches: HashMap<i64, Reach> = HashMap::new();
            // Slanted pieces, those on another, not allowed there; how far the furthest had to go.
            let (mut slanted, mut wrong, mut most) = (0, [0; 2], 0.0_f64);
            for own in &all {
                let owner = owners.numbered(own.owner).unwrap();
                if eighths(own.turn) % 2 != 0 {
                    let its = pieces(own, &owners, &game, &by);
                    slanted += its.len();
                    for (at, (guid, one, off)) in its.iter().enumerate() {
                        *told.entry(format!("slanted {:?}", one.grid)).or_default() += 1;
                        most = most.max(*off);
                        wrong[0] += usize::from(its[..at].iter().any(|own| own.1.is_on(one)));
                        let may_be = rules.of(*guid).is_some_and(|own| one.may_be(own));
                        wrong[1] += usize::from(!may_be);
                    }
                    continue;
                }
                let reach = *reaches
                    .entry(own.owner)
                    .or_insert_with(|| by.reach(owner, rules.of(own.owner), &game));
                // A stamp has no place on a map: the building tells how it lies on the tiles.
                let Some(first) = Ground::read(&owner.files[0], &game) else { continue };
                let quarters = |turn: f32| (turn / FRAC_PI_2).round() as i32;
                let lies = first.turned(quarters(own.turn)).is_on_line;
                let at = lies.map(|own| if own { 1000.0 } else { 1000.5 });
                // How a slanted module counts is not known.
                for one in own.placed.iter().filter(|own| eighths(own.turn) % 2 == 0) {
                    let its = Ground::read(own.file(&owners, one).unwrap(), &game).unwrap();
                    let its = its.turned(quarters(one.turn));
                    let place = [0, 1].map(|axis| at[axis] + f64::from(one.place[2 * axis]));
                    assert_eq!(by.is_near(reach, at, &its, place), Some(true), "{}", owner.name);
                    *told.entry(format!("{reach:?} of {}", owner.name)).or_default() += 1;
                }
            }
            let mut told: Vec<_> = told.into_iter().collect();
            told.sort_unstable();
            told.iter().for_each(|(what, many)| println!("  {many} {what}"));
            println!("  {slanted} slanted, {wrong:?} wrong, {most} tiles off at most");
            assert_eq!((slanted > 0, wrong), (game.which == Which::Anno117, [0, 0]));
            assert!(most < 0.01);
        }
    }
}
