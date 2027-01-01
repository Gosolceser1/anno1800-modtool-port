//! How much of what a lamp of Anno 117 reaches is in the picture, 0 to 1. Its importance for a shadow map is multiplied
//! by that, so what lights nothing that is seen has none.
//!
//! PROVEN: 0x14247f660, called at 0x14247e139. A lamp that shines all around: for each of the six planes of the picture
//! its distance, in reaches, rises softly from one reach outside to half a reach inside. A cone: of four rays along its
//! edge how much is inside, on average; a ray half inside counts whole.
use crate::matrix::{Matrix, Point};

/// To the inside, and how far the middle of the world is inside.
type Plane = [f64; 4];

/// The six planes of the picture that *into* makes.
pub fn planes(into: &Matrix) -> [Plane; 6] {
    let row = |at: usize| -> Plane { std::array::from_fn(|column| into[4 * column + at]) };
    std::array::from_fn(|at| {
        let (own, last, sign) = (row(at / 2), row(3), if at % 2 == 0 { 1.0 } else { -1.0 });
        let plane: Plane = std::array::from_fn(|axis| last[axis] + sign * own[axis]);
        let long =
            (0..3).map(|axis| plane[axis].powi(2)).sum::<f64>().sqrt().max(f64::MIN_POSITIVE);
        plane.map(|own| own / long)
    })
}

fn inside(plane: &Plane, at: Point) -> f64 {
    plane[3] + (0..3).map(|axis| plane[axis] * at[axis]).sum::<f64>()
}

fn soft(share: f64) -> f64 {
    let own = share.clamp(0.0, 1.0);
    own * own * (3.0 - 2.0 * own)
}

/// *beyond*: over how many reaches a lamp that shines all around comes in.
pub fn all_around(planes: &[Plane; 6], place: Point, reach: f64, beyond: f64) -> f64 {
    if reach <= 0.0 {
        return 0.0;
    }
    planes.iter().map(|own| soft((inside(own, place) / reach + 1.0) / beyond)).product()
}

/// *way*: where it shines; *cone*: the cosine of half its opening.
pub fn cone(planes: &[Plane; 6], place: Point, way: Point, reach: f64, cone: f64) -> f64 {
    let [x, y, z] = way;
    let turn = if z < 0.0 { -1.0 } else { 1.0 };
    let (a, wide) = (-1.0 / (turn + z), cone.clamp(-1.0, 1.0).acos().tan());
    let across = [1.0 + turn * x * x * a, turn * x * y * a, -turn * x];
    let down = [x * y * a, turn + y * y * a, -y];
    let ray = |right: f64, low: f64| {
        let end: Point = std::array::from_fn(|axis| {
            let aside = wide * (right * across[axis] + low * down[axis]);
            place[axis] + reach * (way[axis] + aside)
        });
        let mut least = 1.0_f64;
        for own in planes {
            let (from, to) = (inside(own, place), inside(own, end));
            let begins = from > 0.0;
            // Where the ray goes through the plane.
            let at = from / (from - to);
            if from != to && (0.0..=1.0).contains(&at) {
                least = least.min(soft(2.0 * if begins { at } else { 1.0 - at }));
            } else if !begins {
                return 0.0;
            }
        }
        least
    };
    0.25 * (ray(1.0, 1.0) + ray(1.0, -1.0) + ray(-1.0, 1.0) + ray(-1.0, -1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of what is less than ten from the middle along each axis.
    fn room() -> [Plane; 6] {
        let mut into = [0.0; 16];
        (into[0], into[5], into[10], into[15]) = (0.1, 0.1, 0.1, 1.0);
        planes(&into)
    }

    #[test]
    fn a_lamp_goes_out_with_what_it_reaches() {
        let at = |x: f64| all_around(&room(), [x, 0.0, 0.0], 2.0, 1.5);
        assert!((at(0.0) - 1.0).abs() < 1e-9 && (at(9.0) - 1.0).abs() < 1e-9);
        assert!(at(10.0) > 0.0 && at(10.0) < 1.0);
        assert!(at(12.5).abs() < 1e-9);
    }

    #[test]
    fn a_cone_counts_where_it_shines() {
        let at = |x: f64, way: f64| cone(&room(), [x, 0.0, 0.0], [way, 0.0, 0.0], 4.0, 0.9);
        assert!((at(0.0, 1.0) - 1.0).abs() < 1e-9);
        assert!((at(12.0, -1.0) - 1.0).abs() < 1e-9); // half of each ray is inside
        assert!(at(12.0, 1.0).abs() < 1e-9);
        assert!(at(9.0, 1.0) > 0.0 && at(9.0, 1.0) < 1.0);
    }
}
