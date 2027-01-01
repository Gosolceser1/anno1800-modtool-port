//! The streets of Anno 117 as a player lays them: from the way to the pieces along it. A street has no picture for each
//! tile, as in Anno 1800: it is a net of nodes and links, and each node picks its piece by how many links it has and by
//! the angles between them. The pieces are .cfg files in one folder, known by their endings.
//!
//! Which piece a node gets (0x1423cfcd0, F = 1/8 of a turn, counted from link to link in the order of their directions):
//! one link: an end; two links straight on, one of them short: two half pieces; two links at a right angle, one of them
//! short: `_c`; two longer links at any angle but 1 F: a row of straight pieces across the corner; three links with
//! 2 F, 2 F and 4 F: `_t`, with 2 F, 3 F and 3 F: `_y`; four with 2 F each: `_x`; none: `_1x1`. Everything else is a fan
//! of pieces, which protected code puts together: NOT FOUND, and told. The links still reach the middle of such a node.
//!
//! A piece stands in its node and looks along one of the links (0x1423d5b90): yaw = direction - a quarter, turned by
//! (0, -sin(yaw / 2), 0, cos(yaw / 2)), so that its own +z lies along the link.
//!
//! What lies between two nodes (0x14248cf00, 0x14248bc10): from where the piece of the one ends to where that of the
//! other begins, always the longest straight piece that still fits; what is left over in the end gets the shortest one
//! when it is longer than half of it (0x1423d6690).
//!
//! CLOSE: the row across a corner is as long as the way between its two ends. The game multiplies the two widths with a
//! factor by the angle, which protected code gives; the row begins and ends in the same places.
//! Not known, and told where it counts: which of two different streets gives the piece of the node where they meet.
use std::collections::{HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2, TAU};

use crate::cfg::{Node, Place, resolved};
use crate::game::Game;
use crate::inherited::{self, Assets};
use crate::program::Program;

/// The function that makes the list of the endings, from its first instruction on, and how long it is.
const ENDINGS: (u64, &str, usize) = (
    0x1_4034_4590,
    "48 83 ec 28 41 b8 0d 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8d 0d ?? ?? ?? ?? e8 ?? ?? ?? ?? 90 c5 f9 ef c0 \
     c5 f8 11 05 ?? ?? ?? ?? c5 f1 ef c9 c5 fa 7f 0d ?? ?? ?? ?? 41 b8 18 00 00 00 48 8d 15 ?? ?? ?? ?? \
     48 8d 0d ?? ?? ?? ?? e8 ?? ?? ?? ?? 90 c5 f9 ef c0 c5 f8 11 05 ?? ?? ?? ?? c5 f1 ef c9 \
     c5 fa 7f 0d ?? ?? ?? ?? 41 b8 18 00 00 00",
    1296,
);
/// The function that says how many eighths of a turn an angle is, and how long it is.
const EIGHTHS: (u64, &str, usize) = (
    0x1_4248_A790,
    "c5 fa 5e 0d ?? ?? ?? ?? c5 fa 10 05 ?? ?? ?? ?? c5 f8 2f c1 73 78 c5 fa 10 05 ?? ?? ?? ?? \
     c5 f8 2f c1 72 03 32 c0 c3",
    145,
);
/// Says which ending the piece of each kind has, and takes the two tables from which its width comes; they are numbers
/// from the beginning of the program on.
const PIECES: (u64, &str) = (
    0x1_423D_5FD1,
    "c7 45 67 ?? ?? ?? ?? c7 45 6b ?? ?? ?? ?? 0f b6 4c 0d 67 c4 c1 7a 10 84 c7 ?? ?? ?? ?? \
     66 c7 45 c0 00 00 c6 45 c2 00 c4 c1 7a 59 8c 8f ?? ?? ?? ??",
);
/// Takes how much farther out than its width a row across a corner begins.
const FARTHER: (u64, &str) =
    (0x1_423D_4B94, "c5 7a 10 15 ?? ?? ?? ?? c4 41 7a 58 da c5 fa 10 8e b8 00 00 00 c5 a2 59 c6");
/// Takes the least width of such a row.
const LEAST: (u64, &str) = (
    0x1_423D_6484,
    "c5 fa 10 05 ?? ?? ?? ?? c5 78 28 54 24 60 c5 78 28 4c 24 70 c5 78 28 84 24 80",
);
/// Takes the part of a link that such a row may use, when the other end has a piece too.
const PART: (u64, &str) =
    (0x1_423D_60A6, "c5 7a 10 15 ?? ?? ?? ?? c5 7a 10 05 ?? ?? ?? ?? d1 e8 a8 01");
