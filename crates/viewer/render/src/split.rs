//! How the games cut the sun's shadow map over the view: the twin of app/shadow_partitions.py,
//! its two games and app/shadow_glide.py. All numbers come from the caller, who reads them from
//! the game; what the picture shows is measured on the card, which is not here.
use anno_files::shadow_parts::{self, GlideRules, Last, PartRules};

use crate::matrix::{Matrix, Point, dot};

/// Room for parts in the shaders (SHADOW_MAP_CASCADE_COUNT); a game with another number is
/// not for them.
pub const PARTS: usize = 4;
/// cBlueNoiseTex has 8 bits: parts mix in so many steps.
const NOISE_STEPS: f64 = 255.0;

/// What only one of the games does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Own {
    /// With so many parts, this one is made shorter by the factor.
    Anno1800 { count: usize, part: usize, factor: f64 },
    /// The last part holds all from *start* to the reach of the shadows, for the fog. The others
    /// end within *share* of that. Lines that fall less than *sky_fall* count as sky.
    /// Not so with a low level of Shadow (`Last`).
    Anno117 { share: f64, start: f64, sky_fall: f64, last: Last },
}

/// The numbers of a game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Split {
    pub map_size: i32,
    pub most: usize,
    pub step: f64,
    pub one: f64,
    pub look_range: f64,
    pub look_power: f64,
    pub half: f64,
    /// No shadow of the sun beyond this distance.
    pub farthest: f64,
    /// A part reaches this much into the next, if parts are mixed there.
    pub overlap: f64,
    pub is_mixed: bool,
    pub unused: f64,
    pub nearest: f64,
    pub empty_depth: f64,
    pub plane_limit: f64,
    /// Depth added on both sides of a box.
    pub margin: f64,
    /// Across and down, of the map that says where a shadow can be seen (`shadow_cells`).
    pub cells: Option<u32>,
    pub own: Own,
}

impl Split {
    /// None: the shaders here have no room for so many parts.
    pub fn of(own: &PartRules) -> Option<Self> {
        (own.parts == PARTS && own.most <= PARTS).then_some(Self {
            map_size: own.map_size as i32,
            most: own.most,
            step: own.step,
            one: own.one,
            look_range: own.look_range,
            look_power: own.look_power,
            half: own.half,
            farthest: own.farthest,
            overlap: own.overlap,
            is_mixed: own.is_mixed,
            unused: own.unused,
            nearest: own.nearest,
            empty_depth: own.empty_depth,
            plane_limit: own.plane_limit,
            margin: own.margin,
            cells: own.cells,
            own: match own.own {
                shadow_parts::Own::Anno1800 { count, part, factor } => {
                    Own::Anno1800 { count, part, factor }
                }
                shadow_parts::Own::Anno117 { share, start, sky_fall, last } => {
                    Own::Anno117 { share, start, sky_fall, last }
                }
            },
        })
    }

    /// The parts of a view. How far its middle and the top edge of the picture look upwards.
    pub fn count(&self, middle: f64, top: f64) -> usize {
        let ahead = (middle.max(top) + self.one) / self.look_range;
        let ahead = ahead.max(0.0).min(self.one).powf(self.look_power);
        let wanted = (ahead / self.step).ceil() as usize;
        // Anno 117 has one more for the part that holds all.
        let more = self.is_last_whole() && wanted >= 2;
        (wanted + usize::from(more)).max(1).min(self.most)
    }

    /// The last part holds all of the view.
    pub fn is_last_whole(&self) -> bool {
        matches!(self.own, Own::Anno117 { last: Last { is_whole: true, .. }, .. })
    }

    /// Whether things throw their shadow into that *part* of so many.
    pub fn is_drawn(&self, part: usize, count: usize) -> bool {
        let takes = !matches!(self.own, Own::Anno117 { last: Last { takes_all: false, .. }, .. });
        takes || !self.is_last_whole() || part == 0 || part + 1 < count
    }

