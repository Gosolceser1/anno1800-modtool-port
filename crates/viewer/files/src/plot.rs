//! May this module be put down here, and if not, why: for a user who lays the modules of a building
//! himself. Both games, each by its own files and numbers (`footprints`, `placement`, `modules`).
//!
//! What a piece takes is counted in quarters of tiles, cut by the two lines from corner to corner.
//! PROVEN (Anno 117, read 2026-12-29): the check of a place (0x14352af20) walks what a piece takes
//! with one function for both of its grids (0x14226e6c0), and both ways name a tile and one of its
//! quarters, 0 at +x, 1 at +z, 2 at -x, 3 at -z (four bytes at 0x14555fc30, in the top three bits
//! of a number):
//! - a straight piece names all four of each of its tiles (0x14226ea00);
//! - a slanted one goes through the same tiles row by row and names of those at its border only the
//!   quarters inside (0x142271600). One step of the slanted grid by one is two quarters, on both
//!   sides of the line between two tiles.
//!
//! So a straight and a slanted piece are on each other when both take the same quarter. INFERRED:
//! that the game refuses then; what it asks for each quarter (0x143574620) leads to code that was
//! not read. All farms that the games ship hold to it (test below).
//!
//! In Anno 1800 no piece is slanted, and all four quarters of a tile go together.
//!
//! **Without a radius** (`ModuleBuildRadius` 0, "if modules have to be build adjacent" in the words
//! of the studio's properties-toolone.xml) every module has to hang on the building: it shares a
//! border with it, or with a module that hangs on it. PROVEN 2026-12-29 (Anno 1800 0x14108dcc0,
//! Anno 117 0x143603540): starting from the building, what touches is taken off a list, then what
//! touches that; while one builds, all that is left loses its mark that it may stand (0x140b467e0
//! and 0x14351cdb4 write 0). A corner on a corner is not enough. What two pieces need to touch:
//! `touches`.
//!
//! Not told here, because a map says it: the kind of ground, whose land it is, and the harbour of a
//! building whose modules may stand anywhere in it (`Plot::reach`).
use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_4;
use std::f64::consts::FRAC_1_SQRT_2;

use crate::footprints::{Ground, Rule, Rules};
use crate::game::{Game, Which};
use crate::layouts::Placed;
use crate::markers::Markers;
use crate::modules::Owner;
use crate::placement::{Placement, Reach, Slanted};

/// A quarter of a tile: the least corner of the tile, x and z, and which of the four.
pub type Quarter = ([i64; 2], u8);

/// Why the game would not let a piece stand there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// By the building itself, or by the piece with that place in the list.
    Taken(Option<usize>),
    /// Anno 1800: it is too high for the gate over it, or what stands there for this gate.
    TooTall(Option<usize>),
    TooFar,
    /// No radius is set, and it touches neither the building nor a piece that hangs on it.
    Loose,
    /// So many of its kind may stand, and do.
    Full(u32),
    /// It may not be turned so (`BuildModePlacement`), or the game has no slanted grid.
    NotOnThisGrid,
    /// It names no ground of its own: the game draws its border, or its look is not shipped.
    NoGround,
    /// Nothing else speaks against it, but this could not be told.
    Unknown(&'static str),
}

const NO_RADIUS: &str = "whether the slanted piece is near enough";
/// The studio's properties-toolone.xml says "set to 0 for unlimited modules"; not read in the exe.
const NO_LIMIT: &str = "whether a limit of 0 lets any number stand";
const NO_NEIGHBOUR: &str = "whether it touches a piece that names no ground";
const NO_SHAPE: &str = "what a slanted piece takes that is no rectangle";

/// How a piece lies: its ends in tiles, or on the slanted grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lies {
    Straight([i64; 2], [i64; 2]),
    Slanted([i64; 2], [i64; 2]),
}

/// Whether two pieces share a piece of their border. On one grid (Anno 1800 0x141faa980, Anno 117
/// 0x1422a08d0): along one axis they meet or cover each other, along the other they cover each
/// other. A straight and a slanted one (Anno 117) meet in a point: a corner of one lies on a side
/// of the other, not at its end (0x1422a0ae0 to 0x1422a0c11).
fn touches(one: Lies, other: Lies) -> bool {
    let (from, to, least, most) = match (one, other) {
        (Lies::Straight(from, to), Lies::Slanted(least, most))
        | (Lies::Slanted(least, most), Lies::Straight(from, to)) => (from, to, least, most),
        (Lies::Straight(from, to), Lies::Straight(least, most))
        | (Lies::Slanted(from, to), Lies::Slanted(least, most)) => {
            let shared = [0, 1].map(|axis| to[axis].min(most[axis]) - from[axis].max(least[axis]));
            return shared.iter().all(|own| *own >= 0) && shared != [0, 0];
        }
    };
    let ([x0, z0], [x1, z1], [a0, b0], [a1, b1]) = (from, to, least, most);
    let is_in = |own: i64, from: i64, to: i64| from < own && own < to;
    let (x0_2, z0_2, x1_2, z1_2) = (2 * x0, 2 * z0, 2 * x1, 2 * z1);
    x1 + z1 == a0 && is_in(z1 - x1, b0, b1)
        || x0 + z0 == a1 && is_in(z0 - x0, b0, b1)
        || z1 - x0 == b0 && is_in(z1 + x0, a0, a1)
        || z0 - x1 == b1 && is_in(z0 + x1, a0, a1)
        || a1 - b0 == x0_2 && is_in(a1 + b0, z0_2, z1_2)
        || a0 - b1 == x1_2 && is_in(a0 + b1, z0_2, z1_2)
        || a1 + b1 == z0_2 && is_in(a1 - b1, x0_2, x1_2)
        || a0 + b0 == z1_2 && is_in(a0 - b0, x0_2, x1_2)
}

/// What is known of a building or a module, by its look. Its places are those of the map.
#[derive(Clone, Debug)]
pub struct Piece {
    /// Which limit counts it.
    kind: String,
    ground: Option<Ground>,
    /// Nothing else may stand where it does.
    blocks: bool,
    /// Whether it may stand straight and slanted. None: the game has one grid.
    grids: Option<[bool; 3]>,
    /// Anno 1800, a gate: how high what stands below it may be.
    arch: Option<f64>,
    /// How high it is where that is asked. None: its .ifo does not say.
    tall: Option<f64>,
}

