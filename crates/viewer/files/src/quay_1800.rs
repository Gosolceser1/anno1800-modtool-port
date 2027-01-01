//! The quay or paving under a building of Anno 1800. Its asset names one or more streets
//! (`Blocking/GroundDecalAsset`, `GroundDecalInvisible`, `GroundDecalAssetExtra`, read at
//! 0x142077100), and the game lays them in tiles of 1 x 1 on areas of the .ifo. Decoded by
//! DeepSeek, read again by `checks` (2026-12-27: 80, 85); the raster and the large pictures read
//! here, 2026-12-28.
//!
//! Where (0x140d07c30): on the box of the dummy `groundbase`; without one, and only with
//! `HasBuildingBaseTiles`, on `QuayArea`, `InvisibleQuayArea` and `ExtraBlocker`; without a
//! `QuayArea` on all of `BuildBlocker`. A tile belongs to an outline when its middle is inside
//! (0x141fbdd40).
//!
//! Which picture (0x140c68f00): the eight neighbours are the number of an entry in the
//! `DecalMapping` of the street, which gives the picture and how often it is turned. Then
//! `DecalVariation` puts others in its place (0x140c6a3c0): first an `M` line, one large picture
//! over several tiles, then an `S` line for each tile alone; which one, a number made of the place
//! says. What one sees of a picture is the prop that stands in its cell in the .cfg of the street
//! (0x141dc8010, 0x141dc7350).
//!
//! Between the two (0x140c6aaa0, `Beside`): a corner, a narrow end and an inner corner of four
//! streets, those with `InternalID` 11, 12, 30 and 31, get another picture where another street or
//! paving lies past them. The number of a street in the table of the game is its `InternalID`
//! (0x140c68210, stored at 0x140c688e0), and no two streets of the shipped assets have the same,
//! so the order in which the game fills that table does not matter.
//!
//! Whose tile a neighbour is does not matter: 0x140c68f00 asks the raster of the map (its
//! `arg1 + 8`: wide, deep, one byte for each tile), so fields side by side have one fence around
//! all of them (`Quays::together`). Only a street with `CheckComplexID` (read at 0x1420eb914, bit 0
//! of +0x36, asked at 0x140c68fa7) also wants the same farm: that is 101064 alone, which lies
//! under nothing that is shown, so it is not built. Read 2026-12-29; found by `checks`.
//!
//! Ours, and told: the place on the map is not known, so the variations are those of a building
//! at its corner; and with `OverwriteGroundDecalWithRegionQuay`, where the game takes both streets
//! from the region of the island (0x140d06900, 0x140d06980), it is the first region that
//! `AssociatedRegions` of the asset names.
use std::collections::{HashMap, HashSet};

use crate::cfg::{Node, Place, multiplied, resolved, rotated};
use crate::game::Game;
use crate::inherited::{self, Assets};
use crate::markers::Markers;
use crate::mounts::{Mount, Mounted};
use crate::program::Program;
use crate::ships::{down, is_on};

const BASE: &str = "groundbase";
/// The tags of the three streets, and the outline that each lies on.
const LAYERS: [(&str, &str); 3] = [
    ("grounddecalasset", "QuayArea"),
    ("grounddecalinvisible", "InvisibleQuayArea"),
    ("grounddecalassetextra", "ExtraBlocker"),
];
/// Those of a region in place of the first two.
const OF_REGION: [&str; 2] = ["quaygrounddecal", "quayinvisiblegrounddecal"];
/// The tags of those who have such a street, or name one.
const TAGS: &[u8] = b"<GroundDecalAsset>\n<OverwriteGroundDecalWithRegionQuay>\n<QuayGroundDecal>";
/// Takes the table of the neighbours of a tile, whose second number it points at, and adds the first.
const AROUND: (u64, &str) = (
    0x1_40C6_8FCE,
    "48 8d 3d ?? ?? ?? ?? 0f b7 c0 44 8b f3 4c 0b e0 8b c1 49 c1 e4 20 4c 0b e0 \
     66 0f 1f 84 00 00 00 00 00 8b 37 03 6f fc",
);
/// Take where the numbers of a tile begin: for which variation, and how it is turned.
const STARTS: [(u64, &str); 2] = [
    (0x1_40C7_12F0, "8d 8f ?? ?? ?? ?? 41 c1 e0 10 33 d2 41 03 c8"),
    (0x1_40C7_132B, "8d 8f ?? ?? ?? ?? 49 f7 f1 41 03 c8 8b c1 c1 e0 0f"),
];

/// Which streets, from the first number on so many more, twice.
const OWN: (u64, &str) = (0x1_40C6_AB83, "8d 41 ?? 3c ?? 76 0c 80 e9 ?? 80 f9 ?? 0f 87");
/// A bit for each street that changes nothing; a number above the largest is asked before (0x140c6ac1f).
const PLAIN: (u64, &str) = (0x1_40C6_AAFE, "41 bc ?? ?? ?? ?? 4c 89 74 24 58");
/// Take the four directions, x and z, eight bytes each, in two halves; the first is number 7 - turn.
const WAYS: (u64, &str) = (
    0x1_40C6_AB9E,
    "ba 07 00 00 00 66 0f 6f 05 ?? ?? ?? ?? 66 0f 6f 0d ?? ?? ?? ?? 41 c1 e8 08 41 83 e0 03",
);
/// The second is number 6 - turn.
const SECOND: (u64, &str) = (0x1_40C6_ABD9, "b8 06 00 00 00 03 d2 41 2b c0 25 03 00 00 80");
/// The pictures that change, and what each becomes: past the first direction, past one of the two, past both together.
const PICTURES: [[(u64, &str); 2]; 3] = [
    [(0x1_40C6_ABF3, "66 83 f9 ?? 75 3f 48 63 c2"), (0x1_40C6_AC2D, "41 b9 ?? 00 00 00 e9 b5")],
    [(0x1_40C6_AC38, "66 83 f9 ?? 75 68 48 63 ca"), (0x1_40C6_AC9E, "41 b9 ?? 00 00 00 eb 47")],
    [
        (0x1_40C6_ACA6, "66 83 f9 ?? 75 53 48 63 c8"),
        (0x1_40C6_ACE7, "41 b9 ?? 00 00 00 44 88 44 24 20"),
    ],
];