/// Takes what is kept free of a link whose far end has another link an eighth of a turn beside it.
const KEPT: (u64, &str) = (0x1_423D_6287, "c5 7a 10 0d ?? ?? ?? ??");
/// Takes how long the unit is in which the names of the straight pieces tell their lengths.
const UNIT: (u64, &str) = (0x1_4248_90BC, "c5 fa 10 3d ?? ?? ?? ?? 41 83 fc 1a 0f 8d");
/// Takes how much of the shortest piece has to be free for it.
const SHORTEST: (u64, &str) =
    (0x1_423D_67B1, "c5 fa 10 41 08 c5 fa 59 05 ?? ?? ?? ?? c5 f8 2f e8 77 07 80 7c 24 78 00");
/// Takes how long the sides of a little square of streets are at most, all of whose corners are filled.
const SQUARE: (u64, &str) = (
    0x1_423D_1CCF,
    "41 80 ff 02 73 14 c5 fa 10 05 ?? ?? ?? ?? c5 f8 2f c7 72 06 c5 f8 2f c6 73 09",
);
/// Takes how long the two half pieces are.
const HALF: (u64, &str) =
    (0x1_423D_423E, "c5 fa 10 35 ?? ?? ?? ?? 44 88 7c 24 30 48 8b cb c5 fa 11 74 24 28 4d 8b 00");

/// The places in the list of endings that the rules ask for by number.
const STRAIGHT: usize = 0;
/// `_o`: a set of pieces that has it uses it for 3 eighths. No street of the game does.
const WIDE_BEND: usize = 18;
const ALONE: usize = 22;
/// The type of a net that is a street; the others have more rules, which are not read here.
const STREET: &str = "Street";

fn float(program: &Program, at: u64, code: &[u8], place: usize) -> Option<f64> {
    let way = i32::from_le_bytes(code.get(place..place + 4)?.try_into().ok()?);
    let from = (at + place as u64 + 4).checked_add_signed(way.into())?;
    Some(f32::from_le_bytes(program.exactly(from)?).into())
}

/// What stands only in the program.
#[derive(Clone, Debug, PartialEq)]
struct Numbers {
    endings: Vec<String>,
    /// Up to which part of a turn an angle still is none, one, two .. eighths.
    eighths: [f64; 8],
    /// The ending of the piece of each kind, and how wide each ending is.
    kinds: [u8; 8],
    widths: Vec<f64>,
    /// How far a row across a corner may reach, and how long a link has to be for one.
    longest: f64,
    long: f64,
    farther: f64,
    least: f64,
    part: f64,
    kept: f64,
    unit: f64,
    shortest: f64,
    half: f64,
    square: f64,
}

impl Numbers {
    fn read(game: &Game) -> Option<Self> {
        let program = Program::open(&game.exe()).ok()?;
        let one = |(at, pattern): (u64, &str), place: usize| {
            let (at, code) = program.located(at, pattern)?;
            float(&program, at, &code, place)
        };
        let at = program.located(ENDINGS.0, ENDINGS.1)?.0;
        let code = program.read(at, ENDINGS.2)?;
        let texts =
            code.windows(7).enumerate().filter(|own| own.1.starts_with(&[0x48, 0x8D, 0x15]));
        let text = |(place, own): (usize, &[u8])| {
            let way = i32::from_le_bytes(own[3..7].try_into().ok()?);
            program.wide_text((at + place as u64 + 7).checked_add_signed(way.into())?)
        };
        let endings: Vec<String> = texts.map(text).collect::<Option<_>>()?;
        let is_one = |own: &String| own.starts_with('_') && own.ends_with(".cfg");
        if endings.len() <= ALONE || !endings.iter().all(is_one) {
            return None;
        }
        let at = program.located(EIGHTHS.0, EIGHTHS.1)?.0;
        let code = program.read(at, EIGHTHS.2)?;
        let takes = code.windows(4).enumerate().filter(|own| own.1 == [0xC5, 0xFA, 0x10, 0x05]);
        let eighths: Option<Vec<f64>> =
            takes.map(|own| float(&program, at, &code, own.0 + 4)).collect();
        let code = program.located(PIECES.0, PIECES.1)?.1;
        let table = |place: usize| -> Option<u64> {
            let own = u32::from_le_bytes(code.get(place..place + 4)?.try_into().ok()?);
            Some(program.base + u64::from(own))
        };
        let (scales, widths) = (table(25)?, table(45)?);
        let number = |at: u64| Some(f64::from(f32::from_le_bytes(program.exactly(at)?)));
        // The first of a row of the table of nets is that of the streets: longest, long, scale.
        let scale = number(scales)?;
        let widths = (0..endings.len() as u64).map(|own| Some(number(widths + 4 * own)? * scale));
        let mut kinds = [0; 8];
        kinds[..4].copy_from_slice(&code[3..7]);
        kinds[4..].copy_from_slice(&code[10..14]);
        Some(Self {
            endings,
            eighths: eighths?.try_into().ok()?,
            kinds,
            widths: widths.collect::<Option<_>>()?,
            longest: number(scales - 8)?,
            long: number(scales - 4)?,
            farther: one(FARTHER, 4)?,
            least: one(LEAST, 4)?,
            part: one(PART, 12)?,
            kept: one(KEPT, 4)?,
            unit: one(UNIT, 4)?,
            shortest: one(SHORTEST, 9)?,
            half: one(HALF, 4)?,
            square: one(SQUARE, 10)?,
        })
    }