    /// Where each part ends, when the picture shows what is between *nearest* and *farthest*.
    pub fn ends(&self, count: usize, nearest: f64, farthest: f64) -> [f64; PARTS] {
        let (nearest, farthest) = (nearest.max(self.nearest), farthest.min(self.farthest));
        let at = |farthest: f64, part: usize, of: usize| {
            nearest * (farthest / nearest).powf((part + 1) as f64 / of as f64)
        };
        std::array::from_fn(|part| match self.own {
            _ if part >= count => self.unused,
            Own::Anno1800 { count: with, part: short, factor } => {
                let shorter = count == with && part == short;
                at(farthest, part, count) * if shorter { factor } else { 1.0 }
            }
            Own::Anno117 { .. } if !self.is_last_whole() => at(farthest, part, count),
            Own::Anno117 { .. } if part + 1 == count => self.farthest,
            Own::Anno117 { share, .. } => at(farthest.min(share * self.farthest), part, count - 1),
        })
    }

    /// The same for the shader that works them out (sun_ends.frag).
    pub fn wanted(&self, count: usize) -> Wanted {
        let mut own = Wanted {
            within: [self.nearest, self.farthest],
            power: [0.0; PARTS],
            factor: [self.one; PARTS],
            fixed: [self.unused; PARTS],
        };
        let shared = match self.own {
            Own::Anno1800 { count: with, part, factor } => {
                if count == with {
                    own.factor[part] = factor;
                }
                count
            }
            Own::Anno117 { .. } if !self.is_last_whole() => count,
            Own::Anno117 { share, .. } => {
                own.within[1] = self.farthest.min(share * self.farthest);
                own.fixed[count - 1] = self.farthest;
                count - 1
            }
        };
        for (part, power) in own.power.iter_mut().enumerate().take(shared) {
            *power = (part + 1) as f64 / shared as f64;
        }
        own
    }

    /// An end that is off by more than this share of it is seen: more than one step of the noise
    /// that mixes two parts.
    pub fn seen(&self) -> f64 {
        (self.overlap - 1.0) / NOISE_STEPS
    }

    /// So much further than its end a part has to hold what is seen.
    pub fn reach(&self) -> f64 {
        if self.is_mixed { self.overlap } else { 1.0 }
    }

    /// From this part on they take over at once, without the overlap.
    pub fn mixed(&self, count: usize) -> usize {
        match self.own {
            _ if !self.is_mixed => 0,
            Own::Anno1800 { .. } => PARTS + 1, // all, and what lies beyond the last
            Own::Anno117 { .. } => count - 1,
        }
    }

    /// Nothing was drawn where the depth, 0 at *near* and 1 at *far*, is at least this.
    pub fn nothing_at(&self, near: f64, far: f64) -> f64 {
        if matches!(self.own, Own::Anno1800 { .. }) {
            return self.empty_depth;
        }
        // The game's depth is near / distance: 1 at the camera, 0 without end.
        let limit = near / self.empty_depth;
        if limit < far { far * (limit - near) / (limit * (far - near)) } else { 1.0 }
    }

    /// Left, top, width and height of each part in the map, in 0 to 1.
    pub fn pieces(&self, count: usize) -> Vec<[f64; 4]> {
        let (half, one) = (self.half, self.one);
        match count {
            1 => vec![[0.0, 0.0, one, one]],
            2 => vec![[0.0, 0.0, one, half], [0.0, half, one, half]],
            3 => vec![[0.0, 0.0, one, half], [0.0, half, half, half], [half; 4]],
            _ => (0..count)
                .map(|at| [(at & 1) as f64 * half, (at >> 1 & 1) as f64 * half, half, half])
                .collect(),
        }
    }

    /// Points of the world that the last part holds besides what is seen: in Anno 117 the
    /// corners of the view where that part begins.
    pub fn corners(&self, projection: &Matrix, to_world: &Matrix) -> Vec<Point> {
        let Own::Anno117 { start, last: Last { is_whole: true, .. }, .. } = self.own else {
            return Vec::new();
        };
        [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
            .map(|[x, y]: [f64; 2]| {
                let seen = [
                    start * (x + projection[8]) / projection[0],
                    start * (y + projection[9]) / projection[5],
                    -start,
                ];
                let row = |axis: usize| [to_world[axis], to_world[4 + axis], to_world[8 + axis]];
                std::array::from_fn(|axis| dot(row(axis), seen) + to_world[12 + axis])
            })
            .into()
    }

    /// The box around what a part shows, in the view of the light; None: it shows nothing.
    pub fn around(&self, low: Point, high: Point) -> Option<PartBox> {
        let (low, high) = (low.map(f64::floor), high.map(f64::ceil));
        (high[0] > low[0] && high[1] > low[1] && high[2] >= low[2]).then(|| PartBox {
            across: [low[0], high[0]],
            up: [low[1], high[1]],
            depth: [low[2] - self.margin, high[2] + self.margin],
        })
    }
}

/// near * (far / near) ^ power * factor, with both distances *within* these; power 0: *fixed*.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    pub within: [f64; 2],
    pub power: [f64; PARTS],
    pub factor: [f64; PARTS],
    pub fixed: [f64; PARTS],
}

