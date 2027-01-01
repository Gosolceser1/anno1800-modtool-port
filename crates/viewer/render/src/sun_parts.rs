//! The map of the sun's shadow cut over the view, as the games draw it: what the picture shows is
//! measured (`measure`), cut into parts (`split`), and each part has a piece of one map. The twin
//! of app/gl_shadow_partitions.py and gl_viewer._update_sun_parts.
use anno_files::game::Game;
use anno_files::shadow_parts;

use crate::gl::*;
use crate::matrix::{Matrix, Point, back, look_along, moved, times, unit};
use crate::measure::{Bounds, Measure, View};
use crate::scene::{Settings, Value};
use crate::shadow_cells::Seen;
use crate::split::{Glide, Own, PARTS, Split, light_up};
use crate::sun::{Shining, asked};
use crate::sun_fit::{self, Fit};
use crate::sun_sort::Asked;
use crate::targets::{DepthTarget, Target, beside};

const NOISE_ROWS: usize = 64; // of u_sun_noise, 16 texels each

/// cBlueNoiseTex: how the pixels where two parts overlap take one or the other.
#[derive(Clone, Debug, PartialEq)]
pub struct Noise {
    size: [i32; 2],
    words: Vec<u32>,
}

impl Noise {
    /// Of one byte a texel, the top row first; None: the shader has no room for it.
    pub fn new(size: [i32; 2], texels: &[u8]) -> Option<Self> {
        let count = usize::try_from(size[0]).ok()? * usize::try_from(size[1]).ok()?;
        if count == 0 || count != texels.len() || count > NOISE_ROWS * 16 {
            return None;
        }
        let mut words: Vec<u32> = texels
            .chunks(4)
            .map(|own| own.iter().rev().fold(0, |word, &texel| word << 8 | u32::from(texel)))
            .collect();
        words.resize(NOISE_ROWS * 4, 0);
        Some(Self { size, words })
    }
}

/// How a game cuts the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub split: Split,
    /// None: the parts follow the view at once.
    pub glide: Option<Glide>,
    pub noise: Noise,
    /// `shadow_parts::rise`; None: every part draws all casters.
    pub rise: Option<[f64; 2]>,
}

impl Cut {
    /// As *game* has it. Err: what was not found; then only `Renderer::cast` is there.
    pub fn read(game: &Game) -> Result<Self, Vec<String>> {
        let (rules, glide) = shadow_parts::read(game)?;
        let noise = shadow_parts::noise(game).map_err(|error| vec![error])?;
        let split = Split::of(&rules).ok_or(vec!["a number of parts that fits".to_owned()])?;
        let noise = Noise::new(noise.size, &noise.texels)
            .ok_or(vec!["a noise picture that fits".to_owned()])?;
        Ok(Self { split, glide: Some(Glide::of(&glide)), noise, rise: shadow_parts::rise(game) })
    }
}

/// The camera, and the size of its picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub projection: Matrix,
    pub view: Matrix,
    pub size: [i32; 2],
}

/// The depth of the solid parts of this picture, drawn already.
#[derive(Clone, Copy)]
pub struct Laid<'a> {
    pub of: &'a Target,
    /// The way into the picture that it was drawn with: that of the camera, or shifted.
    pub projection: Matrix,
}