    /// How many eighths of a turn an *angle* is; 0 and 8 are the same.
    fn eighth(&self, angle: f64) -> usize {
        let part = angle / TAU;
        self.eighths.iter().position(|most| part <= *most).unwrap_or(0)
    }
}

/// The pieces of one folder.
#[derive(Clone, Debug, Default, PartialEq)]
struct Set {
    /// For each ending its files, with how long they are, the shortest first.
    all: Vec<Vec<(f64, String)>>,
}

impl Set {
    fn read(folder: &str, numbers: &Numbers, game: &Game) -> Self {
        let mut all = vec![Vec::new(); numbers.endings.len()];
        let folder = format!("{}/", folder.trim_end_matches('/'));
        for name in game.names() {
            let Some(rest) = name.strip_prefix(&folder).filter(|own| !own.contains('/')) else {
                continue;
            };
            let end = |own: &String| rest.strip_suffix(own.as_str());
            let Some((place, before)) =
                numbers.endings.iter().enumerate().find_map(|own| Some((own.0, end(own.1)?)))
            else {
                continue;
            };
            let digits = before.get(before.len().saturating_sub(2)..).unwrap_or_default();
            let length = digits.parse::<u32>().map_or(0.0, |own| f64::from(own) * numbers.unit);
            all[place].push((length, name.to_owned()));
        }
        for own in &mut all {
            own.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        }
        Self { all }
    }

    fn first(&self, ending: usize) -> Option<&str> {
        self.all.get(ending)?.first().map(|own| own.1.as_str())
    }

    /// The straight piece for a way of which so much is *free*. *must*: one has to be there, however short the way is.
    fn fits(&self, free: f64, must: bool, shortest: f64) -> Option<&(f64, String)> {
        let all = self.all.get(STRAIGHT)?;
        // Lengths are sums of the game's small numbers, which are a little off.
        let long = all.iter().rev().find(|own| own.0 <= free + 1e-5);
        long.or_else(|| all.first().filter(|own| must || free > own.0 * shortest))
            .filter(|own| own.0 > 0.0)
    }
}

/// What the settings say of one street.
#[derive(Clone, Debug, Default, PartialEq)]
struct Street {
    /// The skins, 0 for none, and the folder with the pieces of each.
    sets: Vec<(i64, String)>,
}

/// A piece, with where it stands; x and z in tiles.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub street: i64,
    pub cfg: String,
    pub place: Place,
}

/// One straight part of a way. A street on one tile alone begins and ends in the same place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link {
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub street: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    pub pieces: Vec<Piece>,
    pub notes: Vec<String>,
}

/// All streets of the game.
#[derive(Default)]
pub struct Streets {
    /// None: NOT FOUND in the program, and nothing is laid.
    numbers: Option<Numbers>,
    all: HashMap<i64, (Street, Set)>,
}

/// What a node is, with the link that its piece looks along.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// The number of the kind in the game, 1 to 6.
    Piece(usize, usize),
    Halves,
    Row,
    Alone,
    Fan,
}

struct Arm {
    link: usize,
    /// The direction away from the node, from 0 to a whole turn.
    way: f64,
    far: usize,
    long: f64,
}

struct Knot {
    at: [f64; 2],
    arms: Vec<Arm>,
}