/// A building on the tiles, with all that says how its modules may lie. Places are those of
/// `Placed`: from the building, in the directions of the map.
#[derive(Clone, Debug)]
pub struct Plot {
    which: Which,
    placement: Placement,
    pub reach: Reach,
    /// Where the building stands on the map, and its `Direction` in eighths.
    pub stands: [f64; 2],
    own: Piece,
    eighths: i32,
    /// By number, then by look.
    pieces: HashMap<i64, Vec<Piece>>,
    limits: HashMap<String, u32>,
}

/// A `Direction` in radians as eighths, to the nearest.
pub fn eighths(turn: f32) -> i32 {
    ((turn / FRAC_PI_4).round() as i32).rem_euclid(8)
}

/// How high an object reaches: Anno 1800 takes it from the box around its model (0x140cab8f0: its middle and its half
/// height, read by 0x140ca9660).
fn top(markers: &Markers) -> Option<f64> {
    let own = markers.boxes.iter().find(|own| own.kind == "MeshBoundingBox")?;
    Some(own.place[1] + own.half[1])
}

/// The two quarters that a step of the slanted grid by one takes.
fn halves([along, up]: [i64; 2]) -> [Quarter; 2] {
    let (x, z) = ((along - up).div_euclid(2), (along + up).div_euclid(2));
    if (along - up) % 2 == 0 {
        [([x - 1, z], 0), ([x, z], 2)]
    } else {
        [([x, z], 1), ([x, z + 1], 3)]
    }
}

/// A place of a piece that is turned by its quarters already: by the eighth that is left, and put
/// down.
fn turned([x, z]: [f64; 2], place: [f64; 2], eighths: i32) -> [f64; 2] {
    // Straight without a rounded sine.
    let [sin, cos] = if eighths % 2 == 0 { [0.0, 1.0] } else { [FRAC_1_SQRT_2; 2] };
    [x * cos - z * sin + place[0], x * sin + z * cos + place[1]]
}

fn of_slanted(own: &Slanted) -> Vec<Quarter> {
    let rows = own.from[1]..own.to[1];
    rows.flat_map(|up| (own.from[0]..own.to[0]).flat_map(move |along| halves([along, up])))
        .collect()
}

/// Whether it takes all tiles between its ends.
fn is_rectangle(ground: &Ground) -> bool {
    let many = |axis: usize| {
        let all: HashSet<i64> = ground.tiles.iter().map(|own| own[axis].floor() as i64).collect();
        all.len()
    };
    many(0) * many(1) == ground.tiles.len()
}

impl Piece {
    fn new(kind: &str, ground: Option<Ground>, rule: Option<&Rule>, tall: Option<f64>) -> Self {
        Self {
            arch: rule.and_then(|own| own.arch),
            tall: rule.and_then(|own| own.counts_as).or(tall),
            kind: kind.into(),
            ground,
            blocks: rule.is_none_or(|own| own.blocks),
            grids: rule.and_then(|own| own.grids),
        }
    }

    /// The building *guid*, of whose look the .ifo says these *markers*.
    pub fn of(markers: &Markers, guid: i64, rules: &Rules, which: Which) -> Self {
        Self::new("", Ground::of(markers, which), rules.of(guid), top(markers))
    }

    /// The building *guid* with its look *cfg*. Reads the .ifo: slow, to be made once.
    pub fn read(cfg: &str, guid: i64, rules: &Rules, game: &Game) -> Self {
        Self::of(&Markers::read(cfg, game), guid, rules, game.which)
    }

    pub fn has_ground(&self) -> bool {
        self.ground.is_some()
    }

    /// Of which of the two, this one and the *other*, the whole rectangle counts and not only its own tiles, when they
    /// are too near to each other. Anno 1800, 0x140b1d410 (confirmed 2026-12-30): that of a gate below which something
    /// higher than its arch would stand (0x140b1d5ad, 0x140b1d729; just as high still fits), and of two gates both
    /// (0x140b1d599).
    pub fn is_whole(&self, other: &Self) -> [bool; 2] {
        let is_over = |gate: &Self, one: &Self| {
            gate.arch.is_some_and(|arch| one.tall.is_some_and(|own| own > arch))
        };
        if self.arch.is_some() && other.arch.is_some() {
            return [true; 2];
        }
        [is_over(self, other), is_over(other, self)]
    }

    /// `takes` of the whole rectangle around it: a gate leaves out the tiles below its arch. Only Anno 1800 asks for
    /// that, where nothing is slanted.
    pub fn takes_whole(
        &self,
        by: &Placement,
        place: [f64; 2],
        eighths: i32,
    ) -> Result<Vec<Quarter>, Why> {
        self.ground.as_ref().ok_or(Why::NoGround)?;
        match self.lies(by, place, eighths.rem_euclid(8)).ok_or(Why::NotOnThisGrid)? {
            Lies::Straight([x0, z0], [x1, z1]) => {
                let tiles = (z0..z1).flat_map(|z| (x0..x1).map(move |x| [x, z]));
                Ok(tiles.flat_map(|tile| [0, 1, 2, 3].map(|own| (tile, own))).collect())
            }
            Lies::Slanted(..) => self.takes(by, place, eighths),
        }
    }

    /// Whether nothing else may stand where it does.
    pub fn blocks(&self) -> bool {
        self.blocks
    }

    /// Whether the game lets it stand straight, and an eighth of a turn from that.
    pub fn may_stand(&self) -> [bool; 2] {
        let grids = self.ground.as_ref().map(|_| self.grids);
        grids.map_or([false; 2], |own| own.map_or([true, false], |[a, b, c]| [a, b || c]))
    }

