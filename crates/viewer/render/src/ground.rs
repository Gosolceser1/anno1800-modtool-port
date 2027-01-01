//! The ground grid: the floor that a model stands on, a cell as large as a tile of the game. The
//! twin of app/ground_grid.py; shaders/ground.glsl draws it as a part of what is behind the model.
//!
//! The tiles begin where the plot of the building does, the BuildBlockers of its .ifo: in both
//! games a tile is one unit, and a plot of an odd size begins at a half. Without a plot they begin
//! at the origin of the model.
//!
//! The looks are this program's own, but for `Look::Game` and `Look::Slanted`: those lines are drawn by build_grid.rs, and
//! here is only what the games do not show, the plot and the shade at the foot of the model.
use crate::matrix::Matrix;
use crate::scene::{Settings, Value};

/// How far lines stand out from the background, in steps of lightness (CIE L*: black is 0, white is
/// 100): the same number looks the same on a dark and on a light one.
struct Steps {
    tile: f64,
    /// Each fifth of them.
    fifth: f64,
    /// The corners of the plot.
    plot: f64,
    /// The ground that the building works on.
    area: f64,
}

/// How much darker the ground is at the foot of the model.
const SHADE: f64 = 14.0;
/// What the lines are mixed with, on a dark background and on a light one.
const LINES: [[f64; 3]; 2] = [[1.0; 3], [0.0, 0.02, 0.06]];
const HALF_LIGHT: f64 = 50.0;
/// The shares of red, green and blue in how light a colour looks.
const SHARES: [f64; 3] = [0.2126, 0.7152, 0.0722];
/// The lines end at so many radii of the model, times as far as the plot, or tiles: the most of
/// them.
const REACH: f64 = 2.8;
const PAST_PLOT: f64 = 1.5;
const LEAST_REACH: f64 = 3.0;
/// What is left of their strength when the ground is seen from below, and while the model is taken
/// apart.
const FROM_BELOW: f64 = 0.3;
const APART: f64 = 0.65;
/// Flatter than this the ground is seen from its side.
const SIDEWAYS: f64 = 1e-9;
/// The most corners that the shader takes; the plots of the games have up to 43.
const MOST_CORNERS: usize = 64;

pub type Outline = Vec<[f64; 2]>;

/// The most tiles along one side of a work area that the shader takes: Anno 1800 lays them up to
/// 30 to each side of the middle, and there is an empty row around.
const MOST_TILES: usize = 64;
/// Four bits for each tile, a quarter of it each.
const IN_ONE: usize = 8;

/// The ground that a building works on (`anno_files::work_area`), for the shader.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Area {
    /// Where its lowest tile begins, x and z.
    low: [f64; 2],
    /// How many there are along x and z; 0: no area.
    size: [usize; 2],
    /// Tile by tile, x first.
    bits: Vec<i32>,
}

impl Area {
    /// That of the *tiles*: the middle of each, and its quarters at +x, +z, -x and -z. An empty one
    /// if they are too many for the shader.
    pub fn of(tiles: &[([f64; 2], [bool; 4])]) -> Self {
        let end = |axis: usize, pick: fn(f64, f64) -> f64| {
            tiles.iter().map(|own| own.0[axis]).reduce(pick).unwrap_or(0.0)
        };
        let low = [0, 1].map(|axis| end(axis, f64::min) - 0.5);
        let size = [0, 1].map(|axis| (end(axis, f64::max) + 0.5 - low[axis]).round() as usize);
        if tiles.is_empty() || size.iter().any(|&own| own > MOST_TILES) {
            return Self::default();
        }
        let mut bits = vec![0; (size[0] * size[1]).div_ceil(IN_ONE)];
        for (middle, quarters) in tiles {
            let [x, z] = [0, 1].map(|axis| (middle[axis] - low[axis]) as usize);
            let at = z * size[0] + x;
            let own = (0..4).filter(|&own| quarters[own]).fold(0, |all, own| all | 1 << own);
            bits[at / IN_ONE] |= own << (4 * (at % IN_ONE));
        }
        Self { low, size, bits }
    }

    fn is_empty(&self) -> bool {
        self.bits.is_empty()
    }

    fn corners(&self) -> [[f64; 2]; 4] {
        let [x, z] = self.low;
        let [wide, deep] = self.size.map(|own| own as f64);
        [[x, z], [x + wide, z], [x, z + deep], [x + wide, z + deep]]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// The grid that the game lays while one builds, and in Anno 117 the slanted one.
    Game,
    Slanted,
    Quiet,
    Clear,
}

impl Look {
    /// Whether the lines are those of the game.
    pub fn is_of_game(self) -> bool {
        matches!(self, Self::Game | Self::Slanted)
    }

