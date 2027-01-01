//! Anno 117's lava rivers: which island holds them, their course and their mesh. The twin of app/lava_rivers_117.py.
//!
//! A River asset has no model. Its rivers lie in the islands: gamedata.data keeps each as an object with the number of the
//! asset, a BezierPath (place `p`, width `w` and three speeds `u0` of each point) and River/RenderFlags, whose bit
//! IWF_LAVA makes it lava. rd3d.data holds the heights of the island's ground.
//!
//! The mesh follows the builder of the game (0x1425136b0): between two points of a lava river it cuts straight lines (the
//! handles of the curve are not used), IWF_REVERSE turns the order and swaps the shores, and the corners lie half a width
//! to both sides, across the level course.
//!
//! NOT PRESENT: the game groups rivers that lie close together and gives each group a flow picture of its own. One for all
//! lava rivers of the island has the same texels, since its grid is whole metres.
use std::collections::HashMap;

use crate::archive::inside;
use crate::filedb::{Entry, Held, bytes, child, read};
use crate::game::Game;
use crate::phases::Phases;
use crate::shader_text::ShaderText;

const FLAGS: &str = "data/shaders/include/functions_inland_water.fxh";
const CORNERS: &str = "data/shaders/include/functions_water.fxh";
const MARK: &[u8] = b"LavaFlowOffset\0"; // only islands with a late or lasting lava river name it
const DOCUMENT: [u8; 8] = [8, 0, 0, 0, 0xfd, 0xff, 0xff, 0xff];
/// Place 3, normal, tangent, bitangent 4 each, picture place 2, speeds 3, flags.
pub const CORNER_FLOATS: usize = 21;

type Place = [f64; 3];

/// The bits that the shipped shaders name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flags {
    lava: u32,
    reverse: u32,
    right_shore: u32,
    start: u32,
    end: u32,
}