    /// Where it goes that is held at *place*: the nearest where it lies on the tiles, or for odd
    /// *eighths* on the nearer of the two slanted grids. None: it names no ground, or the game does
    /// not turn it so.
    pub fn snaps(&self, by: &Placement, place: [f64; 2], eighths: i32) -> Option<[f64; 2]> {
        let ground = self.ground.as_ref()?;
        let eighths = eighths.rem_euclid(8);
        if eighths % 2 != 0 {
            return by.snapped(ground, place, eighths);
        }
        let is_on_line = ground.turned(eighths / 2).is_on_line;
        let to = |axis: usize| {
            if is_on_line[axis] { place[axis].round() } else { place[axis].floor() + 0.5 }
        };
        Some([to(0), to(1)])
    }

    /// Its border as it lies there. Empty: it names none.
    pub fn border(&self, place: [f64; 2], eighths: i32) -> Vec<Vec<[f64; 2]>> {
        let ground = self.ground.as_ref().map(|own| own.turned(eighths.rem_euclid(8) / 2));
        let all = ground.map(|own| own.outlines).unwrap_or_default().into_iter();
        all.map(|own| own.into_iter().map(|at| turned(at, place, eighths)).collect()).collect()
    }

    /// What it takes as it lies there: its tiles, or the steps of the slanted grid, each by its
    /// four corners. Empty: it names no ground, or may not be turned so.
    pub fn tiles(&self, by: &Placement, place: [f64; 2], eighths: i32) -> Vec<[[f64; 2]; 4]> {
        let (from, to, is_slanted) = match self.lies(by, place, eighths.rem_euclid(8)) {
            Some(Lies::Straight(from, to)) => (from, to, false),
            Some(Lies::Slanted(from, to)) => (from, to, true),
            None => return Vec::new(),
        };
        let corner = |a: i64, b: i64| {
            let (a, b) = (a as f64, b as f64);
            if is_slanted { [(a - b) / 2.0, (a + b) / 2.0] } else { [a, b] }
        };
        let square =
            |a, b| [corner(a, b), corner(a + 1, b), corner(a + 1, b + 1), corner(a, b + 1)];
        let rows = from[1]..to[1];
        rows.flat_map(|b| (from[0]..to[0]).map(move |a| square(a, b))).collect()
    }

    /// What it takes, put down at that *place* of the map. Err: why that is not known.
    pub fn takes(
        &self,
        by: &Placement,
        place: [f64; 2],
        eighths: i32,
    ) -> Result<Vec<Quarter>, Why> {
        let ground = self.ground.as_ref().ok_or(Why::NoGround)?;
        if eighths % 2 != 0 {
            let own = by.slanted(ground, place, eighths).ok_or(Why::NotOnThisGrid)?;
            let is_known = is_rectangle(ground);
            return is_known.then(|| of_slanted(&own)).ok_or(Why::Unknown(NO_SHAPE));
        }
        let ground = ground.turned(eighths / 2);
        let tiles = ground.tiles.iter();
        let tiles = tiles.map(|own| [0, 1].map(|axis| (own[axis] + place[axis]).floor() as i64));
        Ok(tiles.flat_map(|tile| [0, 1, 2, 3].map(|own| (tile, own))).collect())
    }

    /// None: it names no ground, or the game does not turn it so.
    fn lies(&self, by: &Placement, place: [f64; 2], eighths: i32) -> Option<Lies> {
        let ground = self.ground.as_ref()?;
        if eighths % 2 != 0 {
            let own = by.slanted(ground, place, eighths)?;
            return Some(Lies::Slanted(own.from, own.to));
        }
        let ground = ground.turned(eighths / 2);
        let tile = |own: &[f64; 2]| [0, 1].map(|axis| (own[axis] + place[axis]).floor() as i64);
        let each = |axis: usize| ground.tiles.iter().map(move |own| tile(own)[axis]);
        let from = [each(0).min()?, each(1).min()?];
        Some(Lies::Straight(from, [each(0).max()? + 1, each(1).max()? + 1]))
    }

    /// Whether it may be turned so there.
    pub fn may_be(&self, by: &Placement, place: [f64; 2], eighths: i32) -> bool {
        match (self.grids, eighths % 2 == 0) {
            (None, is_straight) => is_straight,
            (Some([straight, ..]), true) => straight,
            (Some(grids), false) => {
                let own = self.ground.as_ref().and_then(|own| by.slanted(own, place, eighths));
                own.is_some_and(|own| own.is_allowed(grids))
            }
        }
    }
}

impl Plot {
    /// The building alone, with its look *cfg* and not turned. Reads the .ifo of each look: slow, to
    /// be made once. Err: what was not found.
    pub fn new(
        game: &Game,
        owner: &Owner,
        cfg: &str,
        rules: &Rules,
        placement: &Placement,
    ) -> Result<Self, String> {
        let piece = |guid: i64, kind: &str, markers: Option<Markers>| {
            let ground = markers.as_ref().and_then(|own| Ground::of(own, game.which));
            Piece::new(kind, ground, rules.of(guid), markers.as_ref().and_then(top))
        };
        let markers = Markers::read(cfg, game);
        let ground =
            Ground::of(&markers, game.which).ok_or("NOT FOUND: the ground of the building")?;
        let stands = ground.is_on_line.map(|own| if own { 0.0 } else { 0.5 });
        let looks = owner.modules.iter().map(|own| {
            let looks = own.looks.iter().map(|look| {
                let is_there = own.folder.is_none() && own.files.contains(look);
                piece(own.guid, &own.kind, is_there.then(|| Markers::read(look, game)))
            });
            (own.guid, looks.collect())
        });
        Ok(Self {
            which: game.which,
            placement: *placement,
            reach: placement.reach(owner, rules.of(owner.guid), game),
            stands,
            own: piece(owner.guid, "", Some(markers)),
            eighths: 0,
            pieces: looks.collect(),
            limits: owner.limits.clone(),
        })
    }

    /// The same building elsewhere on a map, turned by eighths of `Direction`.
    pub fn moved(mut self, stands: [f64; 2], eighths: i32) -> Self {
        (self.stands, self.eighths) = (stands, eighths.rem_euclid(8));
        self
    }

    fn piece(&self, (guid, look): (i64, usize)) -> Option<&Piece> {
        self.pieces.get(&guid)?.get(look)
    }