    fn steps(self) -> Steps {
        match self {
            // The shader draws nothing of the ground when a fifth line has no strength at all.
            Self::Game | Self::Slanted => Steps { tile: 0.0, fifth: 1e-4, plot: 20.0, area: 9.0 },
            Self::Quiet => Steps { tile: 6.0, fifth: 12.5, plot: 20.0, area: 9.0 },
            Self::Clear => Steps { tile: 11.0, fifth: 21.0, plot: 32.0, area: 14.0 },
        }
    }
}

/// How much ground of a region lies on the grid, in fifteenths, at places *step* tiles apart. No line is drawn there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cover {
    low: [f64; 2],
    step: f64,
    size: [usize; 2],
    shares: Vec<u8>,
}

impl Cover {
    pub fn is_empty(&self) -> bool {
        self.shares.is_empty()
    }

    /// Over that much *room* from *low* on. *of*: how much lies at a place, 0 to 1.
    pub fn of(low: [f64; 2], room: [f64; 2], of: impl Fn([f64; 2]) -> f64) -> Self {
        let side = MOST_TILES as f64 - 1.0;
        let step = (room[0].max(room[1]) / side).max(1.0);
        let size = room.map(|own| (own / step).ceil() as usize + 1);
        let place = |at: usize| [at % size[0], at / size[0]];
        let one = |at: usize| of([0, 1].map(|axis| low[axis] + place(at)[axis] as f64 * step));
        let shares = (0..size[0] * size[1])
            .map(|at| (one(at).clamp(0.0, 1.0) * 15.0).round() as u8)
            .collect();
        Self { low, step, size, shares }
    }

    /// The same where x runs the other way.
    pub fn mirrored(mut self) -> Self {
        if self.size[0] > 0 {
            self.shares.chunks_mut(self.size[0]).for_each(<[u8]>::reverse);
            self.low[0] = -(self.low[0] + (self.size[0] - 1) as f64 * self.step);
        }
        self
    }

    /// 0 to 1 at a place, as the shader has it (ground_covered).
    pub fn at(&self, place: [f64; 2]) -> f64 {
        if self.shares.is_empty() {
            return 0.0;
        }
        let own = [0, 1].map(|axis| (place[axis] - self.low[axis]) / self.step);
        let ([x, z], [right, up]) = (own.map(f64::floor), own.map(|own| own - own.floor()));
        let of = |x: f64, z: f64| {
            let is_in = x >= 0.0 && z >= 0.0 && x < self.size[0] as f64 && z < self.size[1] as f64;
            if is_in {
                f64::from(self.shares[z as usize * self.size[0] + x as usize]) / 15.0
            } else {
                0.0
            }
        };
        let along = |z: f64| of(x, z) * (1.0 - right) + of(x + 1.0, z) * right;
        along(z) * (1.0 - up) + along(z + 1.0) * up
    }

    /// Four bits each, eight in a number.
    fn packed(&self) -> Vec<i32> {
        let pack = |own: &[u8]| {
            own.iter().enumerate().fold(0_u32, |all, (at, one)| all | u32::from(*one) << (4 * at))
        };
        self.shares.chunks(8).map(|own| pack(own) as i32).collect()
    }
}

/// The ground under a model in one picture.
#[derive(Clone, Debug)]
pub struct Ground {
    pub look: Look,
    /// Of the model.
    pub middle: [f64; 3],
    pub radius: f64,
    /// The height of the ground.
    pub level: f64,
    /// `plot`.
    pub plot: Vec<Outline>,
    pub area: Area,
    /// Where the ground of a region lies on it: then no area is marked.
    pub cover: Cover,
    /// Whether the plot is marked.
    pub marked: bool,
    /// How far the model is taken apart, 0 to 1, and how much of it is there while its pieces fly
    /// in.
    pub opened: f64,
    pub there: f64,
    /// Of a line, in pixels.
    pub width: f64,
    /// Whether the axes of the model are shown, X red and Z green.
    pub axes: bool,
}

/// The ground as one camera sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Floor {
    /// `pixel_to_ground`.
    from_pixel: [[f64; 3]; 3],
    /// What the lines fade away from, and where they end, in tiles from there.
    middle: [f64; 2],
    reach: f64,
    width: f64,
    /// What the lines are mixed with, and how much of it.
    color: [f64; 3],
    tile: f64,
    fifth: f64,
    plot: f64,
    /// How much of the light is gone at the foot of the model.
    shade: f64,
    /// Where a tile begins.
    start: [f64; 2],
    outlines: Vec<Outline>,
    area: Area,
    marks_area: f64,
    cover: Cover,
    axes: bool,
}

