//! The noise and the curves with which Anno 117 shakes its camera, out of its exe.
//! Noise 0x144de4c30, its table 0x144de4f70, its slopes 0x144de4b90; curves 0x1422863a0.
use crate::operands::{loads, place};
use crate::program::Program;

const ANY: &str = "????????";
const TABLE: (u64, usize) = (0x1_44DE_4F81, 0x1E2); // the loads that lay it out, in their order
const LOAD: [u8; 4] = [0xc5, 0xfc, 0x28, 0x05];
const EACH: usize = 32; // bytes that one of them takes

/// How a share of the time becomes a share of the strength, by its name in the assets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    Linear,
    InCubic,
    InOutCubic,
    InCirc,
    InExpo,
    OutExpo,
}

impl Curve {
    /// `None`: one that no shipped shake which the viewer uses has; NOT FOUND then.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "Linear" => Self::Linear,
            "EaseInCubic" => Self::InCubic,
            "EaseInOutCubic" => Self::InOutCubic,
            "EaseInCirc" => Self::InCirc,
            "EaseInExpo" => Self::InExpo,
            "EaseOutExpo" => Self::OutExpo,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noise {
    table: [u8; 256],
    /// Of the way between two points of the grid: 6, 15 and 10.
    fade: [f64; 3],
    /// Of EaseInExpo: 10, 2 and 0.001; of EaseOutExpo: -10 and 2.
    rises: [f64; 3],
    falls: [f64; 2],
}

impl Noise {
    /// `None`: NOT FOUND.
    pub fn read(program: &Program) -> Option<Self> {
        let fade =
            format!("c5c2590d{ANY}c5f857c0c5fa2ac0c54a5cc0c5f25c05{ANY}c5fa59d7c5ea581d{ANY}");
        let rises = format!("c5fa590d{ANY}c5fa1005{ANY}e8{ANY}c5fa5c05{ANY}");
        let falls = format!("c5c2590d{ANY}c5fa1005{ANY}e8{ANY}c5ca5cc0");
        Some(Self {
            table: table(program)?,
            fade: loads(program, 0x1_44DE_4CE5, &fade, [8, 28, 40])?,
            rises: loads(program, 0x1_4228_65EC, &rises, [8, 16, 29])?,
            falls: loads(program, 0x1_4228_665D, &falls, [8, 16])?,
        })
    }

    /// The curve at *share*, 0 to 1.
    pub fn bent(&self, curve: Curve, share: f64) -> f64 {
        let own = match curve {
            Curve::Linear => share,
            Curve::InCubic => share.powi(3),
            Curve::InOutCubic if share < 0.5 => 4.0 * share.powi(3),
            Curve::InOutCubic => 1.0 + 4.0 * (share - 1.0).powi(3),
            Curve::InCirc => 1.0 - (1.0 - share * share).max(0.0).sqrt(),
            Curve::InExpo if share <= 0.0 => 0.0,
            Curve::InExpo => self.rises[1].powf(self.rises[0] * (share - 1.0)) - self.rises[2],
            Curve::OutExpo if share >= 1.0 => 1.0,
            Curve::OutExpo => 1.0 - self.falls[1].powf(self.falls[0] * share),
        };
        own.clamp(0.0, 1.0)
    }

    /// -1 to 1 at that place of the grid, 0 at each of its points.
    pub fn at(&self, place: [f64; 3]) -> f64 {
        let cells = place.map(|own| own.floor() as i64 as u8);
        let [x, y, z] = place.map(|own| own - own.floor());
        let next = |own: u8, more: u8| self.table[usize::from(own.wrapping_add(more))];
        let [fx, fy, fz] = [x, y, z].map(|own| {
            let [first, second, third] = self.fade;
            own.powi(3) * ((own * first - second) * own + third)
        });
        let mix = |share: f64, one: f64, two: f64| one + share * (two - one);
        // The corner of the cell that is so many steps away along each axis.
        let corner = |dx: u8, dy: u8, dz: u8| {
            let hash = next(
                next(next(cells[0], dx), cells[1].wrapping_add(dy)),
                cells[2].wrapping_add(dz),
            );
            slope(hash, [x - f64::from(dx), y - f64::from(dy), z - f64::from(dz)])
        };
        let along = |dy: u8, dz: u8| mix(fx, corner(0, dy, dz), corner(1, dy, dz));
        let across = |dz: u8| mix(fy, along(0, dz), along(1, dz));
        mix(fz, across(0), across(1))
    }