    fn on_map(&self, place: [f64; 2]) -> [f64; 2] {
        [0, 1].map(|axis| place[axis] + self.stands[axis])
    }

    fn laid(&self, own: &Placed) -> Option<(&Piece, [f64; 2], i32)> {
        let place = self.on_map([own.place[0].into(), own.place[2].into()]);
        Some((self.piece((own.guid, own.variation))?, place, eighths(own.turn)))
    }

    /// Where such a piece goes that is held at *place*: the nearest where it lies on the tiles, or
    /// for odd *eighths* on the nearer of the two slanted grids. None: it names no ground, or the
    /// game does not turn it so.
    pub fn snaps(&self, piece: (i64, usize), place: [f64; 2], eighths: i32) -> Option<[f64; 2]> {
        let to = self.piece(piece)?.snaps(&self.placement, self.on_map(place), eighths)?;
        Some([0, 1].map(|axis| to[axis] - self.stands[axis]))
    }

    /// Why the game would refuse that *piece*, a number and one of its looks, at *place* beside
    /// what is *laid*. None: it may stand there. A place on the grid comes from `snaps`.
    pub fn refuses(
        &self,
        laid: &[Placed],
        piece: (i64, usize),
        place: [f64; 2],
        eighths: i32,
    ) -> Option<Why> {
        let Some(own) = self.piece(piece) else { return Some(Why::NoGround) };
        let (at, eighths) = (self.on_map(place), eighths.rem_euclid(8));
        if own.ground.is_none() {
            return Some(Why::NoGround);
        }
        if !own.may_be(&self.placement, at, eighths) {
            return Some(Why::NotOnThisGrid);
        }
        let takes = match own.takes(&self.placement, at, eighths) {
            Ok(own) => own.into_iter().collect::<HashSet<_>>(),
            Err(why) => return Some(why),
        };
        let (here, turn, mut unknown) = (at, eighths, None);
        let house = (&self.own, self.stands, self.eighths);
        let others =
            laid.iter().enumerate().filter_map(|(at, own)| Some((Some(at), self.laid(own)?)));
        for (whose, (one, at, eighths)) in std::iter::once((None, house)).chain(others) {
            if !one.blocks {
                continue;
            }
            let whole = own.is_whole(one);
            if whole != [false; 2] {
                let takes = |one: &Piece, at, eighths, is_whole| {
                    let takes = if is_whole { Piece::takes_whole } else { Piece::takes };
                    takes(one, &self.placement, at, eighths).unwrap_or_default()
                };
                let own = takes(own, here, turn, whole[0]);
                if takes(one, at, eighths, whole[1]).iter().any(|its| own.contains(its)) {
                    return Some(Why::TooTall(whose));
                }
                continue;
            }
            match one.takes(&self.placement, at, eighths) {
                Ok(its) if its.iter().any(|own| takes.contains(own)) => {
                    return Some(Why::Taken(whose));
                }
                Err(why @ Why::Unknown(_)) => unknown = Some(why),
                Ok(_) | Err(_) => {}
            }
        }
        match self.is_near(own, at, eighths, &takes) {
            Some(true) => {}
            Some(false) => return Some(Why::TooFar),
            None => unknown = unknown.or(Some(Why::Unknown(NO_RADIUS))),
        }
        if self.reach == Reach::Free
            && let Some(lies) = own.lies(&self.placement, at, eighths)
        {
            let hang = self.hanging(laid);
            if !self.is_beside(lies, laid, &hang) {
                if !hang.contains(&None) {
                    return Some(Why::Loose);
                }
                unknown = unknown.or(Some(Why::Unknown(NO_NEIGHBOUR)));
            }
        }
        let limit = self.limits.get(&own.kind).copied();
        if limit == Some(0) {
            unknown = unknown.or(Some(Why::Unknown(NO_LIMIT)));
        }
        let known = laid.iter().filter_map(|own| self.laid(own));
        let many = known.filter(|one| one.0.kind == own.kind).count();
        if let Some(most) = limit.filter(|most| *most > 0 && many >= *most as usize) {
            return Some(Why::Full(most));
        }
        unknown
    }

    fn lies(&self, own: &Placed) -> Option<Lies> {
        let (own, place, eighths) = self.laid(own)?;
        own.lies(&self.placement, place, eighths)
    }

    /// Whether what lies so touches the building or one of *laid* that hangs on it.
    fn is_beside(&self, lies: Lies, laid: &[Placed], hang: &[Option<bool>]) -> bool {
        let house = self.own.lies(&self.placement, self.stands, self.eighths);
        let known = laid.iter().zip(hang).filter(|own| *own.1 == Some(true));
        house
            .into_iter()
            .chain(known.filter_map(|own| self.lies(own.0)))
            .any(|own| touches(own, lies))
    }

    /// Of each of *laid*, whether it hangs on the building; the game keeps no others where no
    /// radius is set. Where one is, all do. None: not known, because of a piece without a ground.
    pub fn hanging(&self, laid: &[Placed]) -> Vec<Option<bool>> {
        if self.reach != Reach::Free {
            return vec![Some(true); laid.len()];
        }
        let lies: Vec<Option<Lies>> = laid.iter().map(|own| self.lies(own)).collect();
        let mut found = vec![false; laid.len()];
        let mut from = Vec::from_iter(self.own.lies(&self.placement, self.stands, self.eighths));
        while let Some(one) = from.pop() {
            for (at, own) in lies.iter().enumerate() {
                if let Some(own) = own.filter(|own| !found[at] && touches(one, *own)) {
                    found[at] = true;
                    from.push(own);
                }
            }
        }
        let is_known = lies.iter().all(Option::is_some);
        found.into_iter().map(|own| (own || is_known).then_some(own)).collect()
    }

