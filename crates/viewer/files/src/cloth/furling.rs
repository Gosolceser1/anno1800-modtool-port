//! A sail that is taken in or let out: the movement, which is the same in both games, each proven in its own exe with
//! its own numbers (`furling_1800`, `furling_117`).
//!
//! f is how much of the sail is out, E the thousandths of a second since it began.
//! * Taken in: u = max(0, 1 - E / `takes_in`) x `hauls`, and f goes to `span` (sin u + u) / `hauls` + `least`.
//! * Let out: t = min(E / `lets_out`, 1), and f goes to `span` t t + `least`.
//! * In each picture, whatever its time, f = `adds` x where it goes to + `keeps` x f.
//! * Taken in as far as `gone` it is no longer drawn.
//! * The matrix keeps a point along the line of the two marked corners, and brings it nearer to that line through the
//!   origin of the mesh by the root of f.
//!
//! LEFT OUT: the game draws it less solid in the last moment before it is gone, and turns a sail round that is still on
//! its way; here each choice begins with a sail that is all out or all in.

/// Its numbers, each from the instruction of its game that loads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numbers {
    /// Thousandths of a second.
    pub(super) takes_in: f64,
    pub(super) lets_out: f64,
    /// The sine's way.
    pub(super) hauls: f64,
    pub(super) least: f64,
    pub(super) span: f64,
    /// The shares of a picture: of the last f, and of the new one.
    pub(super) keeps: f64,
    pub(super) adds: f64,
    pub(super) gone: f64,
}

/// A sail on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Furling {
    numbers: Numbers,
    /// The way between its two marked corners, as long as one.
    way: [f64; 3],
    /// It is taken in after so many seconds; None: it is let out at once.
    after: Option<f64>,
    seconds: f64,
    out: f64,
}

impl Furling {
    /// None: its two *ends* are in one place.
    pub fn new(ends: [[f32; 3]; 2], after: Option<f64>, numbers: Numbers) -> Option<Self> {
        let [a, b] = ends.map(|own| own.map(f64::from));
        let way: [f64; 3] = std::array::from_fn(|axis| b[axis] - a[axis]);
        let long = way.iter().map(|own| own * own).sum::<f64>().sqrt();
        let way = (long > 0.0).then(|| way.map(|own| own / long))?;
        let out = if after.is_some() { 1.0 } else { numbers.least };
        Some(Self { numbers, way, after, seconds: 0.0, out })
    }

    /// The next picture, so many *seconds* later.
    pub fn step(&mut self, seconds: f64) {
        self.seconds += seconds;
        let own = &self.numbers;
        let since = 1000.0 * (self.seconds - self.after.unwrap_or(0.0));
        if since < 0.0 || self.is_gone() {
            return;
        }
        let share = if self.after.is_some() {
            let left = (1.0 - since / own.takes_in).max(0.0) * own.hauls;
            (left.sin() + left) / own.hauls
        } else {
            (since / own.lets_out).min(1.0).powi(2)
        };
        self.out = (own.span * share + own.least) * own.adds + self.out * own.keeps;
    }

    /// It is taken in and no longer drawn.
    pub fn is_gone(&self) -> bool {
        self.after.is_some() && self.out <= self.numbers.gone
    }

    /// Where the axes of its mesh go, a row for each; None: it is all out.
    pub fn folds(&self) -> Option<[[f64; 3]; 3]> {
        let thin = if self.is_gone() { 0.0 } else { self.out.max(0.0).sqrt() };
        let along = if self.is_gone() { 0.0 } else { 1.0 };
        let row = |own: usize| {
            std::array::from_fn(|axis| {
                let same = if own == axis { thin } else { 0.0 };
                same + (along - thin) * self.way[own] * self.way[axis]
            })
        };
        (thin < 1.0).then(|| std::array::from_fn(row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers of the test, near those of the game.
    fn sail(after: Option<f64>) -> Furling {
        let numbers = Numbers {
            takes_in: 3000.0,
            lets_out: 1200.0,
            hauls: 4.0 * std::f64::consts::PI,
            least: 0.005,
            span: 0.995,
            keeps: 0.7,
            adds: 0.3,
            gone: 0.005_000_1,
        };
        let out = if after.is_some() { 1.0 } else { 0.005 };
        Furling { numbers, way: [1.0, 0.0, 0.0], after, seconds: 0.0, out }
    }

    #[test]
    fn a_sail_waits_and_rests_twice_on_its_way_in() {
        let mut own = sail(Some(5.0));
        let mut all = Vec::new();
        while !own.is_gone() && all.len() < 1000 {
            own.step(1.0 / 60.0);
            all.push(own.out);
        }
        assert!(own.folds().unwrap().iter().flatten().all(|own| *own == 0.0));
        let at = |seconds: f64| all[(seconds * 60.0) as usize - 1];
        assert_eq!(at(4.9), 1.0);
        // The pictures lag a little behind the seconds of the formula.
        let fast = |from: f64| at(from - 0.1) - at(from + 0.1);
        for rests in [5.8, 7.3] {
            assert!(fast(rests) < 0.1 * fast(6.55), "{rests}: {} {}", fast(rests), fast(6.55));
        }
        assert!(all.windows(2).all(|own| own[1] <= own[0] + 1e-9));
        assert!((8.0..9.0).contains(&(all.len() as f64 / 60.0)), "{}", all.len());
    }

    #[test]
    fn a_sail_goes_out_and_keeps_its_length() {
        let mut own = sail(None);
        own.step(0.01);
        let [along, up, _] = own.folds().unwrap();
        assert!((along[0] - 1.0).abs() < 1e-12 && up[1] < 0.1);
        (0..240).for_each(|_| own.step(1.0 / 60.0));
        assert!(own.out > 0.999_999 && !own.is_gone());
    }
}
