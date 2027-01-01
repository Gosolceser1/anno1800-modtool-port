//! The part of the world that one shadow map of the sun covers: the twin of
//! app/shadow_rules.py. The games' own light divides it further (app/shadow_partitions.py);
//! that is not here yet.
use crate::matrix::{Matrix, Point, back, moved};

/// The numbers of a game, all of them from its shaders and its exe.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShadowRules {
    /// The bias of what the light falls on: scale and power of the box's length.
    pub bias: [f64; 2],
    /// The power by which grazing faces are pushed along the light; how far says the material.
    pub slope_power: f32,
    /// What is added before and behind the scene.
    pub depth_margin: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunBox {
    pub across: [f64; 2],
    pub up: [f64; 2],
    pub depth: [f64; 2],
}

impl SunBox {
    /// Of the scene from *low* to *high* what the camera sees, whose *seen* goes from the world
    /// to the picture. The depth takes all of the scene: what is behind the camera casts too.
    pub fn new(sun: &Matrix, low: Point, high: Point, seen: &Matrix, rules: &ShadowRules) -> Self {
        let ends = [low, high];
        let scene: Vec<_> = (0..8)
            .map(|at| moved(sun, [ends[at >> 2][0], ends[at >> 1 & 1][1], ends[at & 1][2]]))
            .collect();
        let camera: Vec<_> = corners(seen).into_iter().map(|own| moved(sun, own)).collect();
        let bounds = |axis: usize| {
            let [mut start, mut end] = range(scene.iter().map(|own| own[axis]));
            if !camera.is_empty() {
                let own = range(camera.iter().map(|own| own[axis]));
                let cut = [start.max(own[0]), end.min(own[1])];
                if cut[0] < cut[1] {
                    [start, end] = cut; // else the camera looks past the scene
                }
            }
            [start.floor(), end.ceil().max(start.floor() + 1.0)]
        };
        let [near, far] = range(scene.iter().map(|own| -own[2]));
        let margin = rules.depth_margin;
        Self { across: bounds(0), up: bounds(1), depth: [near - margin, far + margin] }
    }

    /// In the 0 to 1 of the map.
    pub fn bias(&self, rules: &ShadowRules) -> f64 {
        bias(rules, [self.across, self.up].map(|[from, to]| to - from))
    }
}

/// What is taken off the depth where a map covers *across* and *up*, so that nothing shades
/// itself.
pub fn bias(rules: &ShadowRules, [across, up]: [f64; 2]) -> f64 {
    rules.bias[0] * ((across + up) * 0.5).powf(rules.bias[1])
}

fn range(values: impl Iterator<Item = f64>) -> [f64; 2] {
    values
        .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], own| [low.min(own), high.max(own)])
}

/// The corners of what a camera sees, in the world; none, when it cannot be told.
fn corners(seen: &Matrix) -> Vec<Point> {
    let Some(back) = back(seen) else { return Vec::new() };
    let side = |bit: usize| if bit == 0 { -1.0 } else { 1.0 };
    let found: Option<Vec<_>> = (0..8)
        .map(|at| {
            let [x, y, z, w] = moved(&back, [side(at & 1), side(at >> 1 & 1), side(at >> 2)]);
            (w.abs() >= 1e-12).then_some([x / w, y / w, z / w])
        })
        .collect();
    found.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::{look_along, parallel, times};

    #[test]
    fn it_covers_what_the_camera_sees_of_the_scene() {
        let sun = look_along([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
        let rules = ShadowRules { depth_margin: 5.0, bias: [0.5, 2.0], ..ShadowRules::default() };
        let camera = parallel([-2.5, 2.5], [-90.0, 90.0], [-90.0, 90.0]);
        let seen = times(&camera, &sun);
        let own = SunBox::new(&sun, [-9.5, 0.2, -4.0], [9.5, 3.4, 4.0], &seen, &rules);
        assert_eq!((own.across, own.up), ([-3.0, 3.0], [0.0, 4.0]));
        assert!((own.depth[0] + 9.0).abs() < 1e-9 && (own.depth[1] - 9.0).abs() < 1e-9);
        assert_eq!(own.bias(&rules), 12.5);
    }
}