    /// Whether the radius lets it stand. None: not known. A building whose modules may stand
    /// anywhere in its harbour has no radius.
    fn is_near(
        &self,
        own: &Piece,
        place: [f64; 2],
        eighths: i32,
        takes: &HashSet<Quarter>,
    ) -> Option<bool> {
        if self.reach == Reach::SameHarbour {
            return Some(true);
        }
        if eighths % 2 == 0 {
            let ground = own.ground.as_ref()?.turned(eighths / 2);
            return self.placement.is_near(self.reach, self.stands, &ground, place);
        }
        // The game asks for the tile in the middle of a box around the piece. How it makes that box
        // was not read. So it is told only where that tile and all around it say the same.
        let middle = |axis: usize| {
            let all = || takes.iter().map(|own| own.0[axis]);
            Some((all().min()? + all().max()? + 1).div_euclid(2))
        };
        let (x, z) = (middle(0)?, middle(1)?);
        let mut around = (-1..=1).flat_map(|a| (-1..=1).map(move |b| [x + a, z + b]));
        let is_in = |tile| self.placement.is_tile_near(self.reach, self.stands, tile);
        let first = is_in([x, z])?;
        around.all(|own| is_in(own) == Some(first)).then_some(first)
    }

    /// The piece that lies there: its place in the list.
    pub fn at(&self, laid: &[Placed], place: [f64; 2]) -> Option<usize> {
        let [x, z] = self.on_map(place);
        let tile = [x.floor(), z.floor()];
        let (x, z) = (x - tile[0] - 0.5, z - tile[1] - 0.5);
        let quarter = if x.abs() > z.abs() {
            if x > 0.0 { 0 } else { 2 }
        } else if z > 0.0 {
            1
        } else {
            3
        };
        let there = (tile.map(|own| own as i64), quarter);
        let takes = |own: &Placed| {
            let (own, place, eighths) = self.laid(own)?;
            own.takes(&self.placement, place, eighths).ok()
        };
        laid.iter().rposition(|own| takes(own).is_some_and(|own| own.contains(&there)))
    }

    /// Whether the game lets it stand straight, and an eighth of a turn from that.
    pub fn may_stand(&self, piece: (i64, usize)) -> [bool; 2] {
        self.piece(piece).map_or([false; 2], Piece::may_stand)
    }

    /// The border of a piece as it lies there, seen from the building. Empty: it names none.
    pub fn border(&self, piece: (i64, usize), place: [f64; 2], eighths: i32) -> Vec<Vec<[f64; 2]>> {
        self.piece(piece).map(|own| own.border(place, eighths)).unwrap_or_default()
    }

    /// What a piece takes as it lies there, seen from the building: its tiles, or the steps of the
    /// slanted grid, each by its four corners. Empty: it names no ground, or may not be turned so.
    pub fn tiles(&self, piece: (i64, usize), place: [f64; 2], eighths: i32) -> Vec<[[f64; 2]; 4]> {
        let own = self.piece(piece);
        let own = own.map(|own| own.tiles(&self.placement, self.on_map(place), eighths));
        let seen = |own: [f64; 2]| [own[0] - self.stands[0], own[1] - self.stands[1]];
        own.unwrap_or_default().into_iter().map(|own| own.map(seen)).collect()
    }

    pub fn has_slanted_grid(&self) -> bool {
        self.which == Which::Anno117
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layouts::{Layout, cities, islands, stamps};
    use crate::markers::BUILDS;
    use crate::modules::Owners;
    use crate::scene::{Stand, TURNS, offset, turns};
    use std::path::Path;
    use std::time::Instant;

    fn piece(wide: f64, high: f64) -> Piece {
        let [x, z] = [wide / 2.0, high / 2.0];
        let outlines = vec![(BUILDS, vec![[-x, -z], [x, -z], [x, z], [-x, z]])];
        let ground = Ground::of(&Markers { outlines, ..Markers::default() }, Which::Anno117);
        let kind = "main".into();
        Piece { kind, ground, blocks: true, grids: Some([true; 3]), arch: None, tall: None }
    }

    #[test]
    fn a_gate_lets_only_low_things_stand_below_it() {
        // Two posts with a tile between them, as wall_gate_v01.
        let post = |x: f64| [[x, -0.5], [x + 1.0, -0.5], [x + 1.0, 0.5], [x, 0.5]].to_vec();
        let outlines = vec![(BUILDS, post(-1.5)), (BUILDS, post(0.5))];
        let ground = Ground::of(&Markers { outlines, ..Markers::default() }, Which::Anno117);
        let gate = Piece { ground, arch: Some(1.0), tall: Some(1.0), ..piece(1.0, 1.0) };
        let hut = |tall: f64| Piece { tall: Some(tall), ..piece(1.0, 1.0) };
        let own = |stands: &Piece, comes: &Piece, x: f32| {
            let placed = Placed { guid: 7, variation: 0, place: [x, 0.0, 0.5], turn: 0.0 };
            let mut own = plot();
            own.stands = [10.5, 10.5];
            own.own = piece(1.0, 1.0);
            own.pieces = HashMap::from([(7, vec![stands.clone()]), (8, vec![comes.clone()])]);
            own.refuses(&[placed], (8, 0), [0.5, 0.5], 0)
        };
        let too_tall = Some(Why::TooTall(Some(0)));
        assert_eq!(own(&gate, &hut(1.0), 0.5), None); // as high as the arch
        assert_eq!(own(&gate, &hut(1.1), 0.5), too_tall);
        assert_eq!(own(&hut(1.1), &gate, 0.5), too_tall); // the gate comes later
        assert_eq!(own(&hut(1.0), &gate, 0.5), None);
        assert_eq!(own(&gate, &hut(0.5), 1.5), Some(Why::Taken(Some(0)))); // on a post
        assert_eq!(own(&gate, &hut(9.0), 2.5), None); // beside it
        // Two gates never share the ground below them.
        assert_eq!(own(&gate, &gate, 1.5), too_tall);
    }

    /// A building of 2 by 2 on a crossing; 7 is a field of 2 by 2, of which three may stand.
    fn plot() -> Plot {
        Plot {
            which: Which::Anno117,
            placement: Placement::of_117(),
            reach: Reach::Tiles(6),
            stands: [0.0; 2],
            own: piece(2.0, 2.0),
            eighths: 0,
            pieces: HashMap::from([(7, vec![piece(2.0, 2.0)])]),
            limits: HashMap::from([("main".into(), 3)]),
        }
    }

    fn field(x: f32, z: f32, eighths: i32) -> Placed {
        Placed { guid: 7, variation: 0, place: [x, 0.0, z], turn: eighths as f32 * FRAC_PI_4 }
    }

    #[test]
    fn a_step_of_the_slanted_grid_is_two_quarters() {
        // Between the lines x + z = 0 and 1, z - x = 0 and 1: around the line from (0, 0) to (0, 1).
        assert_eq!(halves([0, 0]), [([-1, 0], 0), ([0, 0], 2)]);
        // One further to +x and +z: around that from (0, 1) to (1, 1).
        assert_eq!(halves([1, 0]), [([0, 0], 1), ([0, 1], 3)]);
        // No quarter is taken by two steps.
        let own = Slanted { grid: crate::placement::Slant::Crossing, from: [-3, -2], to: [4, 5] };
        let all = of_slanted(&own);
        let each: HashSet<_> = all.iter().collect();
        assert_eq!((all.len(), each.len()), (98, 98));
        // Each lies where its step is.
        let middle = |(tile, own): Quarter| {
            let away = [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]][usize::from(own)];
            [0, 1].map(|axis| tile[axis] as f64 + 0.5 + away[axis] / 3.0)
        };
        for step in [[0, 0], [1, 0], [-3, 2], [4, -1], [-2, -5]] {
            for [x, z] in halves(step).map(middle) {
                assert_eq!([(x + z).floor() as i64, (z - x).floor() as i64], step);
            }
        }
    }