impl Flags {
    pub(super) fn read(game: &Game) -> Result<Self, String> {
        let (rivers, corners) = (ShaderText::read(game, FLAGS)?, ShaderText::read(game, CORNERS)?);
        let number = |text: &str, name: &str| {
            let own = text.trim();
            let own =
                own.strip_prefix("0x").map_or(own.parse(), |own| u32::from_str_radix(own, 16));
            own.map_err(|_| format!("{name} in the shaders of water"))
        };
        let bit = |name: &str| {
            let all = rivers.members();
            let own = all.iter().find(|own| own.0 == name).ok_or(format!("{name} in {FLAGS}"))?;
            number(own.1, name)
        };
        let of_corner = |name: &str| {
            let own = corners.define(name)?;
            number(own.trim_end().rsplit(' ').next().unwrap_or(""), name)
        };
        Ok(Self {
            lava: bit("IWF_LAVA")?,
            reverse: bit("IWF_REVERSE")?,
            right_shore: of_corner("IVF_IS_RIGHT_SHORE")?,
            start: of_corner("IVF_IS_START")?,
            end: of_corner("IVF_IS_END")?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub place: Place,
    pub width: f64,
    pub speeds: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct River {
    pub flags: u32,
    /// cIWLavaFlowOffset: metres that the front starts behind.
    pub offset: f64,
    order: i32,
    pub points: Vec<Point>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Terrain {
    /// Metres along each side.
    pub size: f64,
    /// Texels along each side.
    pub texels: usize,
    /// Rows of numbers of 16 bits, from the lowest to the highest height there is.
    pub heights: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Island {
    pub path: String,
    pub rivers: Vec<River>,
    pub terrain: Terrain,
    /// Where the volcanoes stand and how they are turned.
    pub places: HashMap<i64, (Place, [f64; 4])>,
}

/// Every island with lava rivers.
pub(super) fn islands(game: &Game, phases: &Phases, flags: Flags) -> Result<Vec<Island>, String> {
    let mut paths: Vec<&str> = game.names().filter(|own| own.ends_with(".a7m")).collect();
    paths.sort_unstable();
    let mut found = Vec::new();
    for path in paths {
        let map = game.bytes(path)?;
        let file =
            |name: &str| inside(&map, |own| own.to_lowercase().rsplit('/').next() == Some(name));
        let Some(data) = file("gamedata.data")? else { continue };
        if !data.windows(MARK.len()).any(|own| own == MARK) {
            continue;
        }
        let tree = read(&data).ok_or(format!("gamedata.data of {path}"))?;
        let (mut rivers, mut places) = (Vec::new(), HashMap::new());
        visit(&tree, &mut |node| {
            let Some(guid) = bytes(node, "guid").and_then(whole) else { return };
            let guid = i64::from(guid);
            if let Some(place) = bytes(node, "Position")
                .and_then(floats)
                .filter(|_| phases.volcanoes.contains(&guid))
            {
                let turned = child(node, "Mesh").and_then(|own| floats(bytes(own, "Orientation")?));
                places.insert(guid, (place, turned.unwrap_or([0.0, 0.0, 0.0, 1.0])));
            }
            if phases.rivers.contains(&guid) {
                rivers.extend(River::of(node, flags));
            }
        });
        if rivers.is_empty() {
            continue;
        }
        rivers.sort_by_key(|own| own.order);
        let ground = file("rd3d.data")?.and_then(|own| Terrain::of(&own));
        let terrain = ground.ok_or(format!("the heights in rd3d.data of {path}"))?;
        found.push(Island { path: path.into(), rivers, terrain, places });
    }
    Ok(found)
}

/// Show *take* every node of *tree*, those of the documents that lie in values too.
fn visit(tree: &[Entry], take: &mut impl FnMut(&[Entry])) {
    take(tree);
    for own in tree {
        match &own.held {
            Held::Nodes(own) => visit(own, take),
            Held::Bytes(own) if own.len() > 16 && own.ends_with(&DOCUMENT) => {
                if let Some(own) = read(own) {
                    visit(&own, take);
                }
            }
            Held::Bytes(_) => {}
        }
    }
}

fn whole(raw: &[u8]) -> Option<u32> {
    raw.try_into().ok().map(u32::from_le_bytes)
}

fn floats<const N: usize>(raw: &[u8]) -> Option<[f64; N]> {
    let own = raw
        .as_chunks::<4>()
        .0
        .iter()
        .map(|own| f64::from(f32::from_le_bytes([own[0], own[1], own[2], own[3]])));
    own.collect::<Vec<_>>().try_into().ok()
}

impl River {
    /// None: it is no lava, or has no course. The format leaves out what is 0.
    fn of(node: &[Entry], flags: Flags) -> Option<Self> {
        let settings = child(node, "River")?;
        let number = |name| bytes(settings, name).and_then(whole).unwrap_or(0);
        let own = number("RenderFlags");
        let curve = child(child(child(node, "BezierPath")?, "Path")?, "BezierCurve")?;
        let point = |own: &Entry| {
            let Held::Nodes(own) = &own.held else { return None };
            let [width] = bytes(own, "w").and_then(floats).unwrap_or_default();
            Some(Point {
                place: bytes(own, "p").and_then(floats).unwrap_or_default(),
                width,
                speeds: bytes(own, "u0").and_then(floats).unwrap_or_default(),
            })
        };
        let points: Vec<Point> = curve.iter().filter_map(point).collect();
        (own & flags.lava != 0 && points.len() > 1).then(|| Self {
            flags: own,
            offset: f64::from(number("LavaFlowOffset") as i32),
            order: number("RenderOrder") as i32,
            points,
        })
    }

    /// Metres from the first to the last point.
    pub fn length(&self) -> f64 {
        self.points.windows(2).map(|own| size(minus(own[1].place, own[0].place))).sum()
    }

    /// The corners, left and right shore in turn, and the numbers of those of its patches of four.
    pub fn mesh(&self, pieces: usize, flags: Flags) -> (Vec<f32>, Vec<u32>) {
        let mut knots = self.cut(pieces);
        let is_reverse = self.flags & flags.reverse != 0;
        if is_reverse {
            knots.reverse();
        }
        let (mut corners, mut along, last) = (Vec::new(), 0.0, knots.len() - 1);
        for (number, own) in knots.iter().enumerate() {
            let (before, after) =
                (knots[number.saturating_sub(1)].place, knots[last.min(number + 1)].place);
            along += size(minus(own.place, before));
            let tangent = unit(minus(after, before));
            let (ahead, behind) = (level(own.place, after), level(before, own.place));
            let course = unit(std::array::from_fn(|axis| ahead[axis] + behind[axis]));
            let side = [course[2], 0.0, -course[0]];
            let normal = unit(cross(tangent, side));
            let end = if number == 0 { flags.start } else { 0 }
                | if number == last { flags.end } else { 0 };
            for (sign, across) in [(0.5, 0.0), (-0.5, own.width)] {
                let is_right = (sign < 0.0) != is_reverse;
                let mut put = |own: &[f64]| corners.extend(own.iter().map(|&own| own as f32));
                put(&std::array::from_fn::<_, 3, _>(|axis| {
                    own.place[axis] + sign * own.width * side[axis]
                }));
                [normal, tangent, side].into_iter().for_each(|axis| put(&packed(axis)));
                put(&[along, across]);
                put(&own.speeds);
                put(&[f64::from(end | if is_right { flags.right_shore } else { 0 })]);
            }
        }
        let patches = (0..2 * last as u32).step_by(2);
        (corners, patches.flat_map(|own| [own, own + 1, own + 3, own + 2]).collect())
    }

    fn cut(&self, pieces: usize) -> Vec<Point> {
        let mut found = Vec::new();
        for own in self.points.windows(2) {
            let (a, b) = (own[0], own[1]);
            for piece in 0..pieces {
                let far = piece as f64 / pieces as f64;
                let mixed = |a: Place, b: Place| {
                    std::array::from_fn(|axis| a[axis] + (b[axis] - a[axis]) * far)
                };
                found.push(Point {
                    place: mixed(a.place, b.place),
                    width: a.width + (b.width - a.width) * far,
                    speeds: mixed(a.speeds, b.speeds),
                });
            }
        }
        found.extend(self.points.last());
        found
    }
}

impl Terrain {
    fn of(data: &[u8]) -> Option<Self> {
        let tree = read(data)?;
        let ground = child(&tree, "Terrain")?;
        let grid = whole(bytes(ground, "GridWidth")?)?;
        let [scale] = floats(bytes(ground, "UnitScale")?)?;
        let map = child(ground, "CoarseHeightMap")?;
        let across = whole(bytes(map, "width")?)? as usize;
        // The last row and column repeat the edge; the texture of the shader lacks them.
        let texels = across.checked_sub(1).filter(|&own| own > 0)?;
        let rows = bytes(map, "map")?.get(..2 * across * texels)?.chunks_exact(2 * across);
        let heights = rows.flat_map(|own| &own[..2 * texels]).copied().collect();
        Some(Self { size: f64::from(grid) * scale, texels, heights })
    }
}

/// An axis as the four bytes of the corner, blue first, read back as 0 to 1.
fn packed(axis: Place) -> [f64; 4] {
    let [x, y, z] = axis.map(|own| ((own * 0.5 + 0.5) * 255.0 + 0.5).floor() / 255.0);
    [z, y, x, 0.0]
}

fn minus(a: Place, b: Place) -> Place {
    std::array::from_fn(|axis| a[axis] - b[axis])
}

fn level(a: Place, b: Place) -> Place {
    unit([b[0] - a[0], 0.0, b[2] - a[2]])
}

fn cross(a: Place, b: Place) -> Place {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn size(own: Place) -> f64 {
    own.iter().map(|own| own * own).sum::<f64>().sqrt()
}

fn unit(own: Place) -> Place {
    let size = size(own);
    if size > 0.0 { own.map(|own| own / size) } else { [0.0; 3] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_straight_river_has_its_shores_half_a_width_away() {
        let flags = Flags { lava: 4, reverse: 8, right_shore: 1, start: 2, end: 4 };
        let point = |z| Point { place: [0.0, 1.0, z], width: 4.0, speeds: [1.0; 3] };
        let mut river =
            River { flags: 4, offset: 0.0, order: 0, points: vec![point(0.0), point(10.0)] };
        let (corners, patches) = river.mesh(2, flags);
        assert_eq!(
            (corners.len(), &patches[..]),
            (6 * CORNER_FLOATS, &[0, 1, 3, 2, 2, 3, 5, 4][..])
        );
        let of =
            |own: usize| (&corners[own * CORNER_FLOATS..][..3], corners[own * CORNER_FLOATS + 20]);
        assert_eq!((of(0), of(1)), ((&[2.0, 1.0, 0.0][..], 2.0), (&[-2.0, 1.0, 0.0][..], 3.0)));
        assert_eq!((river.length(), corners[5 * CORNER_FLOATS + 15]), (10.0, 10.0));
        river.flags |= 8;
        let (corners, _) = river.mesh(2, flags);
        assert_eq!((corners[2], corners[20]), (10.0, 3.0));
    }
}