/// The ground that a building takes, from the *outlines* of its BuildBlockers. Without any when
/// they have too many corners for the shader: the plot is not marked then.
pub fn plot(outlines: &[Outline]) -> Vec<Outline> {
    let own: Vec<Outline> =
        outlines.iter().map(|own| corners(own)).filter(|own| own.len() > 2).collect();
    if closed(&own).len() > MOST_CORNERS { Vec::new() } else { own }
}

/// The *points* without those given twice in a row or lying on a straight side.
fn corners(points: &[[f64; 2]]) -> Outline {
    let after = |own: &[[f64; 2]], at: usize| own[(at + 1) % own.len()];
    let own: Outline = (0..points.len())
        .filter(|&at| points[at] != after(points, at))
        .map(|at| points[at])
        .collect();
    let is_corner = |&at: &usize| {
        let ([ax, az], [x, z], [bx, bz]) =
            (own[(at + own.len() - 1) % own.len()], own[at], after(&own, at));
        ((x - ax) * (bz - az) - (z - az) * (bx - ax)).abs() > 1e-6
    };
    (0..own.len()).filter(is_corner).map(|at| own[at]).collect()
}

/// The corners of all *outlines* as x, z and 1 where an outline begins, each ending where it began;
/// one more beginning ends the list.
fn closed(outlines: &[Outline]) -> Vec<[f64; 3]> {
    let mut found = Vec::new();
    for outline in outlines {
        let begins = found.len();
        found.extend(outline.iter().chain(outline.first()).map(|&[x, z]| [x, z, 0.0]));
        if let Some(first) = found.get_mut(begins) {
            first[2] = 1.0;
        }
    }
    if !found.is_empty() {
        found.push([0.0, 0.0, 1.0]);
    }
    found
}

/// How light a *grey* of the screen (0 to 1) looks: CIE L*, 0 to 100.
fn lightness(grey: f64) -> f64 {
    let light = if grey <= 0.04045 { grey / 12.92 } else { ((grey + 0.055) / 1.055).powf(2.4) };
    if light <= 0.008856 { 903.3 * light } else { 116.0 * light.powf(1.0 / 3.0) - 16.0 }
}

/// The grey of the screen that looks as light as *steps*.
fn grey_of(steps: f64) -> f64 {
    let light = if steps <= 8.0 { steps / 903.3 } else { ((steps + 16.0) / 116.0).powi(3) };
    if light <= 0.0031308 { 12.92 * light } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 }
}

/// How much of the grey *other* has to be mixed into *grey* for it to look so many *steps* lighter,
/// or darker when *other* is that.
fn share(grey: f64, other: f64, steps: f64) -> f64 {
    let wanted = lightness(grey) + steps.copysign(other - grey);
    ((grey_of(wanted.clamp(0.0, 100.0)) - grey) / (other - grey)).min(1.0)
}

/// The share of the light of *grey* that is gone at the foot of the model.
fn shade(grey: f64) -> f64 {
    let steps = lightness(grey);
    if grey > 0.0 { 1.0 - grey_of(steps - SHADE.min(steps / 2.0)) / grey } else { 0.0 }
}

/// Whether a camera looks down on the ground.
fn from_above(projection: &Matrix, view: &Matrix, level: f64) -> bool {
    if projection[11] == 0.0 {
        return view[6] > 0.0; // a parallel view: the way it looks
    }
    -(view[4] * view[12] + view[5] * view[13] + view[6] * view[14]) > level
}

/// Three rows that give X, Z and W for the (x, y, 1) of a pixel, counted from the lower left corner
/// of a picture of *size*: it shows the ground at X / W, Z / W where W is above 0. None when the
/// ground, at the height *level*, is seen from its side.
fn pixel_to_ground(
    projection: &Matrix,
    view: &Matrix,
    size: [i32; 2],
    level: f64,
) -> Option<[[f64; 3]; 3]> {
    // What the matrices do to a point (X, Z, 1) of the ground; backwards it is the answer.
    let [[a, b, c], [d, e, f], [g, h, i]] = [0, 1, 3].map(|row| {
        let of = |column: usize| {
            (0..4).map(|k| projection[row + 4 * k] * view[k + 4 * column]).sum::<f64>()
        };
        [of(0), of(2), of(1) * level + of(3)]
    });
    let first = [e * i - f * h, f * g - d * i, d * h - e * g];
    let whole = a * first[0] + b * first[1] + c * first[2];
    let length = |x: f64, y: f64, z: f64| x.hypot(y).hypot(z);
    if whole.abs() <= SIDEWAYS * length(a, b, c) * length(d, e, f) * length(g, h, i) {
        return None;
    }
    let [width, height] = size.map(f64::from);
    let rows = [
        (first[0], c * h - b * i, b * f - c * e),
        (first[1], a * i - c * g, c * d - a * f),
        (first[2], b * g - a * h, a * e - b * d),
    ];
    Some(rows.map(|(x, y, one)| {
        [x * 2.0 / width / whole, y * 2.0 / height / whole, (one - x - y) / whole]
    }))
}