    #[test]
    fn straight_and_slanted_pieces_know_each_other() {
        let own = plot();
        assert_eq!(own.refuses(&[], (7, 0), [2.0, 0.0], 0), None);
        assert_eq!(own.refuses(&[], (7, 0), [1.0, 0.0], 0), Some(Why::Taken(None)));
        // Its corner is 1.5 from its middle: at 1.5 it reaches into the building, at 2.5 it only
        // touches it.
        let near = own.snaps((7, 0), [1.5, 0.0], 1).unwrap();
        assert_eq!(near, [1.5, 0.0]);
        assert_eq!(own.refuses(&[], (7, 0), near, 1), Some(Why::Taken(None)));
        assert_eq!(own.snaps((7, 0), [2.0, 0.0], 1), Some([2.5, 0.0]));
        assert_eq!(own.refuses(&[], (7, 0), [2.5, 0.0], 1), None);
        let far = own.snaps((7, 0), [3.0, 0.0], 1).unwrap();
        assert_eq!(own.refuses(&[], (7, 0), far, 1), None);
        // The other way round.
        let laid = [field(far[0] as f32, far[1] as f32, 1)];
        assert_eq!(own.refuses(&laid, (7, 0), [4.0, 0.0], 0), Some(Why::Taken(Some(0))));
        assert_eq!(own.refuses(&laid, (7, 0), [-2.0, 0.0], 0), None);
        assert_eq!(own.at(&laid, far), Some(0));
        assert_eq!(own.at(&laid, [-2.0, 0.0]), None);
    }

    #[test]
    fn a_piece_is_drawn_where_it_takes_its_quarters() {
        let mut own = plot();
        assert_eq!(own.may_stand((7, 0)), [true, true]);
        assert_eq!(own.may_stand((8, 0)), [false, false]);
        let straight = own.tiles((7, 0), [2.0, 0.0], 0);
        assert_eq!(straight.len(), 4);
        assert!(straight.contains(&[[1.0, -1.0], [2.0, -1.0], [2.0, 0.0], [1.0, 0.0]]));
        // The slanted one takes 3 by 3 steps of 0.707: its border, 2 long, lies within them.
        let far = |all: Vec<[f64; 2]>| {
            all.iter().map(|[x, z]| (x - 2.5).abs() + z.abs()).fold(0.0, f64::max)
        };
        let slanted = own.tiles((7, 0), [2.5, 0.0], 1);
        assert_eq!((slanted.len(), far(slanted.concat())), (9, 1.5));
        let border = far(own.border((7, 0), [2.5, 0.0], 1).concat());
        assert!((border - 2.0_f64.sqrt()).abs() < 1e-9);
        own.pieces.get_mut(&7).unwrap()[0].grids = None;
        assert_eq!(own.may_stand((7, 0)), [true, false]);
    }

    #[test]
    fn a_scene_holds_a_slanted_piece() {
        let by = Placement::of_117();
        let held = |piece: &Piece, x: f64, z: f64, turn: f64| {
            let own =
                Stand { cfg: "a.cfg".into(), x, z, turn, farm: 0 }.snapped_on(piece, &by, [0.0; 2]);
            [own.x, own.z, own.turn]
        };
        let mut own = piece(2.0, 2.0);
        assert_eq!(turns(&own).len(), 8);
        assert_eq!(held(&own, 2.2, 0.1, 40.0), [2.5, 0.0, 45.0]);
        assert_eq!(held(&own, -2.2, 0.1, 400.0), [-2.5, 0.0, 45.0]);
        assert_eq!(held(&own, 2.2, 0.1, 350.0), [2.0, 0.0, 0.0]);
        // Only one of the two slanted grids: the other places are half a tile across.
        own.grids = Some([true, true, false]);
        let one = held(&own, 2.2, 0.1, 45.0);
        own.grids = Some([true, false, true]);
        let other = held(&own, 2.2, 0.1, 45.0);
        assert_ne!(one, other);
        for [x, z, _] in [one, other] {
            assert!((x - 2.2_f64).hypot(z - 0.1) < 1.0);
        }
        // Straight only, as all of Anno 1800, and an odd width stands on the middle of a tile.
        own.grids = None;
        assert_eq!(turns(&own), TURNS);
        assert_eq!(held(&own, 2.2, 0.1, 44.0), [2.0, 0.0, 0.0]);
        assert_eq!(held(&piece(3.0, 2.0), 2.2, 0.1, 0.0), [2.5, 0.0, 0.0]);
        assert_eq!(held(&piece(3.0, 2.0), 2.2, 0.1, 90.0), [2.0, 0.5, 90.0]);
    }

