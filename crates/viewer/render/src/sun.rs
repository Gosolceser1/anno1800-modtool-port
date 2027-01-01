//! The map of what the sun sees first: all else is in its shadow.
use crate::gl::*;
use crate::matrix::{Matrix, Point, look_along, parallel, times, unit};
use crate::scene::{Settings, Value};
use crate::sun_box::{ShadowRules, SunBox};
use crate::targets::{DepthTarget, beside};

const SIZE: i32 = 2048; // pixels of the map across and down

/// What the sun shines on.
pub struct Shining<'a> {
    pub rules: &'a ShadowRules,
    /// Where the sun is.
    pub sun: Point,
    /// The scene from its lowest to its highest corner.
    pub scene: [Point; 2],
    /// From the world to the picture: projection times view.
    pub seen: Matrix,
    /// How soft the edge of a shadow is, in pixels of the map, and how often it is asked.
    pub softness: f32,
    pub samples: i32,
    /// The places of those questions as a game has them; empty: a spiral.
    pub rows: &'a [[f32; 2]],
}

/// What a map was drawn for: it stays until that changes.
#[derive(Clone, Copy, PartialEq)]
struct Made {
    covers: SunBox,
    sun: Point,
    of: u64,
}

#[derive(Default)]
pub struct SunMap {
    map: DepthTarget,
    made: Option<Made>,
    /// What the scene shader has to know of it; empty: there is no map.
    pub settings: Settings,
}

impl SunMap {
    /// Look what the map has to cover. When it has to be drawn anew, *draw* does that with the
    /// way into the map and the way that the light goes. *of* counts the changes of the model.
    pub fn update(
        &mut self,
        gl: &Gl,
        own: &Shining,
        of: u64,
        draw: impl FnOnce(&Matrix, Point),
    ) -> Result<(), String> {
        let way = unit(own.sun).map(|at| -at);
        let sees = look_along(way, [0.0, 1.0, 0.0]);
        let covers = SunBox::new(&sees, own.scene[0], own.scene[1], &own.seen, own.rules);
        let matrix = times(&parallel(covers.across, covers.up, covers.depth), &sees);
        let made = Some(Made { covers, sun: own.sun, of });
        if self.made != made {
            self.made = None;
            self.settings.clear();
            beside(gl, || {
                self.map.ready(gl, [SIZE; 2], true)?;
                self.map.begin(gl);
                draw(&matrix, way);
                Ok::<_, String>(())
            })?;
            self.made = made;
        }
        self.settings = asked(own);
        self.settings.extend(
            [
                ("u_light_vp", Value::Matrices4(matrix.iter().map(|&at| at as f32).collect())),
                ("u_shadow_bias", Value::Floats(1, vec![covers.bias(own.rules) as f32])),
                ("u_sun_parts", Value::Ints(1, vec![0])),
            ]
            .map(|(name, value)| (name.to_owned(), value)),
        );
        Ok(())
    }

    pub fn texture(&self) -> u32 {
        self.map.texture
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.map.forget(gl);
        *self = Self::default();
    }
}

/// How often and how far around a point the map is asked, the same for every kind of map.
pub fn asked(own: &Shining) -> Settings {
    let mut found = vec![
        ("u_shadow_radius", Value::Floats(1, vec![own.softness])),
        ("u_shadow_samples", Value::Ints(1, vec![own.samples])),
        ("u_shadow_poisson_count", Value::Ints(1, vec![own.rows.len() as i32])),
    ];
    if !own.rows.is_empty() {
        found.push(("u_shadow_poisson", Value::Floats(2, own.rows.concat())));
    }
    found.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()
}