impl Ground {
    /// What a camera sees of it in a picture of *size* pixels on *background*; None when it looks
    /// at the ground from its side.
    pub fn floor(
        &self,
        background: [f32; 3],
        projection: &Matrix,
        view: &Matrix,
        size: [i32; 2],
    ) -> Option<Floor> {
        let from_pixel = pixel_to_ground(projection, view, size, self.level)?;
        let grey_in =
            |color: [f64; 3]| color.iter().zip(SHARES).map(|(one, share)| one * share).sum::<f64>();
        let grey = grey_in(background.map(f64::from));
        let color = LINES[usize::from(lightness(grey) >= HALF_LIGHT)];
        let mixed = |steps: f64| share(grey, grey_in(color), steps);
        let seen = if from_above(projection, view, self.level) { 1.0 } else { FROM_BELOW };
        let lines = seen * (1.0 + (APART - 1.0) * self.opened);
        let is_marked = self.marked && !self.plot.is_empty();
        let marks = if is_marked { seen * (1.0 - self.opened) } else { 0.0 };
        let steps = self.look.steps();
        let corners = || self.plot.iter().flatten();
        let middle = [self.middle[0], self.middle[2]];
        let away = |own: &[f64; 2]| PAST_PLOT * (own[0] - middle[0]).hypot(own[1] - middle[1]);
        let low = |axis: usize| corners().map(|own| own[axis]).reduce(f64::min).unwrap_or(0.0);
        let area = if self.area.is_empty() { Vec::new() } else { self.area.corners().to_vec() };
        let area = area.iter().map(away);
        Some(Floor {
            from_pixel,
            middle,
            reach: corners()
                .map(away)
                .chain(area)
                .fold(LEAST_REACH.max(REACH * self.radius), f64::max),
            width: self.width,
            color,
            tile: mixed(steps.tile) * lines,
            fifth: mixed(steps.fifth) * lines,
            plot: mixed(steps.plot) * marks,
            shade: shade(grey) * marks * self.there,
            start: [low(0), low(1)],
            outlines: if marks > 0.0 { self.plot.clone() } else { Vec::new() },
            marks_area: mixed(steps.area) * seen * (1.0 - self.opened) * self.there,
            area: self.area.clone(),
            cover: self.cover.clone(),
            axes: self.axes,
        })
    }
}

impl Floor {
    /// Without a grid: only where the ground of a region lies.
    pub fn bare(self) -> Self {
        let none = 0.0;
        Self {
            tile: none,
            fifth: none,
            plot: none,
            shade: none,
            marks_area: none,
            outlines: Vec::new(),
            axes: false,
            ..self
        }
    }
}

/// What ground.glsl is told of the *floor*; None: no grid.
pub fn settings(floor: Option<&Floor>) -> Settings {
    let floats =
        |parts: u8, own: &[f64]| Value::Floats(parts, own.iter().map(|&one| one as f32).collect());
    let mut found = Vec::new();
    let mut tell = |name: &str, value: Value| found.push((format!("u_ground_{name}"), value));
    let Some(own) = floor else {
        tell("look", floats(4, &[0.0; 4]));
        tell("cover", floats(3, &[0.0; 3]));
        return found;
    };
    let ([red, green, blue], [x, z]) = (own.color, own.middle);
    // The shader has it column by column.
    let turned: Vec<f64> =
        (0..3).flat_map(|column| own.from_pixel.map(|row| row[column])).collect();
    tell("from", Value::Matrices3(turned.iter().map(|&one| one as f32).collect()));
    tell("middle", floats(3, &[x, z, own.reach]));
    tell("look", floats(4, &[own.tile, own.fifth, own.plot, own.shade]));
    tell("color", floats(4, &[red, green, blue, own.width]));
    tell("start", floats(2, &own.start));
    tell("axes", floats(1, &[f64::from(u8::from(own.axes))]));
    let covered = !own.cover.shares.is_empty();
    let cover = [own.cover.low[0], own.cover.low[1], own.cover.step];
    tell("cover", floats(3, &if covered { cover } else { [0.0; 3] }));
    if covered {
        tell("area_tiles", Value::Ints(1, own.cover.packed()));
        tell("cover_size", Value::Ints(2, own.cover.size.map(|own| own as i32).to_vec()));
    }
    let area =
        if own.marks_area > 0.0 && !covered { own.area.size.map(|own| own as i32) } else { [0; 2] };
    tell("area_size", Value::Ints(2, area.to_vec()));
    if area[0] > 0 {
        tell("area", floats(3, &[own.area.low[0], own.area.low[1], own.marks_area]));
        tell("area_tiles", Value::Ints(1, own.area.bits.clone()));
    }
    let corners = closed(&own.outlines);
    tell("corner_count", Value::Ints(1, vec![corners.len() as i32]));
    if !corners.is_empty() {
        let end = |axis: usize, pick: fn(f64, f64) -> f64| {
            own.outlines.iter().flatten().map(|own| own[axis]).reduce(pick).unwrap_or(0.0)
        };
        tell(
            "box",
            floats(4, &[end(0, f64::min), end(1, f64::min), end(0, f64::max), end(1, f64::max)]),
        );
        tell("corners", floats(3, corners.as_flattened()));
    }
    found
}