    /// The shift that belongs to a camera at *place* when so many cells have gone (0x1435373dc).
    pub fn shift(&self, place: [f64; 3], cells: f64) -> [f64; 3] {
        let [a, b, c] = place.map(|own| own + cells);
        [self.at([a, b, c]), self.at([b, c, a]), self.at([c, a, b])]
    }

    /// The same for its turn: up, then to the left (0x143537453).
    pub fn turn(&self, place: [f64; 3], cells: f64) -> [f64; 2] {
        let [a, b, c] = place.map(|own| own + cells);
        [self.at([a, b, c]), self.at([b, c, a])]
    }
}

fn slope(hash: u8, [x, y, z]: [f64; 3]) -> f64 {
    let kind = hash & 15;
    let one = if kind < 8 { x } else { y };
    let two = match kind {
        0..4 => y,
        12 | 14 => x,
        _ => z,
    };
    (if kind & 1 == 0 { one } else { -one }) + (if kind & 2 == 0 { two } else { -two })
}

/// Each number of 0 to 255 once, or it is not that table.
fn table(program: &Program) -> Option<[u8; 256]> {
    let first = format!("c5fc2805{ANY}c5fc11442420c5fc2805");
    let (start, _) = program.located(TABLE.0, &first)?;
    let code = program.read(start, TABLE.1)?;
    let mut found = Vec::new();
    for at in (0..code.len()).filter(|&at| code[at..].starts_with(&LOAD)) {
        let own: [u8; EACH] = program.exactly(place(start, &code, at + 8, at + 8)?)?;
        found.extend(own.as_chunks::<4>().0.iter().map(|own| own[0]));
    }
    let table: [u8; 256] = found.try_into().ok()?;
    let mut sorted = table;
    sorted.sort_unstable();
    sorted.iter().enumerate().all(|(at, &own)| at == usize::from(own)).then_some(table)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn noise() -> Noise {
        let table = std::array::from_fn(|at| (at as u8).wrapping_mul(167).wrapping_add(41));
        Noise { table, fade: [6.0, 15.0, 10.0], rises: [10.0, 2.0, 0.001], falls: [-10.0, 2.0] }
    }

    #[test]
    fn it_is_smooth_and_nothing_at_the_points_of_the_grid() {
        let noise = noise();
        assert_eq!(noise.at([3.0, -7.0, 250.0]), 0.0);
        let along = |at: usize| noise.at([0.01 * at as f64, 0.37, -4.2]);
        for at in 0..2000 {
            assert!(along(at).abs() <= 1.0 && (along(at + 1) - along(at)).abs() < 0.05, "{at}");
        }
        assert!((0..2000).any(|at| along(at) > 0.3) && (0..2000).any(|at| along(at) < -0.3));
    }

    #[test]
    fn a_curve_goes_from_nothing_to_all() {
        let noise = noise();
        for name in
            ["Linear", "EaseInCubic", "EaseInOutCubic", "EaseInCirc", "EaseInExpo", "EaseOutExpo"]
        {
            let own = |share| noise.bent(Curve::named(name).unwrap(), share);
            assert_eq!(own(0.0), 0.0, "{name}");
            assert!((own(1.0) - 1.0).abs() < 0.0011, "{name}");
            assert!(
                (0..100).all(|at| own(0.01 * (at + 1) as f64) >= own(0.01 * at as f64)),
                "{name}"
            );
        }
        assert_eq!(Curve::named("EaseInBounce"), None);
    }

    /// ANNO_117: the folder of the game.
    #[test]
    #[ignore]
    fn the_exe_has_it() {
        let game =
            crate::game::Game::open(std::path::Path::new(&std::env::var("ANNO_117").unwrap()))
                .unwrap();
        let found = Noise::read(&Program::open(&game.exe()).unwrap()).expect("NOT FOUND");
        assert_eq!(found.table[..8], [151, 160, 137, 91, 90, 15, 131, 13]);
        let near = |one: f64, two: f64| assert!((one - two).abs() < 1e-6, "{one} {two}");
        [6.0, 15.0, 10.0].iter().zip(found.fade).for_each(|(&one, two)| near(one, two));
        [10.0, 2.0, 0.001].iter().zip(found.rises).for_each(|(&one, two)| near(one, two));
        [-10.0, 2.0].iter().zip(found.falls).for_each(|(&one, two)| near(one, two));
    }
}
