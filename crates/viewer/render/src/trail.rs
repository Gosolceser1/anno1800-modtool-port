//! Where the owner of an effect was that leaves its particles behind: the twin of `Trail` in
//! app/particle_trail.py, whose notes name the places in the exes. The shader stands a particle
//! where its owner was when it was born (`find_emitter` in particles.vert).
use std::f64::consts::TAU;

use anno_files::trail_rules::Turn;

use crate::matrix::{Matrix, cross};

/// The places of one owner, one for each frame of the run of its effect.
#[derive(Clone, Debug)]
pub struct Trail {
    turn: Turn,
    /// It starts as if its owner had stood there for a whole run.
    always: bool,
    /// Place and turn.
    pub places: Vec<[f64; 4]>,
    /// How large what was born there is: 1, or 0 where the owner never was.
    pub alive: Vec<f64>,
    /// -1: what it follows has left and right the other way round.
    pub side: f64,
    /// How far the viewer itself moved the owner now; all its places go along.
    pub shift: [f64; 3],
    /// For whoever keeps a copy.
    pub changes: u64,
    age: Option<f64>,
}

impl Trail {
    pub fn new(turn: Turn, frames: usize, always: bool) -> Self {
        let frames = frames.max(1);
        let (places, alive) = (vec![[0.0; 4]; frames], vec![0.0; frames]);
        let (side, shift) = (1.0, [0.0; 3]);
        Self { turn, always, places, alive, side, shift, changes: 0, age: None }
    }

    /// The owner stands at *matrix*, *age* runs into its effect. *shift*: see there; it is in the
    /// matrix already.
    pub fn follow(&mut self, age: f64, matrix: &Matrix, shift: [f64; 3]) {
        self.shift = shift;
        let mut here = [0.0, 0.0, 0.0, yaw(self.turn, matrix)];
        (0..3).for_each(|axis| here[axis] = matrix[12 + axis] - shift[axis]);
        self.side = side(matrix);
        let last = self.age.replace(age).filter(|last| (0.0..=1.0).contains(&(age - last)));
        let Some(last) = last else {
            self.places.fill(here);
            self.alive.fill(if self.always { 1.0 } else { 0.0 });
            self.changes += 1;
            return;
        };
        let frames = self.places.len();
        let slot = |age: f64| (((age - age.floor()) * frames as f64) as usize).min(frames - 1);
        let (old, new) = (slot(last), slot(age));
        let steps = (new + frames - old) % frames;
        let (was, lived) = (self.places[old], self.alive[old]);
        for step in 1..=steps {
            let (slot, share) = ((old + step) % frames, step as f64 / steps as f64);
            self.places[slot] = std::array::from_fn(|at| was[at] + (here[at] - was[at]) * share);
            self.alive[slot] = if step == steps { 1.0 } else { lived };
        }
        self.changes += u64::from(steps > 0);
    }

    /// Two rows for the card: the places, then what is alive.
    pub fn texels(&self) -> Vec<[f32; 4]> {
        let places = self.places.iter().map(|own| own.map(|at| at as f32));
        places.chain(self.alive.iter().map(|own| [*own as f32, 0.0, 0.0, 0.0])).collect()
    }
}

fn axis(matrix: &Matrix, column: usize) -> [f64; 3] {
    [matrix[4 * column], matrix[4 * column + 1], matrix[4 * column + 2]]
}

fn side(matrix: &Matrix) -> f64 {
    let ahead = cross(axis(matrix, 1), axis(matrix, 2));
    let turned: f64 = axis(matrix, 0).iter().zip(ahead).map(|(a, b)| a * b).sum();
    if turned < 0.0 { -1.0 } else { 1.0 }
}

/// The turn that the games keep of an owner at *matrix*.
fn yaw(rules: Turn, matrix: &Matrix) -> f64 {
    let side = side(matrix);
    let [x, y, z] = [0, 1, 2].map(|column| {
        let [a, b, c] = axis(matrix, column);
        let long = (a * a + b * b + c * c).sqrt();
        let long = if long > 0.0 { long } else { 1.0 };
        [a * side / long, b / long, c / long]
    });
    let steep = x[1] * 0.5;
    let angle = if (rules.below..=rules.above).contains(&steep) {
        x[2].atan2(x[0])
    } else {
        let about = (y[2] - z[1]).atan2(1.0 + x[0] + y[1] + z[2]); // x and w of the quaternion
        about * if x[1] > 0.0 { rules.above_times } else { 2.0 }
    };
    angle.rem_euclid(TAU)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: Turn = Turn { above: 0.499, above_times: -2.0, below: -0.499 };

    fn at(x: f64, angle: f64, side: f64) -> Matrix {
        let (sin, cos) = angle.sin_cos();
        let mut own = [0.0; 16];
        (own[0], own[2], own[5], own[8], own[10]) = (side * cos, sin, 1.0, -side * sin, cos);
        (own[12], own[15]) = (x, 1.0);
        own
    }

    #[test]
    fn it_keeps_the_places_between_two_pictures() {
        let mut own = Trail::new(RULES, 10, false);
        own.follow(0.05, &at(1.0, 0.0, 1.0), [0.0; 3]);
        assert!(own.alive.iter().all(|own| *own == 0.0));
        own.follow(0.45, &at(5.0, 0.0, 1.0), [0.0; 3]);
        let places: Vec<f64> = own.places[..6].iter().map(|own| own[0]).collect();
        assert_eq!(places, [1.0, 2.0, 3.0, 4.0, 5.0, 1.0]);
        assert_eq!(own.alive[..6], [0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        let changes = own.changes;
        own.follow(0.45, &at(7.0, 0.0, 1.0), [2.0, 0.0, 0.0]);
        assert_eq!((own.changes, own.shift[0]), (changes, 2.0));
        own.follow(9.0, &at(3.0, 0.0, 1.0), [0.0; 3]); // the time jumped
        assert!(own.places.iter().all(|own| own[0] == 3.0));
    }

    #[test]
    fn the_turn_is_the_same_in_a_mirrored_view() {
        for side in [1.0, -1.0] {
            let own = at(0.0, 0.7, side);
            assert!((yaw(RULES, &own) - 0.7).abs() < 1e-12);
            assert_eq!(super::side(&own), side);
        }
    }
}