pub mod streets;

type Tile = (i32, i32);

/// How the label of a mount begins that is a tile.
const LABEL: &str = "quay on";
/// How far off the raster of the others an object may stand, in tiles, and turned off a quarter.
const NEAR: f64 = 0.01;

#[derive(Clone, Debug, Default, PartialEq)]
struct Street {
    /// `InternalID`, of which the game keeps one byte.
    number: u8,
    cfg: String,
    mapping: String,
    variation: String,
    rows: usize,
    columns: usize,
    groups: HashSet<String>,
    adapts_to: HashSet<String>,
    /// `CfgAdditionAtlas`: the .cfg for each picture, and whether they stand in place of the pictures.
    additions: Vec<String>,
    is_of_cfgs: bool,
    /// `IsRenderedExternally`: the ground of streets leaves its tiles out (0x140c661d3), and its `DecalMapping` is not even
    /// read (0x140c6821f). The railway draws it, if anything does.
    is_elsewhere: bool,
}

/// What lies under one building: the streets of LAYERS, 0 for none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Ground {
    streets: [i64; 3],
    has_tiles: bool,
    is_of_region: bool,
}

/// What stands only in the program.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Numbers {
    /// The neighbours of a tile, x and z, from the lowest bit on.
    around: [Tile; 8],
    starts: [u32; 2],
    beside: Beside,
}

/// How a tile changes beside another street.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Beside {
    /// The first and the last of the streets that do.
    own: [[u8; 2]; 2],
    plain: u32,
    ways: [Tile; 4],
    /// Which picture becomes which.
    pictures: [[u8; 2]; 3],
}

impl Beside {
    fn read(program: &Program) -> Option<Self> {
        let of = |(at, pattern): (u64, &str)| program.located(at, pattern).map(|own| own.1);
        let own = of(OWN)?;
        let first = own[2].wrapping_neg();
        let (at, code) = program.located(WAYS.0, WAYS.1)?;
        of(SECOND)?;
        let half = |place: usize| -> Option<[Tile; 2]> {
            let way = i32::from_le_bytes(code.get(place..place + 4)?.try_into().ok()?);
            let own: [u8; 16] =
                program.exactly((at + place as u64 + 4).checked_add_signed(way.into())?)?;
            let number =
                |at: usize| i32::from_le_bytes([0, 1, 2, 3].map(|byte| own[4 * at + byte]));
            Some([(number(0), number(1)), (number(2), number(3))])
        };
        let ([a, b], [c, d]) = (half(9)?, half(17)?);
        let mut pictures = [[0; 2]; 3];
        for (own, [from, to]) in pictures.iter_mut().zip(PICTURES) {
            *own = [of(from)?[3], of(to)?[2]];
        }
        Some(Self {
            own: [[first, first.wrapping_add(own[4])], [own[9], own[9].wrapping_add(own[12])]],
            plain: u32::from_le_bytes(of(PLAIN)?.get(2..6)?.try_into().ok()?),
            ways: [a, b, c, d],
            pictures,
        })
    }

    /// The picture of a tile of that *street*. *at*: the street so far from it, 0 for none.
    fn of(&self, street: u8, (picture, turn): (u8, u32), at: impl Fn(Tile) -> u8) -> u8 {
        if !self.own.iter().any(|[first, last]| (*first..=*last).contains(&street)) {
            return picture;
        }
        let way = |number: u32| self.ways[((number - (turn & 3)) & 3) as usize];
        let (first, second) = (way(7), way(6));
        let is_other =
            |own: Tile| self.plain.checked_shr(at(own).into()).is_none_or(|own| own & 1 == 0);
        let changes = |place: usize| match place {
            0 => is_other(first),
            1 => is_other(first) || is_other(second),
            _ => is_other((first.0 + second.0, first.1 + second.1)),
        };
        let place = self.pictures.iter().position(|own| own[0] == picture);
        place.filter(|own| changes(*own)).map_or(picture, |own| self.pictures[own][1])
    }
}

impl Numbers {
    fn read(game: &Game) -> Option<Self> {
        let program = Program::open(&game.exe()).ok()?;
        let (at, code) = program.located(AROUND.0, AROUND.1)?;
        let way = i32::from_le_bytes(code.get(3..7)?.try_into().ok()?);
        let table = (at + 7).checked_add_signed(way.into())?.checked_sub(4)?;
        let table: [u8; 64] = program.exactly(table)?;
        let number = |at: usize| i32::from_le_bytes([0, 1, 2, 3].map(|own| table[at + own]));
        let start = |(at, pattern): (u64, &str)| {
            let code = program.located(at, pattern)?.1;
            Some(u32::from_le_bytes(code.get(2..6)?.try_into().ok()?))
        };
        let starts = [start(STARTS[0])?, start(STARTS[1])?];
        let around = std::array::from_fn(|own| (number(8 * own), number(8 * own + 4)));
        Some(Self { around, starts, beside: Beside::read(&program)? })
    }
}

#[derive(Default)]
pub struct Quays {
    /// None: NOT FOUND in the program, and nothing is laid.
    numbers: Option<Numbers>,
    streets: HashMap<i64, Street>,
    under: HashMap<String, Ground>,
}