/// What is drawn for the map.
pub enum Draws<'a> {
    /// The depth of the picture by this way into it: the solid parts, or with true those that
    /// something shines through.
    Seen(&'a Matrix, bool),
    /// Before the parts: which casters go into which of them.
    Sorts(&'a Asked),
    /// The depth that the sun sees in that part of the map, and the way that the light goes.
    Cast(usize, Point),
}

/// What the map was drawn for last.
#[derive(Clone, Copy, PartialEq)]
struct Known {
    camera: Camera,
    sun: Point,
    of: u64,
}

/// The depth from which on nothing was drawn.
fn nothing_at(split: &Split, projection: &Matrix) -> f64 {
    let near = projection[14] / (projection[10] - 1.0);
    let far = projection[14] / (projection[10] + 1.0);
    split.nothing_at(near, far)
}

pub struct SunParts {
    cut: Cut,
    measure: Measure,
    map: DepthTarget,
    fit: Fit,
    /// Behind the block SunFound; it belongs to the renderer.
    buffer: u32,
    known: Option<Known>,
    /// What the scene shader has to know of it; empty: there is no map.
    pub settings: Settings,
    /// Also ask the map of cells (`shadow_cells`).
    pub marks_cells: bool,
}

impl SunParts {
    pub fn new(gl: &Gl, cut: Cut, buffer: u32) -> Result<Self, String> {
        let zero_is_nothing = matches!(cut.split.own, Own::Anno1800 { .. });
        Ok(Self {
            measure: Measure::new(gl, zero_is_nothing)?,
            map: DepthTarget::default(),
            fit: Fit::new(gl)?,
            buffer,
            known: None,
            settings: Settings::new(),
            marks_cells: false,
            cut,
        })
    }

    pub fn cut(&self) -> &Cut {
        &self.cut
    }

    /// The next picture of the same view differs: the parts still glide.
    pub fn moving(&self) -> bool {
        !self.fit.has_arrived()
    }

    pub fn texture(&self) -> u32 {
        self.map.texture
    }

    /// Another model: nothing glides from the last one.
    pub fn another(&mut self) {
        self.fit.another();
        self.known = None;
    }

    /// Fit the parts to what *camera* sees and draw them, where that is not done already. *of*
    /// counts the changes of the model, *see_through*: it has parts that something shines
    /// through. False: the camera is one without a middle point, which the games do not have.
    pub fn update(
        &mut self,
        gl: &Gl,
        own: &Shining,
        camera: &Camera,
        of: u64,
        (see_through, laid): (bool, Option<Laid>),
        mut draw: impl FnMut(Draws),
    ) -> Result<bool, String> {
        self.settings.clear();
        if camera.projection[15] != 0.0 {
            return Ok(false);
        }
        let way = unit(own.sun).map(|at| -at);
        let light = look_along(way, light_up(way));
        let known = Known { camera: *camera, sun: own.sun, of };
        let is_same = self.known == Some(known);
        if !is_same {
            self.fit.moved(gl);
        }
        sun_fit::bind(gl, self.buffer);
        let count = self.count(camera)?;
        if !is_same || !self.fit.arrived(gl) {
            self.known = None;
            let bias = own.rules.bias;
            // The game measures with the shifted camera too (CAMERA_JITTERED).
            let projection = laid.map_or(camera.projection, |own| own.projection);
            let camera = &Camera { projection, ..*camera };
            beside(gl, || {
                self.fit(
                    gl,
                    camera,
                    (&light, [bias[0], bias[1]]),
                    (count, see_through, laid),
                    &mut draw,
                )?;
                if is_same {
                    self.fit.ask(gl);
                }
                if let Some(rise) = self.cut.rise {
                    let view = &camera.view;
                    let seen = self.seen(camera, count, see_through)?;
                    draw(Draws::Sorts(&Asked {
                        seen,
                        parts: count,
                        ahead: [-view[2], -view[6], -view[10], -view[14]],
                        way,
                        overlap: self.cut.split.overlap,
                        rise,
                        last_holds_all: self.cut.split.is_last_whole(),
                    }));
                }
                self.draw(gl, count, |part| draw(Draws::Cast(part, way)))
            })?;
            self.known = Some(known);
        }
        self.settings = asked(own);
        self.settings.extend(self.told(count, camera, &light));
        Ok(true)
    }

    /// What the picture shows, for the cells of Anno 117; `fit` has just drawn it.
    fn seen(
        &self,
        camera: &Camera,
        count: usize,
        see_through: bool,
    ) -> Result<Option<Seen>, String> {
        let split = &self.cut.split;
        let Some(cells) = split.cells.filter(|_| self.marks_cells) else { return Ok(None) };
        let Camera { projection, view, size } = camera;
        Ok(Some(Seen {
            cells,
            depths: self.measure.pictures(see_through),
            size: *size,
            to_view: back(projection).ok_or("a projection without a way back")?,
            to_world: back(view).ok_or("a view without a way back")?,
            empty: nothing_at(split, projection),
            plane_limit: split.plane_limit,
            pieces: split.pieces(count),
        }))
    }

    /// How many parts the view has.
    fn count(&self, camera: &Camera) -> Result<usize, String> {
        let Camera { projection, view, .. } = camera;
        let eye = eye(view)?;
        Ok(self.cut.split.count(-view[6], top_edge(&times(projection, view), eye)?))
    }

    /// Measure the view and put a box around each part, all on the card.
    fn fit(
        &mut self,
        gl: &Gl,
        camera: &Camera,
        (light, bias): (&Matrix, [f64; 2]),
        (count, see_through, laid): (usize, bool, Option<Laid>),
        draw: &mut impl FnMut(Draws),
    ) -> Result<(), String> {
        let Camera { projection, view, size } = camera;
        let split = &self.cut.split;
        let into = times(projection, view);
        let to_world = back(view).ok_or("a view without a way back")?;
        let shown = View {
            projection,
            view,
            size: *size,
            empty: nothing_at(split, projection),
            see_through,
        };
        self.measure.depths(gl, &shown, laid.map(|own| own.of), |through| {
            draw(Draws::Seen(&into, through))
        })?;
        let distances = self.measure.distances(gl, &shown)?;
        let seen = sun_fit::View {
            count,
            eye: eye(view)?,
            ahead: [-view[2], -view[6], -view[10]],
            glide: self.cut.glide.as_ref(),
        };
        let ends = self.fit.ends(gl, split, &seen, distances);
        let (volume, sky_from) = match split.own {
            Own::Anno1800 { .. } => (None, 0.0),
            Own::Anno117 { .. } if !split.is_last_whole() => (None, 0.0),
            Own::Anno117 { sky_fall, .. } => (Some(count - 1), -sky_fall),
        };
        let bounds = Bounds {
            light,
            ends,
            overlap: split.reach(),
            plane_limit: split.plane_limit,
            volume,
            // Only the part that holds all of the view takes the sky, and it ends there.
            sky: [sky_from, split.farthest],
        };
        let found = self.measure.bounds(gl, &shown, &bounds)?;
        let mut more = [[f64::from(f32::MAX); 3], [f64::from(f32::MIN); 3]];
        for corner in split.corners(projection, &to_world) {
            let [x, y, z, _] = moved(light, corner);
            let [low, high] = &mut more;
            for (axis, at) in [x, y, -z].into_iter().enumerate() {
                low[axis] = low[axis].min(at);
                high[axis] = high[axis].max(at);
            }
        }
        self.fit.fits(gl, (split, count, bias), light, found, more, self.buffer);
        Ok(())
    }

    fn draw(&mut self, gl: &Gl, count: usize, mut draw: impl FnMut(usize)) -> Result<(), String> {
        let size = self.cut.split.map_size;
        self.map.ready(gl, [size; 2], true)?;
        self.map.begin(gl);
        for (part, piece) in self.cut.split.pieces(count).into_iter().enumerate() {
            let [left, top, across, down] = piece.map(|at| (at * f64::from(size)) as i32);
            gl.glViewport(left, top, across, down);
            if self.cut.split.is_drawn(part, count) {
                draw(part);
            }
        }
        Ok(())
    }

    /// The settings of the scene shader.
    fn told(&self, count: usize, camera: &Camera, light: &Matrix) -> Settings {
        let Cut { split, noise, .. } = &self.cut;
        let mut pieces = split.pieces(count).concat();
        pieces.resize(4 * PARTS, 0.0);
        let numbers = |own: &[f64]| own.iter().map(|&at| at as f32).collect::<Vec<_>>();
        let four = |own: &[f64]| Value::Floats(4, numbers(own));
        let whole = |own: usize| Value::Ints(1, vec![own as i32]);
        let view = &camera.view;
        [
            ("u_sun_view", Value::Matrices4(numbers(light))),
            ("u_sun_ahead", four(&[-view[2], -view[6], -view[10], -view[14]])),
            ("u_sun_piece", four(&pieces)),
            ("u_sun_overlap", Value::Floats(1, vec![split.reach() as f32])),
            ("u_sun_mixed", whole(split.mixed(count))),
            ("u_sun_noise", Value::Uints4(noise.words.clone())),
            (
                "u_sun_noise_size",
                Value::Ints(3, vec![noise.size[0], noise.size[1], camera.size[1]]),
            ),
            ("u_sun_parts", whole(count)),
        ]
        .map(|(name, value)| (name.to_owned(), value))
        .into()
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.measure.forget(gl);
        self.map.forget(gl);
        self.settings.clear();
        self.fit.forget(gl);
        self.known = None;
    }
}

/// Where a camera stands.
fn eye(view: &Matrix) -> Result<Point, String> {
    let to_world = back(view).ok_or("a view without a way back")?;
    Ok([to_world[12], to_world[13], to_world[14]])
}

/// How far the middle of the picture's top edge looks upwards.
fn top_edge(into: &Matrix, eye: Point) -> Result<f64, String> {
    let to_world = back(into).ok_or("a camera without a way back")?;
    let [x, y, z, w] = moved(&to_world, [0.0, 1.0, 1.0]);
    Ok(unit([x / w - eye[0], y / w - eye[1], z / w - eye[2]])[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_texels_are_one_number() {
        let own = Noise::new([3, 2], &[1, 2, 3, 4, 5, 6]).unwrap();
        assert_eq!((own.words[0], own.words[1], own.words.len()), (0x0403_0201, 0x0605, 256));
        assert_eq!(Noise::new([2, 2], &[0; 3]), None);
        assert_eq!(Noise::new([64, 64], &[0; 4096]), None);
    }
}