    #[test]
    fn what_is_put_on_the_tiles_of_a_scene_stays_there() {
        let (by, own) = (Placement::of_117(), piece(2.0, 2.0));
        let stand = |x: f64, z: f64, turn: f64| Stand { cfg: "a.cfg".into(), x, z, turn, farm: 0 };
        // The slanted one comes first and stands on no tile; the straight one says where they begin.
        let all = [stand(7.1, 0.3, 45.0), stand(0.4, 0.4, 90.0)];
        let of = |all: &[Stand]| {
            offset(&all.iter().map(|one| (one, Some(&own))).collect::<Vec<_>>(), &by)
        };
        let off = of(&all);
        let near =
            |one: [f64; 2], other: [f64; 2]| (one[0] - other[0]).hypot(one[1] - other[1]) < 1e-5;
        assert!(near(off, [0.4, -0.4]), "{off:?}");
        let put = all.each_ref().map(|one| one.snapped_on(&own, &by, off));
        assert!(near([put[1].x, put[1].z], [0.4, 0.4]));
        for one in &put {
            let at = own.snaps(&by, one.on_map(off), eighths(one.turn.to_radians() as f32));
            assert!(near(at.unwrap(), one.on_map(off)), "{one:?}");
            let again = one.snapped_on(&own, &by, off);
            assert!(near([again.x, again.z], [one.x, one.z]) && again.turn == one.turn);
        }
        assert!(near(of(&put), off));
        assert_eq!(offset(&[(&all[0], None)], &by), [0.0; 2]);
    }