/// Put the text of the ground into a shader that shows what is behind the model.
pub fn into(shader: &str) -> String {
    shader.replace("@GROUND@", include_str!("../shaders/ground.glsl"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plot_has_only_its_real_corners() {
        let own = [[0.0, 0.0], [1.0, 0.0], [1.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        assert_eq!(plot(&[own.to_vec()]), [vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]]);
        assert!(plot(&[vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]], Vec::new()]).is_empty());
        let teeth = (0..70).map(|at| [f64::from(at), f64::from(at % 2)]).collect();
        assert!(plot(&[teeth]).is_empty());
    }

    #[test]
    fn a_cover_is_told_in_between_and_mirrored() {
        let own = Cover::of(
            [-3.0, 1.0],
            [4.0, 2.0],
            |[x, z]| if x == -2.0 && z == 2.0 { 1.0 } else { 0.0 },
        );
        assert_eq!((own.size, own.step), ([5, 3], 1.0));
        assert_eq!(
            [own.at([-2.0, 2.0]), own.at([-2.5, 2.0]), own.at([-1.0, 2.0]), own.at([9.0, 2.0])],
            [1.0, 0.5, 0.0, 0.0]
        );
        assert_eq!(own.packed(), [15 << 24, 0]);
        let other = own.mirrored();
        assert_eq!([other.at([2.0, 2.0]), other.at([-2.0, 2.0])], [1.0, 0.0]);
        assert_eq!(Cover::default().at([0.0; 2]), 0.0);
        // A wide one has its places further apart: the shader has room for so many.
        let wide = Cover::of([0.0; 2], [128.0; 2], |_| 1.0);
        assert!(wide.size.iter().all(|own| *own <= MOST_TILES) && wide.at([100.0, 100.0]) == 1.0);
    }

    #[test]
    fn an_outline_ends_where_it_began() {
        let own = [vec![[1.0, 2.0], [3.0, 4.0], [5.0, 7.0]]];
        let found =
            [[1.0, 2.0, 1.0], [3.0, 4.0, 0.0], [5.0, 7.0, 0.0], [1.0, 2.0, 0.0], [0.0, 0.0, 1.0]];
        assert_eq!(closed(&own), found);
        assert!(closed(&[]).is_empty());
    }

    #[test]
    fn a_grey_and_how_light_it_looks_are_each_others_way_back() {
        for step in 0..=20 {
            let grey = f64::from(step) / 20.0;
            assert!((grey_of(lightness(grey)) - grey).abs() < 1e-4, "{grey}");
        }
    }

    #[test]
    fn an_area_has_the_bits_of_its_quarters() {
        let all = [([0.5, 0.5], [true; 4]), ([-0.5, 0.5], [true, false, false, true])];
        let own = Area::of(&all);
        assert_eq!((own.low, own.size), ([-1.0, 0.0], [2, 1]));
        assert_eq!(own.bits, [0b1111_1001]);
        assert!(Area::of(&[]).is_empty());
        assert!(Area::of(&[([0.5, 0.5], [true; 4]), ([99.5, 0.5], [true; 4])]).is_empty());
    }

    #[test]
    fn the_shader_takes_as_many_corners() {
        let most = MOST_TILES * MOST_TILES / IN_ONE;
        assert!(into("@GROUND@").contains(&format!("u_ground_area_tiles[{most}]")));
        assert!(into("@GROUND@").contains(&format!("u_ground_corners[{MOST_CORNERS}]")));
    }
}