/// One large picture: how wide and deep, its pictures, and how its turn is drawn.
#[derive(Clone, Debug, PartialEq)]
struct Large {
    wide: i32,
    deep: i32,
    pictures: Vec<u8>,
    turns: u32,
}

/// What may stand in place of each picture.
#[derive(Debug, Default, PartialEq)]
struct Variations {
    /// The new picture, None for the same, and how its turn is drawn.
    single: HashMap<u8, Vec<(Option<u8>, u32)>>,
    large: HashMap<u8, Vec<Large>>,
}

/// One laid tile.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    street: i64,
    picture: u8,
    turn: u32,
    is_large: bool,
}

/// The number of a tile, with one of `Numbers::starts`; for the looks of fields too (`field_looks`).
pub(crate) fn mixed((x, z): Tile, start: u32) -> u32 {
    let own = (x as u32).wrapping_add((z as u32) << 16).wrapping_add(start);
    let own = own.wrapping_add(!(own << 15));
    let own = (own ^ (own >> 10)).wrapping_mul(9);
    let own = own ^ (own >> 6);
    let own = own.wrapping_add(!(own << 11));
    own ^ (own >> 16)
}

impl Variations {
    /// `S picture new turns count` and `M picture wide deep pictures.. turns count`.
    fn read(text: &str) -> Self {
        let mut found = Self::default();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let kind = words.next();
            let all: Option<Vec<i32>> = words.map(|own| own.parse().ok()).collect();
            let Some(all) = all else { continue };
            match (kind, &all[..]) {
                (Some("S"), &[picture, new, turns, count, ..]) => {
                    let own = (u8::try_from(new).ok(), turns as u32);
                    let list = found.single.entry(picture as u8).or_default();
                    list.extend(std::iter::repeat_n(own, count.max(0) as usize));
                }
                (Some("M"), &[picture, wide, deep, ref rest @ ..]) => {
                    let size = (wide.max(0) * deep.max(0)) as usize;
                    let (Some(own), Some(&[turns, count])) =
                        (rest.get(..size), rest.get(size..size + 2))
                    else {
                        continue;
                    };
                    let pictures = own.iter().map(|own| *own as u8).collect();
                    let own = Large { wide, deep, pictures, turns: turns as u32 };
                    let list = found.large.entry(picture as u8).or_default();
                    list.extend(std::iter::repeat_n(own, count.max(0) as usize));
                }
                _ => {}
            }
        }
        found
    }

    /// The large picture that begins at *tile*, over tiles that are all the same.
    fn spread(&self, starts: [u32; 2], tile: Tile, laid: &mut HashMap<Tile, Laid>) {
        let own = laid[&tile];
        let Some(list) = self.large.get(&own.picture).filter(|own| !own.is_empty()) else { return };
        let large = &list[mixed(tile, starts[0]) as usize % list.len()];
        let (wide, deep) =
            if own.turn & 1 == 0 { (large.wide, large.deep) } else { (large.deep, large.wide) };
        let turn =
            (mixed(tile, starts[1]) & 3).wrapping_mul(large.turns).wrapping_add(own.turn) & 3;
        let tiles = || (0..deep).flat_map(move |z| (0..wide).map(move |x| (x, z)));
        let at = |(x, z): Tile| (tile.0 + x, tile.1 + z);
        let is_same =
            |one: &Laid| (one.street, one.picture, one.turn) == (own.street, own.picture, own.turn);
        if !tiles().all(|own| laid.get(&at(own)).is_some_and(is_same)) {
            return;
        }
        for (x, z) in tiles() {
            let number = match turn {
                0 => x + z * wide,
                1 => (wide - 1 - x) * deep + z,
                2 => wide * deep - 1 - x - z * wide,
                _ => x * deep + deep - 1 - z,
            };
            let picture = large.pictures[number as usize];
            laid.insert(at((x, z)), Laid { picture, turn, is_large: wide * deep > 1, ..own });
        }
    }

    fn change(&self, starts: [u32; 2], tile: Tile, own: &mut Laid) {
        let Some(list) =
            self.single.get(&own.picture).filter(|list| !own.is_large && !list.is_empty())
        else {
            return;
        };
        let (new, turns) = list[mixed(tile, starts[0]) as usize % list.len()];
        own.turn = mixed(tile, starts[1]).wrapping_mul(turns).wrapping_add(own.turn) & 3;
        own.picture = new.unwrap_or(own.picture);
    }
}

fn is_inside(outline: &[[f64; 2]], [x, z]: [f64; 2]) -> bool {
    let before = outline.iter().cycle().skip(outline.len() - 1);
    outline
        .iter()
        .zip(before)
        .filter(|(own, last)| {
            (own[1] >= z) != (last[1] >= z)
                && own[0] - (last[0] - own[0]) / (last[1] - own[1]) * (own[1] - z) >= x
        })
        .count()
        % 2
        == 1
}

/// The middles of the tiles in the *outlines*.
fn middles(outlines: &[&Vec<[f64; 2]>]) -> Vec<[f64; 2]> {
    let all = || outlines.iter().copied().flatten();
    let low = [0, 1].map(|way| all().map(|own| own[way]).fold(f64::INFINITY, f64::min));
    let high = [0, 1].map(|way| all().map(|own| own[way]).fold(f64::NEG_INFINITY, f64::max));
    if low[0] >= high[0] || low[1] >= high[1] {
        return Vec::new();
    }
    let begin = low.map(|own| (own * 2.0).floor() / 2.0);
    let count = [0, 1].map(|way| (high[way] - begin[way]).ceil() as i32);
    let tiles = (0..count[1]).flat_map(|z| (0..count[0]).map(move |x| [x, z]));
    let tiles = tiles.map(|own| [0, 1].map(|way| begin[way] + f64::from(own[way]) + 0.5));
    tiles.filter(|own| outlines.iter().any(|outline| is_inside(outline, *own))).collect()
}