/// The bounds of a part in the view of the light: its depth is along the light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartBox {
    pub across: [f64; 2],
    pub up: [f64; 2],
    pub depth: [f64; 2],
}

impl PartBox {
    /// Into the map as the games lay it out: its first row is the top one.
    pub fn projection(&self) -> Matrix {
        let size = |[from, to]: [f64; 2]| to - from;
        let sum = |[from, to]: [f64; 2]| to + from;
        let mut own = [0.0; 16];
        own[0] = 2.0 / size(self.across);
        own[5] = -2.0 / size(self.up);
        own[10] = -2.0 / size(self.depth); // a view looks along -z
        own[12] = -sum(self.across) / size(self.across);
        own[13] = sum(self.up) / size(self.up);
        own[14] = -sum(self.depth) / size(self.depth);
        own[15] = 1.0;
        own
    }
}

/// Which way is up in the view of a light that goes along *way*.
pub fn light_up(way: Point) -> Point {
    if way[0] != 0.0 || way[2] != 0.0 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }
}

/// How much of the ends of the last picture stays (cLastFrameBlend): less, the further the
/// camera moved or turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    /// To move so far in a picture is a jump: nothing stays.
    pub jump: f64,
    pub jump_slope: f64,
    /// The cosine of a turn that is a jump.
    pub turn: f64,
    pub turn_range: f64,
    pub most: f64,
}

impl Glide {
    pub fn of(own: &GlideRules) -> Self {
        let &GlideRules { jump, jump_slope, turn, turn_range, most } = own;
        Self { jump, jump_slope, turn, turn_range, most }
    }

    pub(crate) fn share(&self, moved: f64, turned: f64) -> f64 {
        let within = |own: f64| own.clamp(0.0, 1.0);
        within((moved - self.jump) * self.jump_slope)
            * within((within(turned) - self.turn) / self.turn_range)
            * self.most
    }
}

#[derive(Clone, Copy)]
struct Before {
    count: usize,
    ends: [f64; PARTS],
    eye: Point,
    ahead: Point,
}

/// The ends of the parts of one view, from picture to picture.
pub struct Ends {
    /// None: they follow the view at once.
    glide: Option<Glide>,
    overlap: f64,
    /// The next picture of the same view differs.
    pub moving: bool,
    last: Option<Before>,
}

impl Ends {
    pub fn new(glide: Option<Glide>, overlap: f64) -> Self {
        Self { glide, overlap, moving: false, last: None }
    }

    /// What comes next is another scene.
    pub fn forget(&mut self) {
        (self.last, self.moving) = (None, false);
    }

    /// The ends to draw with, when the picture asks for *wanted*.
    pub fn next(
        &mut self,
        count: usize,
        wanted: [f64; PARTS],
        eye: Point,
        ahead: Point,
    ) -> [f64; PARTS] {
        let mut ends = wanted;
        if let (Some(glide), Some(last)) = (self.glide, self.last.filter(|own| own.count == count))
        {
            let way: Point = std::array::from_fn(|axis| eye[axis] - last.eye[axis]);
            let share = glide.share(dot(way, way).sqrt(), dot(ahead, last.ahead));
            // Not the last part: its end is where the shadows stop.
            for part in 0..count.saturating_sub(1) {
                ends[part] += (last.ends[part] - ends[part]) * share;
            }
        }
        // Seen is a way left of more than one step of the noise that mixes two parts.
        self.moving = ends
            .iter()
            .zip(&wanted)
            .any(|(end, goal)| (end - goal).abs() * NOISE_STEPS > goal * (self.overlap - 1.0));
        if !self.moving {
            ends = wanted;
        }
        self.last = Some(Before { count, ends, eye, ahead });
        ends
    }
}