/// So close together two places are one.
const SAME: f64 = 1e-4;

fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Where a piece stands that looks along *way*.
fn stands([x, z]: [f64; 2], way: f64) -> Place {
    let half = (way - FRAC_PI_2) / 2.0;
    Place {
        position: [x, 0.0, z],
        rotation: [0.0, -half.sin(), 0.0, half.cos()],
        ..Place::default()
    }
}

/// The links cut where another one ends on them or crosses them, each once.
fn cut(all: &[Link]) -> Vec<Link> {
    let mut found: Vec<Link> = Vec::new();
    for own in all {
        let long = apart(own.from, own.to);
        let way = [own.to[0] - own.from[0], own.to[1] - own.from[1]];
        let mut cuts = vec![0.0, 1.0];
        for other in all.iter().filter(|_| long > SAME) {
            for end in [other.from, other.to] {
                let far = [end[0] - own.from[0], end[1] - own.from[1]];
                let part = (far[0] * way[0] + far[1] * way[1]) / (long * long);
                let there = [own.from[0] + part * way[0], own.from[1] + part * way[1]];
                if (0.0..=1.0).contains(&part) && apart(there, end) < SAME {
                    cuts.push(part);
                }
            }
            let else_way = [other.to[0] - other.from[0], other.to[1] - other.from[1]];
            let turned = way[0] * else_way[1] - way[1] * else_way[0];
            if turned.abs() > SAME {
                let far = [other.from[0] - own.from[0], other.from[1] - own.from[1]];
                let here = (far[0] * else_way[1] - far[1] * else_way[0]) / turned;
                let there = (far[0] * way[1] - far[1] * way[0]) / turned;
                if (0.0..=1.0).contains(&here) && (0.0..=1.0).contains(&there) {
                    cuts.push(here);
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() * long < SAME);
        let at = |part: f64| [own.from[0] + part * way[0], own.from[1] + part * way[1]];
        let parts: Vec<Link> = if long > SAME {
            cuts.windows(2).map(|two| Link { from: at(two[0]), to: at(two[1]), ..*own }).collect()
        } else {
            vec![*own]
        };
        for one in parts {
            let is_known = |other: &Link| {
                apart(other.from, one.from) + apart(other.to, one.to) < SAME
                    || apart(other.from, one.to) + apart(other.to, one.from) < SAME
            };
            if !found.iter().any(is_known) {
                found.push(one);
            }
        }
    }
    found
}

fn knots(links: &[Link]) -> (Vec<Knot>, Vec<[usize; 2]>) {
    let mut found: Vec<Knot> = Vec::new();
    let mut ends = Vec::new();
    for own in links {
        ends.push([own.from, own.to].map(|at| {
            found.iter().position(|own| apart(own.at, at) < SAME).unwrap_or_else(|| {
                found.push(Knot { at, arms: Vec::new() });
                found.len() - 1
            })
        }));
    }
    for (link, [from, to]) in ends.iter().copied().enumerate().filter(|own| own.1[0] != own.1[1]) {
        for (own, far) in [(from, to), (to, from)] {
            let (a, b) = (found[own].at, found[far].at);
            let way = (b[1] - a[1]).atan2(b[0] - a[0]).rem_euclid(TAU);
            found[own].arms.push(Arm { link, way, far, long: apart(a, b) });
        }
    }
    found.iter_mut().for_each(|own| own.arms.sort_by(|a, b| a.way.total_cmp(&b.way)));
    (found, ends)
}

impl Numbers {
    /// From each link of a node to the next, how many eighths.
    fn gaps(&self, own: &Knot) -> Vec<usize> {
        let many = own.arms.len();
        let one = |at: usize| (own.arms[(at + 1) % many].way - own.arms[at].way).rem_euclid(TAU);
        (0..many).map(|at| self.eighth(one(at))).collect()
    }

    /// Whether the right angle from the link *at* to the next is the corner of a little square: 0x1423d1a20.
    fn is_square(&self, all: &[Knot], own: &Knot, at: usize) -> bool {
        let (a, b) = (&own.arms[at], &own.arms[(at + 1) % own.arms.len()]);
        let turns = |arm: &Arm, is_before: bool| {
            let gaps = self.gaps(&all[arm.far]);
            let here = all[arm.far].arms.iter().position(|own| own.link == arm.link).unwrap_or(0);
            let here = if is_before { here + gaps.len() - 1 } else { here };
            (1..=2).contains(&gaps[here % gaps.len()])
        };
        a.long <= self.square + SAME
            && b.long <= self.square + SAME
            && turns(a, true)
            && turns(b, false)
    }

    /// What a node becomes: 0x1423cfcd0, for a street.
    fn kind(&self, all: &[Knot], own: &Knot, has_wide_bend: bool) -> Kind {
        let gaps = self.gaps(own);
        let is_filled = (0..gaps.len()).any(|at| gaps[at] == 2 && self.is_square(all, own, at));
        // The game counts from 0 for one eighth and has 7 for none.
        let many = |eighths: usize| gaps.iter().filter(|own| **own == eighths).count();
        let place = |eighths: usize| gaps.iter().position(|own| *own == eighths).unwrap_or(0);
        match gaps.len() {
            0 => Kind::Alone,
            1 => Kind::Piece(6, 0),
            2 => {
                let is_short = own.arms.iter().any(|own| self.long > 0.5 * own.long);
                let is_wide = has_wide_bend && many(3) == 1;
                match gaps[0] {
                    _ if is_wide && !is_filled => Kind::Piece(2, place(3)),
                    0 | 1 | 7 => Kind::Fan,
                    _ if !is_short => Kind::Row,
                    4 => Kind::Halves,
                    _ if is_filled => Kind::Fan,
                    2 | 6 => Kind::Piece(1, place(2)),
                    _ => Kind::Fan,
                }
            }
            _ if is_filled => Kind::Fan,
            3 if many(2) == 2 && many(4) == 1 => Kind::Piece(3, place(4)),
            3 if many(2) == 1 && many(3) == 2 => Kind::Piece(5, (place(2) + 2) % 3),
            4 if many(2) == 4 => Kind::Piece(4, 0),
            _ => Kind::Fan,
        }
    }

    /// How far each of its links is taken by the piece of a node (0x1423d5f50, 0x1423d5830).
    fn takes(&self, all: &[Knot], own: usize, kind: Kind) -> Vec<f64> {
        let arms = &all[own].arms;
        match kind {
            Kind::Piece(kind, _) => {
                let ending = usize::from(self.kinds[kind]);
                vec![self.widths.get(ending).copied().unwrap_or(0.0); arms.len()]
            }
            Kind::Halves => vec![self.widths[STRAIGHT]; arms.len()],
            Kind::Alone | Kind::Fan => vec![0.0; arms.len()],
            Kind::Row => {
                let one = |arm: &Arm| {
                    let far = &all[arm.far];
                    let gaps = self.gaps(far);
                    let at = far.arms.iter().position(|own| own.link == arm.link).unwrap_or(0);
                    let is_near = far.arms.len() > 1
                        && (gaps[at] == 1 || gaps[(at + gaps.len() - 1) % gaps.len()] == 1);
                    let own = arm.long * self.part;
                    let own = if is_near { own.min(arm.long - self.kept) } else { own };
                    own.min(self.longest)
                };
                let found: Vec<f64> = arms.iter().map(one).collect();
                let is_little = found.iter().any(|own| *own <= self.least);
                if is_little { vec![self.least; arms.len()] } else { found }
            }
        }
    }
}

impl Streets {
    /// From assets.xml, the *text*. None: not readable.
    pub fn read(text: &[u8], game: &Game) -> Option<Self> {
        const NAME: &str = "meshgraphstyle";
        let usual = inherited::usual(game, &[NAME])?;
        let rest = inherited::defaults(game)?;
        let rest = inherited::default(&rest, "defaultvalues", NAME);
        let mut assets = Assets::read(text, b"<TileSetCfgFolder>")?;
        assets.with_templates(&usual, |_| true);
        let mut found = Self { numbers: Numbers::read(game), ..Self::default() };
        let Some(numbers) = &found.numbers else { return Some(found) };
        for line in assets.with_tag() {
            let Some(own) = assets.whole(&line, &[NAME], &usual) else { continue };
            let kind = Some(own.value("meshgraphtype")).filter(|own| !own.is_empty());
            let kind = kind.or_else(|| rest.map(|own| own.value("meshgraphtype")));
            if kind != Some(STREET) {
                continue;
            }
            let one = |own: &Node| {
                let folder = own.value("tilesetcfgfolder");
                let skin = own.value("skinguid").trim().parse().unwrap_or(0);
                (!folder.is_empty()).then(|| (skin, resolved("", folder)))
            };
            let skins = own.child("perskinconfig").into_iter().flat_map(|own| &own.children);
            let sets: Vec<(i64, String)> = skins.filter_map(one).collect();
            let Some((_, folder)) = sets.first() else { continue };
            let set = Set::read(folder, numbers, game);
            found.all.insert(line[0], (Street { sets }, set));
        }
        Some(found)
    }

    /// Every street that has pieces, by its number.
    pub fn all(&self) -> Vec<i64> {
        let mut all: Vec<i64> = self.all.keys().copied().collect();
        all.sort_unstable();
        all
    }

    /// The skins of a street, 0 for none, with the folder of each. `lay` takes the first one.
    pub fn skins(&self, street: i64) -> &[(i64, String)] {
        self.all.get(&street).map_or(&[], |own| &own.0.sets)
    }

    /// The pieces along *links*. Those that touch have to be asked for together.
    pub fn lay(&self, links: &[Link]) -> Way {
        let mut found = Way::default();
        let mut notes = HashSet::new();
        let Some(numbers) = &self.numbers else {
            found.notes.push("how a street of Anno 117 is laid is NOT FOUND in its program".into());
            return found;
        };
        let is_known = |own: &&Link| self.all.contains_key(&own.street);
        for own in links.iter().filter(|own| !is_known(own)) {
            notes.insert(format!("the street {} has no pieces in the settings", own.street));
        }
        let links = cut(&links.iter().filter(is_known).copied().collect::<Vec<_>>());
        let (knots, ends) = knots(&links);
        let set = |street: i64| &self.all[&street].1;
        // The street of each node, what it is, and how much of its links its piece takes.
        let mut own_streets = vec![0; knots.len()];
        for (own, ends) in links.iter().zip(&ends).rev() {
            for end in ends {
                let before = std::mem::replace(&mut own_streets[*end], own.street);
                if before != 0 && before != own.street {
                    notes.insert(
                        "two streets meet: which one gives the piece there is not known".into(),
                    );
                }
            }
        }
        let kinds: Vec<Kind> = knots
            .iter()
            .zip(&own_streets)
            .map(|(own, street)| numbers.kind(&knots, own, set(*street).first(WIDE_BEND).is_some()))
            .collect();
        let taken: Vec<Vec<f64>> =
            (0..knots.len()).map(|own| numbers.takes(&knots, own, kinds[own])).collect();
        for (at, own) in knots.iter().enumerate() {
            let (street, set) = (own_streets[at], set(own_streets[at]));
            let mut puts = |ending: usize, cfg: Option<&str>, place: Place| match cfg {
                Some(cfg) => found.pieces.push(Piece { street, cfg: cfg.into(), place }),
                None => {
                    let ending = &numbers.endings[ending];
                    notes.insert(format!("the street {street} has no piece *{ending}"));
                }
            };
            match kinds[at] {
                Kind::Alone => puts(
                    ALONE,
                    set.first(ALONE),
                    Place { position: [own.at[0], 0.0, own.at[1]], ..Place::default() },
                ),
                Kind::Piece(kind, arm) => {
                    let ending = usize::from(numbers.kinds[kind]);
                    puts(ending, set.first(ending), stands(own.at, own.arms[arm].way));
                }
                Kind::Halves => {
                    let is_it = |own: &&(f64, String)| (own.0 - numbers.half).abs() < SAME;
                    let cfg = set.all[STRAIGHT].iter().find(is_it).map(|own| own.1.as_str());
                    own.arms.iter().for_each(|arm| puts(STRAIGHT, cfg, stands(own.at, arm.way)));
                }
                Kind::Row => {
                    let end = |arm: usize| {
                        let (way, far) = (own.arms[arm].way, taken[at][arm] + numbers.farther);
                        [own.at[0] + far * way.cos(), own.at[1] + far * way.sin()]
                    };
                    let (from, to) = (end(0), end(1));
                    let row = Row { from, to, first: 0.0, last: apart(from, to) };
                    let is_whole = row.fills(set, numbers.shortest, true, |cfg, place| {
                        puts(STRAIGHT, Some(cfg), place);
                    });
                    if !is_whole {
                        puts(STRAIGHT, None, Place::default());
                    }
                }
                Kind::Fan => {
                    notes.insert(
                        "a slanted crossing or a filled square: the pieces that fill it are NOT FOUND, \
                         only its arms are drawn"
                            .into(),
                    );
                }
            }
        }
        for (link, (own, [from, to])) in links.iter().zip(&ends).enumerate() {
            let take = |knot: usize| {
                let arm = knots[knot].arms.iter().position(|own| own.link == link)?;
                let own = taken[knot][arm];
                // The least width is none (0x14248bd28).
                Some(if own == numbers.least { 0.0 } else { own })
            };
            let (Some(first), Some(last)) = (take(*from), take(*to)) else { continue };
            let last = apart(own.from, own.to) - last;
            let row = Row { from: own.from, to: own.to, first, last };
            row.fills(set(own.street), numbers.shortest, false, |cfg, place| {
                found.pieces.push(Piece { street: own.street, cfg: cfg.into(), place });
            });
        }
        found.notes = notes.into_iter().collect();
        found.notes.sort();
        found
    }
}

/// Straight pieces one behind the other on the line between two places, from *first* to *last* on it.
struct Row {
    from: [f64; 2],
    to: [f64; 2],
    first: f64,
    last: f64,
}

impl Row {
    /// *must*: each part of it gets a piece. Whether it has one at least, or needs none.
    fn fills(
        &self,
        set: &Set,
        shortest: f64,
        must: bool,
        mut puts: impl FnMut(&str, Place),
    ) -> bool {
        let long = apart(self.from, self.to);
        let way = [(self.to[0] - self.from[0]) / long, (self.to[1] - self.from[1]) / long];
        let mut at = self.first;
        while self.last - at > SAME {
            let must = must || at == self.first;
            let Some((size, cfg)) = set.fits(self.last - at, must, shortest) else { break };
            let there = [self.from[0] + at * way[0], self.from[1] + at * way[1]];
            puts(cfg, stands(there, way[1].atan2(way[0])));
            at += size;
        }
        at > self.first || self.last - self.first <= SAME
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;
    use crate::game::Which;
    use std::path::Path;

    fn numbers() -> Numbers {
        let mut widths = vec![0.5; ALONE + 1];
        widths[10] = 0.0;
        Numbers {
            endings: vec![String::new(); ALONE + 1],
            eighths: [0.05, 0.175, 0.3, 0.425, 0.55, 0.675, 0.8, 0.925],
            kinds: [27, 17, 18, 19, 20, 21, 10, 0],
            widths,
            longest: 1.5,
            long: 1.0,
            farther: 0.02,
            least: 0.1,
            part: 0.5,
            kept: std::f64::consts::SQRT_2,
            unit: 0.1,
            shortest: 0.5,
            half: 0.5,
            square: 1.0,
        }
    }

    /// The shapes that a player lays: the corners of each line.
    fn shapes() -> Vec<(&'static str, Vec<Vec<[f64; 2]>>)> {
        let o = [0.0, 0.0];
        vec![
            ("one tile", vec![vec![o, o]]),
            ("straight", vec![vec![o, [7.0, 0.0]]]),
            ("slanted", vec![vec![o, [5.0, 5.0]]]),
            ("short straight on", vec![vec![o, [1.0, 0.0], [2.0, 0.0]]]),
            ("long straight on", vec![vec![o, [4.0, 0.0], [8.0, 0.0]]]),
            ("bend", vec![vec![o, [5.0, 0.0], [5.0, 5.0]]]),
            ("short bend", vec![vec![o, [1.0, 0.0], [1.0, 1.0]]]),
            ("half bend", vec![vec![o, [5.0, 0.0], [9.0, 4.0]]]),
            ("T", vec![vec![o, [8.0, 0.0]], vec![[4.0, 0.0], [4.0, 4.0]]]),
            ("X", vec![vec![o, [8.0, 0.0]], vec![[4.0, -4.0], [4.0, 4.0]]]),
            ("Y", vec![vec![o, [4.0, 0.0], [4.0, -4.0]], vec![[4.0, 0.0], [8.0, 4.0]]]),
            ("slanted X", vec![vec![o, [8.0, 0.0]], vec![[2.0, -2.0], [6.0, 2.0]]]),
        ]
    }

    fn links(lines: &[Vec<[f64; 2]>], street: i64) -> Vec<Link> {
        let one = |own: &Vec<[f64; 2]>| {
            own.windows(2).map(|two| Link { from: two[0], to: two[1], street }).collect::<Vec<_>>()
        };
        lines.iter().flat_map(one).collect()
    }

    fn kinds(name: &str) -> Vec<Kind> {
        let all = shapes();
        let own = &all.iter().find(|own| own.0 == name).unwrap().1;
        let knots = knots(&cut(&links(own, 1))).0;
        knots.iter().map(|own| numbers().kind(&knots, own, false)).collect()
    }

    #[test]
    fn a_node_picks_its_piece_by_its_links() {
        let end = Kind::Piece(6, 0);
        assert_eq!(kinds("one tile"), [Kind::Alone]);
        assert_eq!(kinds("straight"), [end, end]);
        assert_eq!(kinds("short straight on"), [end, Kind::Halves, end]);
        assert_eq!(kinds("long straight on"), [end, Kind::Row, end]);
        assert_eq!(kinds("bend"), [end, Kind::Row, end]);
        // From the way up to the way back is a quarter.
        assert_eq!(kinds("short bend"), [end, Kind::Piece(1, 0), end]);
        // Along the way that goes straight on.
        assert_eq!(kinds("T"), [end, Kind::Piece(3, 2), end, end]);
        assert_eq!(kinds("X"), [end, Kind::Piece(4, 0), end, end, end]);
        assert_eq!(kinds("slanted X")[1], Kind::Fan);
        assert_eq!(kinds("Y")[1], Kind::Piece(5, 0));
    }

    #[test]
    fn a_way_is_filled_with_the_longest_pieces() {
        let mut set = Set { all: vec![Vec::new(); ALONE + 1] };
        set.all[STRAIGHT] = [0.2, 0.5, 1.0, 4.0].map(|own| (own, format!("{own}"))).to_vec();
        let row = |first: f64, last: f64| {
            let mut found = Vec::new();
            let row = Row { from: [0.0, 0.0], to: [0.0, 9.0], first, last };
            row.fills(&set, 0.5, false, |cfg, place| found.push((cfg.into(), place.position[2])));
            found
        };
        let is = |own: Vec<(String, f64)>, wanted: &[(&str, f64)]| {
            assert_eq!(own.len(), wanted.len(), "{own:?}");
            for (own, wanted) in own.iter().zip(wanted) {
                assert!(own.0 == wanted.0 && (own.1 - wanted.1).abs() < 1e-9, "{own:?}");
            }
        };
        is(row(0.0, 6.5), &[("4", 0.0), ("1", 4.0), ("1", 5.0), ("0.5", 6.0)]);
        // What is left over is nearer to nothing than to the shortest piece.
        is(row(1.0, 2.05), &[("1", 1.0)]);
        is(row(1.0, 2.15), &[("1", 1.0), ("0.2", 2.0)]);
        is(row(1.0, 1.05), &[("0.2", 1.0)]);
    }

    #[test]
    fn a_piece_looks_along_its_link() {
        let is = |way: f64, wanted: [f64; 4]| {
            let own = stands([0.0, 0.0], way).rotation;
            assert!(own.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-12), "{own:?}");
        };
        is(FRAC_PI_2, [0.0, 0.0, 0.0, 1.0]);
        let half = std::f64::consts::FRAC_1_SQRT_2;
        is(0.0, [0.0, half, 0.0, half]);
    }

    #[test]
    #[ignore = "needs the games: ANNO_GAMES"]
    fn every_street_of_the_game_has_a_piece_for_every_shape() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            if game.which != Which::Anno117 {
                continue;
            }
            let text = game.bytes(catalogue::sources(game.which).assets).unwrap();
            let own = Streets::read(&text, &game).unwrap();
            println!("{:?}", own.numbers.as_ref().expect("NOT FOUND in the program"));
            println!("{} streets", own.all().len());
            let mut faults = HashMap::<String, usize>::new();
            for (at, street) in own.all().into_iter().enumerate() {
                println!("{street}: {:?}", own.skins(street));
                for (name, lines) in shapes() {
                    let way = own.lay(&links(&lines, street));
                    assert!(way.pieces.iter().all(|own| game.has(&own.cfg)));
                    way.notes.into_iter().for_each(|own| *faults.entry(own).or_default() += 1);
                    if at == 0 {
                        println!("  {name}:");
                        for own in &way.pieces {
                            let [x, _, z] = own.place.position;
                            let turn = 2.0 * own.place.rotation[1].atan2(own.place.rotation[3]);
                            let file = own.cfg.rsplit('/').next().unwrap();
                            println!("    {x:.3} {z:.3} {:.0} {file}", turn.to_degrees());
                        }
                    }
                }
            }
            let mut faults: Vec<_> = faults.into_iter().collect();
            faults.sort();
            faults.iter().for_each(|own| println!("  {} times: {}", own.1, own.0));
        }
    }
}