/// For each street the middles of its tiles.
fn areas(ground: &Ground, own: &Markers) -> Areas {
    let first = ground.streets[0];
    if let Some(base) =
        own.boxes.iter().find(|own| own.kind == "Dummy" && own.name.eq_ignore_ascii_case(BASE))
    {
        let ([x, _, z], [wide, _, deep]) = (base.place, base.half);
        let own = vec![
            [x - wide, z - deep],
            [x + wide, z - deep],
            [x + wide, z + deep],
            [x - wide, z + deep],
        ];
        return vec![(first, middles(&[&own]))];
    }
    if !ground.has_tiles {
        return Vec::new();
    }
    let of = |kind: &str| middles(&own.of_kind(kind).collect::<Vec<_>>());
    if own.of_kind(LAYERS[0].1).next().is_none() {
        return vec![(first, of(crate::markers::BUILDS))];
    }
    let layers = LAYERS.iter().zip(ground.streets).filter(|own| own.1 != 0);
    layers.map(|((_, outline), street)| (street, of(outline))).collect()
}

fn words(own: &Node, name: &str) -> HashSet<String> {
    own.find(name)
        .map_or("", |own| &own.text)
        .split(';')
        .filter(|own| !own.is_empty())
        .map(String::from)
        .collect()
}

impl Quays {
    /// From assets.xml, the *text*.
    pub fn read(text: &[u8], game: &Game) -> Option<Self> {
        let usual = inherited::usual(game, &["blocking"])?;
        let streets = inherited::usual(game, &["street"])?;
        let rest = inherited::defaults(game)?;
        let rest = |name: &str| inherited::default(&rest, "defaultvalues", name);
        let mut assets = Assets::read(text, TAGS)?;
        let number = |own: &Node, name: &str| own.value(name).trim().parse::<i64>().unwrap_or(0);
        let takes = |own: &Node| is_on(own, "overwritegrounddecalwithregionquay");
        assets.with_templates(&usual, |own| number(own, LAYERS[0].0) != 0 || takes(own));
        let mut regions = Vec::new();
        for line in assets.with_tag() {
            let Some(own) = assets.whole(&line, &["region"], &HashMap::new()) else { continue };
            let name = Some(own.value("regionid")).filter(|own| !own.is_empty());
            let name = name.or_else(|| Some(rest("region")?.value("regionid"))).unwrap_or_default();
            regions.push((name.to_owned(), OF_REGION.map(|tag| number(&own, tag))));
        }
        let mut found = Self { numbers: Numbers::read(game), ..Self::default() };
        for line in assets.with_tag() {
            let Some(own) = assets.whole(&line, &["blocking"], &usual) else { continue };
            let mut ground = Ground {
                streets: LAYERS.map(|(tag, _)| number(&own, tag)),
                has_tiles: is_on(&own, "hasbuildingbasetiles"),
                is_of_region: takes(&own),
            };
            if ground.is_of_region {
                let names = |own: &Node| {
                    let own = down(own, &["values", "building"])
                        .map_or("", |own| own.value("associatedregions"));
                    own.split(';').filter(|own| !own.is_empty()).map(String::from).collect()
                };
                let names = assets.first(&line, names);
                let named = names.iter().find_map(|name| regions.iter().find(|own| own.0 == *name));
                let Some(own) = named.or(regions.first()) else { continue };
                ground.streets[..2].copy_from_slice(&own.1);
            }
            if ground.streets[0] == 0 {
                continue;
            }
            for guid in ground.streets.into_iter().filter(|own| *own != 0) {
                if !found.streets.contains_key(&guid) {
                    let line = assets.line(guid);
                    let own = assets.whole(&line, &["street"], &streets);
                    found.streets.extend(own.map(|own| (guid, Street::of(&own))));
                }
            }
            let mut shown = assets.looks(&line).concat();
            shown.retain(|own| game.has(own));
            if shown.is_empty() {
                shown.extend(
                    assets.first(&line, |own| inherited::files(own, game)).into_iter().next(),
                );
            }
            for file in shown {
                found.under.entry(file).or_insert(ground);
            }
        }
        found.fills(rest("street"));
        Some(found)
    }

    /// The rows and columns of a street that does not say them: those of *rest*, the game's own.
    fn fills(&mut self, rest: Option<&Node>) {
        let number = |name: &str| {
            rest.and_then(|own| own.value(name).trim().parse::<usize>().ok()).unwrap_or(0)
        };
        let rest = ["stylerows", "stylecols"].map(number);
        for own in self.streets.values_mut() {
            own.rows = if own.rows == 0 { rest[0] } else { own.rows };
            own.columns = if own.columns == 0 { rest[1] } else { own.columns };
        }
    }

    /// Which tiles lie under objects that share a raster: whose each is, its middle and what it shows. What is not
    /// readable goes into *notes*.
    fn laid(
        &self,
        all: &[Stood],
        notes: &mut Vec<String>,
        game: &Game,
    ) -> Vec<(usize, [f64; 2], Laid)> {
        let areas = || all.iter().flat_map(|own| &own.areas);
        let Some(first) = areas().find_map(|own| own.1.first()) else { return Vec::new() };
        // The object stands so that its tiles are those of the map.
        let shift = first.map(|own| (own - 0.5).rem_euclid(1.0));
        let tile = |own: &[f64; 2]| {
            // The middle of a tile is half a tile from its edges, so what a turn rounds changes nothing.
            let own = [0, 1].map(|way| (own[way] - shift[way]).floor() as i32);
            (own[0], own[1])
        };
        let owners: HashMap<Tile, usize> = all
            .iter()
            .enumerate()
            .flat_map(|(at, own)| own.areas.iter().flat_map(|own| &own.1).map(move |own| (own, at)))
            .map(|(own, at)| (tile(own), at))
            .collect();
        let streets: HashMap<Tile, i64> =
            areas().flat_map(|(street, all)| all.iter().map(|own| (tile(own), *street))).collect();
        let middle =
            |own: Tile| [f64::from(own.0) + 0.5 + shift[0], f64::from(own.1) + 0.5 + shift[1]];
        let laid = self.picks(&streets, notes, game);
        laid.into_iter().map(|(own, laid)| (owners[&own], middle(own), laid)).collect()
    }