    #[test]
    #[ignore = "needs the games"]
    fn buildings_of_the_games_stay_where_a_scene_puts_them() {
        use crate::catalogue::{Catalogue, Rank};
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            let (rules, by) = (Rules::read(&game).unwrap(), Placement::read(&game).unwrap());
            let catalogue = Catalogue::read(&game).unwrap();
            let built = catalogue.things.iter().filter(|own| own.rank == Rank::Built);
            // How many there are, may stand slantwise, and may not stand where they were put.
            let mut many = [0; 3];
            for thing in built {
                let (Some(cfg), Some(guid)) = (thing.files.first(), thing.guids.first()) else {
                    continue;
                };
                let own = Piece::read(cfg, *guid, &rules, &game);
                if !own.has_ground() {
                    continue;
                }
                let all = turns(&own);
                many[0] += 1;
                many[1] += usize::from(own.may_stand()[1]);
                for turn in &all {
                    let stand =
                        Stand { cfg: cfg.clone(), x: 3.3, z: -7.8, turn: turn + 9.0, farm: 0 };
                    let put = stand.snapped_on(&own, &by, [0.2, 0.4]);
                    let (at, eighths) = (put.on_map([0.2, 0.4]), (turn / 45.0) as i32);
                    let to = own.snaps(&by, at, eighths).unwrap();
                    assert!((to[0] - at[0]).hypot(to[1] - at[1]) < 1e-6, "{cfg} {turn}");
                    assert_eq!(put.turn, *turn, "{cfg}");
                    assert!((put.x - 3.3).hypot(put.z + 7.8) < 1.5, "{cfg} {turn}");
                    many[2] += usize::from(!own.may_be(&by, at, eighths));
                }
            }
            println!("{folder}: buildings, slantwise, not allowed there: {many:?}");
            assert!(many[0] > 100 && (game.which == Which::Anno117) == (many[1] > 0));
        }
    }

    #[test]
    fn it_says_why() {
        let mut own = plot();
        assert_eq!(own.refuses(&[], (7, 0), [9.0, 0.0], 0), Some(Why::TooFar));
        assert_eq!(own.refuses(&[], (7, 0), [30.0, 0.0], 1), Some(Why::TooFar));
        // At the edge of the radius a slanted one is not known.
        let edge = own.snaps((7, 0), [6.0, 0.0], 1).unwrap();
        assert_eq!(own.refuses(&[], (7, 0), edge, 1), Some(Why::Unknown(NO_RADIUS)));
        let laid = [field(2.0, 0.0, 0), field(-2.0, 0.0, 0), field(0.0, 2.0, 0)];
        assert_eq!(own.refuses(&laid, (7, 0), [0.0, -2.0], 0), Some(Why::Full(3)));
        assert_eq!(own.refuses(&laid[..2], (7, 0), [0.0, -2.0], 0), None);
        own.limits.insert("main".into(), 0);
        let why = own.refuses(&laid, (7, 0), [0.0, -2.0], 0);
        assert_eq!(why, Some(Why::Unknown(NO_LIMIT)));
        assert_eq!(own.refuses(&[], (8, 0), [2.0, 0.0], 0), Some(Why::NoGround));
        own.pieces.get_mut(&7).unwrap()[0].grids = Some([false, true, true]);
        assert_eq!(own.refuses(&[], (7, 0), [2.0, 0.0], 0), Some(Why::NotOnThisGrid));
        own.pieces.get_mut(&7).unwrap()[0].grids = None;
        assert_eq!(own.refuses(&[], (7, 0), [3.0, 0.0], 1), Some(Why::NotOnThisGrid));
    }

    #[test]
    fn without_a_radius_it_has_to_hang_on_the_building() {
        let own = Plot { reach: Reach::Free, ..plot() };
        assert_eq!(own.refuses(&[], (7, 0), [2.0, 1.0], 0), None);
        // Corner on corner, and away.
        assert_eq!(own.refuses(&[], (7, 0), [2.0, 2.0], 0), Some(Why::Loose));
        assert_eq!(own.refuses(&[], (7, 0), [4.0, 0.0], 0), Some(Why::Loose));
        // Over another, but not over one that hangs on nothing.
        let laid = [field(4.0, 0.0, 0), field(2.0, 0.0, 0), field(0.0, 9.0, 0)];
        assert_eq!(own.hanging(&laid), [Some(true), Some(true), Some(false)]);
        assert_eq!(own.refuses(&laid[..2], (7, 0), [6.0, 0.0], 0), None);
        assert_eq!(own.refuses(&laid[2..], (7, 0), [2.0, 9.0], 0), Some(Why::Loose));
        // A corner of the slanted one on the side of the building; and past the side.
        assert_eq!(own.refuses(&[], (7, 0), [2.5, 0.0], 1), None);
        let past = own.snaps((7, 0), [2.5, 1.0], 1).unwrap();
        assert_eq!((past, own.refuses(&[], (7, 0), past, 1)), ([2.5, 1.0], Some(Why::Loose)));
        // What names no ground may be the one between.
        let laid = [Placed { guid: 8, ..field(3.0, 0.0, 0) }];
        assert_eq!(own.hanging(&laid), [None]);
        let why = own.refuses(&laid, (7, 0), [6.0, 0.0], 0);
        assert_eq!(why, Some(Why::Unknown(NO_NEIGHBOUR)));
        assert_eq!(plot().hanging(&laid), [Some(true)]);
    }

    /// The corner of one on a side of the other, for each of the four corners of both.
    #[test]
    fn a_straight_and_a_slanted_piece_touch_in_a_point() {
        let straight = Lies::Straight([-1, -1], [1, 1]);
        let at = |a: i64, b: i64| Lies::Slanted([a - 1, b - 1], [a + 1, b + 1]);
        for (a, b) in [(3, 0), (-3, 0), (0, 3), (0, -3)] {
            assert!(touches(straight, at(a, b)) && touches(at(a, b), straight));
        }
        // Its corners are 1 from its middle: that lies at 2 on an axis.
        for (a, b) in [(2, -2), (2, 2), (-2, 2), (-2, -2)] {
            assert!(touches(straight, at(a, b)));
        }
        for (a, b) in [(4, 0), (3, 3), (3, -3), (0, 4), (4, 4)] {
            assert!(!touches(straight, at(a, b)));
        }
    }

    /// Lays each farm that the games ship piece by piece.
    fn lays(all: &[Layout], owners: &Owners, game: &Game) {
        let rules = Rules::read(game).unwrap();
        let by = Placement::read(game).unwrap();
        let mut plots: HashMap<i64, Plot> = HashMap::new();
        let mut told: HashMap<String, usize> = HashMap::new();
        let mut hung: HashMap<String, usize> = HashMap::new();
        let mut mixed: HashMap<String, [usize; 3]> = HashMap::new();
        let (mut longest, mut moved) = (0.0_f64, 0.0_f64);
        for own in all {
            let owner = owners.numbered(own.owner).unwrap();
            let Some(cfg) = owner.files.first() else { continue };
            let known = plots.entry(own.owner);
            let plot = known.or_insert_with(|| Plot::new(game, owner, cfg, &rules, &by).unwrap());
            let turn = eighths(own.turn);
            let mut stands = [own.stands[0].into(), own.stands[2].into()];
            if turn % 2 == 0 {
                // A stamp has no place on a map: the building tells how it lies on the tiles.
                let lies = plot.own.ground.as_ref().unwrap().turned(turn / 2).is_on_line;
                stands = lies.map(|own| if own { 1000.0 } else { 1000.5 });
            }
            let plot = plot.clone().moved(stands, turn);
            let is_straight = |turn: i32| if turn % 2 == 0 { "straight" } else { "slanted" };
            let mut laid: Vec<Placed> = Vec::new();
            for one in &own.placed {
                let looks = plot.pieces.get(&one.guid).map_or(0, Vec::len);
                let Some(look) = one.variation.checked_rem(looks) else {
                    *told.entry("filled by an item".into()).or_default() += 1;
                    continue;
                };
                let one = Placed { variation: look, ..one.clone() };
                if laid.iter().any(|own| own.place == one.place) {
                    *told.entry("twice in the file".into()).or_default() += 1;
                    continue;
                }
                let place = [one.place[0].into(), one.place[2].into()];
                let (guid, turn) = ((one.guid, look), eighths(one.turn));
                let clock = Instant::now();
                let why = plot.refuses(&laid, guid, place, turn);
                longest = longest.max(clock.elapsed().as_secs_f64());
                let to = plot.snaps(guid, place, turn).unwrap();
                moved = moved.max((to[0] - place[0]).hypot(to[1] - place[1]));
                *told.entry(format!("{} {why:?}", is_straight(turn))).or_default() += 1;
                laid.push(one);
            }
            let is_free = if plot.reach == Reach::Free { "touching" } else { "radius" };
            // The building's own way to lie, then how many pieces lie straight and slanted.
            let slanted = laid.iter().filter(|own| eighths(own.turn) % 2 != 0).count();
            let straight = laid.len() - slanted;
            if (straight + usize::from(turn % 2 == 0)).min(slanted + usize::from(turn % 2 != 0)) > 0
            {
                let what = format!("{} {}", is_straight(turn), owner.name);
                let of = mixed.entry(what).or_default();
                *of = [of[0] + 1, of[1] + straight, of[2] + slanted];
            }
            for hangs in plot.hanging(&laid) {
                *hung.entry(format!("{is_free} {hangs:?}")).or_default() += 1;
            }
        }
        println!("LAID {:?}: {told:?}", game.which);
        println!("  hang on their building: {hung:?}");
        println!("  both ways in one farm (farms, straight, slanted): {mixed:?}");
        println!("  longest {:.3} ms, moved {moved:.4} at most", longest * 1000.0);
        let refused = |own: &&String| {
            ["Taken", "TooFar", "Full", "NoGround", "NotOn"].iter().any(|why| own.contains(why))
        };
        assert_eq!(told.keys().filter(refused).count(), 0);
        assert!(moved < 0.02);
        assert_eq!(hung.keys().filter(|own| !own.ends_with("Some(true)")).count(), 0);
    }

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn the_farms_of_the_games_may_stand_as_they_do() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            let owners = Owners::read(&game).unwrap();
            let all = [stamps, cities, islands].map(|read| read(&game, &owners)).concat();
            lays(&all, &owners, &game);
            let modules = owners.all.iter().flat_map(|own| &own.modules);
            let files = modules.filter(|own| own.folder.is_none()).flat_map(|own| &own.files);
            let files = files.chain(owners.all.iter().flat_map(|own| &own.files));
            let odd: HashSet<_> = files
                .filter(|own| Ground::read(own, &game).is_some_and(|own| !is_rectangle(&own)))
                .collect();
            println!("  no rectangle: {odd:?}");
        }
    }
}