    /// What each tile of *streets*, on the raster of the map, shows, row by row. What is not readable goes into *notes*.
    fn picks(
        &self,
        streets: &HashMap<Tile, i64>,
        notes: &mut Vec<String>,
        game: &Game,
    ) -> Vec<(Tile, Laid)> {
        let Some(Numbers { around, starts, beside }) = self.numbers else {
            notes.push("how the tiles of a street are picked is NOT FOUND in the program".into());
            return Vec::new();
        };
        let mut guids: Vec<i64> = streets.values().copied().collect();
        guids.sort_unstable();
        guids.dedup();
        let (mut laid, mut varied) = (HashMap::new(), HashMap::new());
        for guid in &guids {
            let Some(street) = self.streets.get(guid) else {
                notes.push(format!("the street {guid} is not in assets.xml"));
                continue;
            };
            if street.is_elsewhere && street.mapping.is_empty() {
                notes.push(format!("the street {guid} {ELSEWHERE}"));
                continue;
            }
            let Some(mapping) = game.bytes(&street.mapping).ok().filter(|own| own.len() >= 512)
            else {
                notes.push(format!("the street {guid}: {:?} is not readable", street.mapping));
                continue;
            };
            let counts = |other: &i64| {
                let groups = self.streets.get(other).map(|own| &own.groups);
                other == guid || groups.is_some_and(|own| !own.is_disjoint(&street.adapts_to))
            };
            for (&(x, z), _) in streets.iter().filter(|own| own.1 == guid) {
                let near = around
                    .iter()
                    .map(|own| streets.get(&(x + own.0, z + own.1)).is_some_and(counts));
                let mask =
                    near.enumerate().fold(0, |mask, (bit, is)| mask | usize::from(is) << bit);
                let (picture, turn) = (mapping[2 * mask], u32::from(mapping[2 * mask + 1]) & 3);
                let number = |own: Tile| {
                    let own =
                        streets.get(&(x + own.0, z + own.1)).and_then(|own| self.streets.get(own));
                    own.map_or(0, |own| own.number)
                };
                let picture = beside.of(street.number, (picture, turn), number);
                laid.insert((x, z), Laid { street: *guid, picture, turn, is_large: false });
            }
            let text = game.bytes(&street.variation).unwrap_or_default();
            varied.insert(*guid, Variations::read(&String::from_utf8_lossy(&text)));
        }
        let mut order: Vec<Tile> = laid.keys().copied().collect();
        order.sort_unstable_by_key(|own| (own.1, own.0));
        for &own in &order {
            varied[&laid[&own].street].spread(starts, own, &mut laid);
        }
        let last = |own: &Tile| {
            let mut one = laid[own];
            varied[&one.street].change(starts, *own, &mut one);
            (*own, one)
        };
        order.iter().map(last).collect()
    }

    /// Lays what is under *cfg*, as if nothing stood beside it.
    pub fn lay(&self, cfg: &str, game: &Game, found: &mut Mounted) {
        let Some(own) = self.stood(cfg, Place::default(), &mut HashMap::new(), game) else {
            return;
        };
        let before = found.all.len();
        let mut tiles = self.put(std::slice::from_ref(&own), game);
        found.all.append(&mut tiles.all[0]);
        found.notes.append(&mut tiles.notes);
        if found.all.len() > before {
            let count = found.all.len() - before;
            let own = if own.ground.is_of_region {
                ", that of one region; the game takes that of its island"
            } else {
                ""
            };
            found.told.push(format!("{count} tiles of the quay under it{own}; which variation goes by the place on the map"));
        }
    }

    /// Lays the tiles under objects of one scene anew, so that those side by side have one edge around them all. *all*:
    /// the .cfg of each, where it stands, and what is on it. An object off the raster of the others keeps its own
    /// edge. Back comes what there is to tell, and what is not drawn.
    pub fn together(
        &self,
        all: &mut [(&str, Place, &mut Vec<Mount>)],
        game: &Game,
    ) -> [Vec<String>; 2] {
        let (mut read, mut groups) = (HashMap::new(), Vec::<(Vec<usize>, Vec<Stood>)>::new());
        for (at, (cfg, place, _)) in all.iter().enumerate() {
            let Some(own) = self.stood(&cfg.to_lowercase(), *place, &mut read, game) else {
                continue;
            };
            match groups.iter_mut().find(|other| other.1[0].fits(&own)) {
                Some(group) => {
                    group.0.push(at);
                    group.1.push(own);
                }
                None => groups.push((vec![at], vec![own])),
            }
        }
        let (mut told, mut notes) = (Vec::new(), Vec::new());
        for (whose, stood) in groups.into_iter().filter(|own| own.0.len() > 1) {
            let mut tiles = self.put(&stood, game);
            let is_tile = |own: &Mount| own.label.starts_with(LABEL);
            let mut was = 0;
            for (at, new) in whose.iter().zip(&mut tiles.all) {
                let mounts = &mut *all[*at].2;
                was += mounts.iter().filter(|own| is_tile(own)).count();
                mounts.retain(|own| !is_tile(own));
                mounts.append(new);
            }
            let now = tiles.count;
            told.push(format!(
                "{} objects on one ground: {now} tiles with a prop in place of {was}",
                stood.len()
            ));
            notes.append(&mut tiles.notes);
        }
        [told, notes]
    }

    /// The object *cfg* with the tiles under it, where it stands. None: nothing lies under it. *read*: what the
    /// objects before it had.
    fn stood(
        &self,
        cfg: &str,
        place: Place,
        read: &mut HashMap<String, Areas>,
        game: &Game,
    ) -> Option<Stood> {
        let ground = *self.under.get(cfg)?;
        let own =
            read.entry(cfg.into()).or_insert_with(|| areas(&ground, &Markers::read(cfg, game)));
        let there = |[x, z]: &[f64; 2]| {
            let mut own = place;
            own.then(Place { position: [*x, 0.0, *z], ..Place::default() });
            [own.position[0], own.position[2]]
        };
        let areas: Areas =
            own.iter().map(|own| (own.0, own.1.iter().map(there).collect())).collect();
        areas.iter().any(|own| !own.1.is_empty()).then_some(Stood { ground, place, areas })
    }

    /// The tiles under objects that share a raster, as mounts of each.
    fn put(&self, all: &[Stood], game: &Game) -> Tiles {
        let mut found = Tiles { all: all.iter().map(|_| Vec::new()).collect(), ..Tiles::default() };
        let laid = self.laid(all, &mut found.notes, game);
        let mut props = HashMap::new();
        let mut flat = HashMap::<i64, usize>::new();
        for (whose, [x, z], own) in laid {
            let street = &self.streets[&own.street];
            // Without a .cfg it has no style, and the game leaves its tiles out (0x140c68202, 0x141dcae10).
            if street.cfg.is_empty() {
                continue;
            }
            let props = props.entry(own.street).or_insert_with(|| street.props(game));
            let Some((file, inner)) = props.get(&own.picture.into()) else {
                *flat.entry(own.street).or_default() += 1;
                continue;
            };
            // A quarter against the clock, x to the right and z up: (x, z) becomes (-z, x) (0x141dc7523).
            let half = -f64::from(own.turn) * std::f64::consts::FRAC_PI_4;
            let rotation = [0.0, half.sin(), 0.0, half.cos()];
            let mut place =
                all[whose].within(Place { position: [x, 0.0, z], rotation, ..Place::default() });
            let label = format!("{LABEL} {} {}", place.position[0], place.position[2]);
            place.then(*inner);
            found.all[whose].push(Mount { cfg: file.clone(), place, joint: None, label });
            found.count += 1;
        }
        let mut flat: Vec<_> = flat.into_iter().collect();
        flat.sort_unstable();
        for (street, count) in flat {
            let file = &self.streets[&street].cfg;
            found.notes.push(format!(
                "{count} tiles of the street {street} under it, which have no prop in {file}"
            ));
        }
        found
    }
}

/// For each street the middles of its tiles.
type Areas = Vec<(i64, Vec<[f64; 2]>)>;

/// An object with what lies under it, in the scene.
struct Stood {
    ground: Ground,
    place: Place,
    areas: Areas,
}

/// Laid tiles: those of each object, how many, and what is not drawn.
#[derive(Default)]
struct Tiles {
    all: Vec<Vec<Mount>>,
    count: usize,
    notes: Vec<String>,
}

impl Stood {
    /// Whether the tiles of both lie on one raster, at one height.
    fn fits(&self, other: &Self) -> bool {
        let is_whole = |own: f64| (own - own.round()).abs() < NEAR;
        let first = |own: &Self| own.areas.iter().find_map(|own| own.1.first().copied());
        let quarters = |own: &Self| {
            let [_, y, _, w] = own.place.rotation;
            2.0 * y.atan2(w) / std::f64::consts::FRAC_PI_2
        };
        let (Some(a), Some(b)) = (first(self), first(other)) else { return false };
        is_whole(a[0] - b[0])
            && is_whole(a[1] - b[1])
            && is_whole(quarters(self) - quarters(other))
            && is_whole(quarters(self))
            && (self.place.position[1] - other.place.position[1]).abs() < NEAR
    }

    /// What stands at *there* in the scene, on the ground, as the object has it on itself.
    fn within(&self, there: Place) -> Place {
        let [x, y, z, w] = self.place.rotation;
        let back = [-x, -y, -z, w];
        let from = self.place.position;
        let far = [there.position[0] - from[0], 0.0, there.position[2] - from[2]];
        Place { position: rotated(back, far), rotation: multiplied(back, there.rotation), ..there }
    }
}

/// Why nothing lies there, of a street whose asset says so.
const ELSEWHERE: &str = "is not drawn as ground by the game (IsRenderedExternally)";

impl Street {
    fn of(own: &Node) -> Self {
        let number = |name: &str| own.value(name).trim().parse().unwrap_or(0);
        let file = |name: &str| {
            Some(own.value(name)).filter(|own| !own.is_empty()).map(|own| resolved("", own))
        };
        Self {
            number: own.value("internalid").trim().parse::<i64>().unwrap_or(0) as u8,
            cfg: file("cfgfilename").unwrap_or_default(),
            mapping: file("decalmapping").unwrap_or_default(),
            variation: file("decalvariation").unwrap_or_default(),
            rows: number("stylerows"),
            columns: number("stylecols"),
            groups: words(own, "adaptgroups"),
            adapts_to: words(own, "neighborsthatmakeusadapt"),
            additions: own
                .child("cfgadditionatlas")
                .into_iter()
                .flat_map(|own| &own.children)
                .map(|own| resolved("", own.value("cfg")))
                .collect(),
            is_of_cfgs: is_on(own, "rendercfgadditioninsteadofdecal"),
            is_elsewhere: is_on(own, "isrenderedexternally"),
        }
    }

    /// For each picture its prop, as it stands about the middle of its cell.
    fn props(&self, game: &Game) -> HashMap<usize, (String, Place)> {
        let Ok(text) = game.bytes(&self.cfg) else { return HashMap::new() };
        let root = Node::read(&String::from_utf8_lossy(&text));
        let extents = root.entries("decals", "DECAL").next();
        let Some([wide, _, deep]) =
            extents.map(|own| own.numbers("extents", ['x', 'y', 'z'], [0.0; 3]))
        else {
            return HashMap::new();
        };
        let mut all = Vec::new();
        for container in root.entries("propcontainers", "PROPCONTAINER") {
            for own in container.entries("props", "PROP") {
                let mut place = container.place(0).0;
                place.then(own.place(0).0);
                all.push((resolved("", own.value("filename")), place));
            }
        }
        let cells =
            (0..self.rows).flat_map(|row| (0..self.columns).map(move |column| (row, column)));
        let of = |(row, column): (usize, usize)| {
            let middle = [column as f64 + 0.5 - wide, deep - row as f64 - 0.5];
            let is_near = |own: &&(String, Place)| {
                let [x, _, z] = own.1.position;
                (x - middle[0]).abs() < 0.5 && (z - middle[1]).abs() < 0.5
            };
            let (file, mut place) = all.iter().find(is_near)?.clone();
            place.position[0] -= middle[0];
            place.position[2] -= middle[1];
            Some((row * self.columns + column, (file, place)))
        };
        cells.filter_map(of).filter(|own| game.has(&own.1.0)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;
    use crate::game::Which;

    fn square(low: f64, high: f64) -> Vec<[f64; 2]> {
        vec![[low, low], [low, high], [high, high], [high, low]]
    }

    const BESIDE: Beside = Beside {
        own: [[11, 12], [30, 31]],
        plain: 0x4000_5801,
        ways: [(0, 1), (1, 0), (0, -1), (-1, 0)],
        pictures: [[3, 39], [4, 30], [1, 22]],
    };

    #[test]
    fn another_street_beside_a_tile_changes_its_picture() {
        let of = |street, picture, turn, other: Tile, number| {
            BESIDE.of(street, (picture, turn), |at| if at == other { number } else { 0 })
        };
        // Turn 0: the first way is (-1, 0), the second (0, -1).
        assert_eq!(of(12, 3, 0, (-1, 0), 17), 39);
        assert_eq!(of(12, 3, 0, (0, -1), 17), 3);
        assert_eq!(of(12, 3, 1, (0, -1), 17), 39);
        assert_eq!([(-1, 0), (0, -1), (1, 0)].map(|at| of(31, 4, 0, at, 32)), [30, 30, 4]);
        assert_eq!([(-1, -1), (0, -1)].map(|at| of(30, 1, 0, at, 200)), [22, 1]);
        // Those of the quay itself change nothing, and no other street and picture changes.
        assert_eq!([0, 11, 12, 14, 30].map(|own| of(12, 3, 0, (-1, 0), own)), [3; 5]);
        assert_eq!(of(12, 3, 0, (-1, 0), 31), 39);
        assert_eq!([of(17, 3, 0, (-1, 0), 12), of(12, 2, 0, (-1, 0), 17)], [3, 2]);
    }

    #[test]
    fn a_tile_belongs_where_its_middle_is() {
        assert_eq!(
            middles(&[&square(-1.0, 1.0)]),
            [[-0.5, -0.5], [0.5, -0.5], [-0.5, 0.5], [0.5, 0.5]]
        );
        assert_eq!(middles(&[&square(-0.5, 0.5)]), [[0.0, 0.0]]);
        let corner = vec![[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]];
        assert_eq!(middles(&[&corner]), [[0.5, 0.5], [1.5, 0.5], [0.5, 1.5]]);
        assert!(middles(&[]).is_empty());
    }

    #[test]
    fn a_large_picture_needs_tiles_that_are_the_same() {
        let own = Variations::read("# a word\nM 0 2 1 40 41 0 1\nS 0 8 0 2\nS 7 -1 1 1\n");
        assert_eq!(own.single[&0], [(Some(8), 0); 2]);
        assert_eq!(own.single[&7], [(None, 1)]);
        let one = Laid { street: 1, picture: 0, turn: 0, is_large: false };
        let of = |turn, tiles: &[Tile]| {
            let mut laid: HashMap<_, _> =
                tiles.iter().map(|at| (*at, Laid { turn, ..one })).collect();
            own.spread([0; 2], (0, 0), &mut laid);
            tiles.iter().map(|at| laid[at].picture).collect::<Vec<_>>()
        };
        assert_eq!(of(0, &[(0, 0), (1, 0)]), [40, 41]);
        assert_eq!(of(2, &[(0, 0), (1, 0)]), [41, 40]);
        assert_eq!(of(1, &[(0, 0), (0, 1)]), [40, 41]);
        assert_eq!(of(3, &[(0, 0), (0, 1)]), [41, 40]);
        assert_eq!(of(0, &[(0, 0), (0, 1)]), [0, 0]);
        let mut large = Laid { is_large: true, ..one };
        own.change([0; 2], (0, 0), &mut large);
        assert_eq!(large.picture, 0);
    }

    /// Every building with a street under it.
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn the_quays_of_the_game() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let mut games = games.split(';').map(|own| Game::open(own.as_ref()).unwrap());
        let game = games.find(|own| own.which == Which::Anno1800).unwrap();
        let text = game.bytes(catalogue::sources(game.which).assets).unwrap();
        let begun = std::time::Instant::now();
        let own = Quays::read(&text, &game).unwrap();
        println!("TOOK {:?}, {:?}", begun.elapsed(), own.numbers);
        let around = [(-1, 1), (0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0)];
        let beside = BESIDE;
        assert_eq!(own.numbers, Some(Numbers { around, starts: [0xB0BF, 0x1617E], beside }));
        // The same without the rule for another street: no street has a number in its ranges.
        let mut without = Quays::read(&text, &game).unwrap();
        without.numbers = Some(Numbers {
            around,
            starts: [0xB0BF, 0x1617E],
            beside: Beside { own: [[1, 0]; 2], ..BESIDE },
        });
        let mut changed = 0;
        let mut streets: Vec<_> = own.streets.iter().collect();
        streets.sort_unstable_by_key(|own| own.0);
        for (guid, street) in streets {
            let count = own.under.values().filter(|own| own.streets.contains(guid)).count();
            println!(
                "STREET {guid} under {count}: {} props, {street:?}",
                street.props(&game).len()
            );
        }
        let (mut files, mut shown) = (own.under.iter().collect::<Vec<_>>(), 0);
        files.sort_unstable_by_key(|own| own.0);
        for (file, ground) in files {
            let mut found = Mounted::default();
            let begun = std::time::Instant::now();
            own.lay(file, &game, &mut found);
            let took = begun.elapsed().as_millis();
            let stood = own.stood(file, Place::default(), &mut HashMap::new(), &game);
            let of = |quays: &Quays| match &stood {
                Some(own) => quays.laid(std::slice::from_ref(own), &mut Vec::new(), &game),
                None => Vec::new(),
            };
            let (laid, was) = (of(&own), of(&without));
            let new: Vec<_> =
                laid.iter().zip(&was).filter(|own| own.0.2.picture != own.1.2.picture).collect();
            changed += usize::from(!new.is_empty());
            println!(
                "QUAY {file}: {} tiles in {took} ms, {} changed beside another street",
                found.all.len(),
                new.len()
            );
            new.iter().for_each(|(own, was)| {
                println!("    CHANGED {:?} at {:?}, was {}", own.2.picture, own.1, was.2.picture)
            });
            println!("    {ground:?} {:?}", found.notes);
            shown += usize::from(!found.all.is_empty());
        }
        println!(
            "QUAYS {}, {shown} shown, {changed} with a tile that another street changes",
            own.under.len()
        );
        assert!(shown > 0);
    }

    /// Fields side by side have one fence around them all, as in the game, however each is turned; one that
    /// stands apart or off the raster keeps its own.
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn fields_side_by_side_have_one_fence() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let mut games = games.split(';').map(|own| Game::open(own.as_ref()).unwrap());
        let game = games.find(|own| own.which == Which::Anno1800).unwrap();
        let text = game.bytes(catalogue::sources(game.which).assets).unwrap();
        let own = Quays::read(&text, &game).unwrap();
        let is_field = |file: &&String| {
            let tiles = own.stood(file, Place::default(), &mut HashMap::new(), &game);
            own.under[*file].streets[0] == 101200
                && tiles
                    .is_some_and(|own| own.areas.iter().map(|own| own.1.len()).sum::<usize>() == 1)
        };
        let mut files: Vec<_> = own.under.keys().filter(is_field).collect();
        files.sort_unstable();
        println!("FIELDS {files:?}");
        let field = files[0];
        let alone = |found: &mut Mounted| own.lay(field, &game, found);
        let mut one = Mounted::default();
        alone(&mut one);
        // Where each prop stands in the scene.
        let shows = |stands: &[Place]| {
            let mut mounts: Vec<Vec<Mount>> = stands.iter().map(|_| one.all.clone()).collect();
            let mut all: Vec<_> = stands
                .iter()
                .zip(&mut mounts)
                .map(|(at, own)| (field.as_str(), *at, own))
                .collect();
            let [told, _] = own.together(&mut all, &game);
            let mut found = Vec::new();
            for (at, own) in stands.iter().zip(&mounts) {
                for mount in own {
                    let mut place = *at;
                    place.then(mount.place);
                    found.push((
                        mount.cfg.clone(),
                        place.matrix().map(|own| (own * 1000.0).round() as i64),
                    ));
                }
            }
            found.sort_unstable();
            (found, told)
        };
        let at = |x: f64, z: f64, quarters: f64| {
            let half = quarters * std::f64::consts::FRAC_PI_4;
            Place {
                position: [x, 0.0, z],
                rotation: [0.0, half.sin(), 0.0, half.cos()],
                ..Place::default()
            }
        };
        let square: Vec<_> =
            (0..25).map(|own| at(f64::from(own % 5), f64::from(own / 5), 0.0)).collect();
        let (whole, told) = shows(&square);
        println!("WHOLE {} props of 25 fields, {} of one, {told:?}", whole.len(), one.all.len());
        // Nothing of the nine in the middle: those have a neighbour on every side.
        let inside = |own: &[i64; 16]| [12, 14].iter().all(|way| (600..3400).contains(&own[*way]));
        assert_eq!(whole.iter().filter(|own| inside(&own.1)).count(), 0);
        assert!(!whole.is_empty() && told.len() == 1);
        // How a field is turned does not matter for the fence.
        let turned: Vec<_> = square
            .iter()
            .zip(0..)
            .map(|(own, way)| at(own.position[0], own.position[2], f64::from(way % 4)))
            .collect();
        assert_eq!(shows(&turned).0, whole);
        // Apart, off the raster or turned by less than a quarter: as each alone.
        for other in [at(9.0, 0.0, 0.0), at(1.4, 0.0, 0.0), at(1.0, 0.0, 0.5)] {
            assert_eq!(shows(&[at(0.0, 0.0, 0.0), other]).0.len(), 2 * one.all.len());
        }
    }
}
