//! Lamps that are far away or weak are dimmed, and then left out. Each game has numbers of its own.
//!
//! PROVEN: Anno 1800 0x141e48f40, called at 0x141e45c6d; Anno 117 0x14ac5c750, called at 0x14251b156 (a cone the same at
//! 0x14251b46c). What a lamp is worth is its reach times the fourth root of its red, green and blue together, as the
//! surfaces get them (Anno 1800 0x141d8ecac, Anno 117 0x1425851d8), times the camera's angle, divided by its distance.
//! Anno 117 multiplies that by one more number, so large that there a lamp of a building is dimmed only from about a
//! kilometre on.
//!
//! Not here: the brake of Anno 117 when its lists of lamps are more than 80 % full (0x14251dd80). PROVEN: it starts at 1,
//! is never more (0x14251e050), and only a list above that share makes it less: of 6,000 round lamps (0x14251df8e), or of
//! the places for the lamps of all cells (0x14251dfbc). The first cannot be that full here: the renderer holds 1,024
//! lamps (`lamps::MOST`). The second is NOT CHECKED: a cell has 16 places on average, so more than 12.8 lamps would have
//! to reach each of the 8,192 cells of the view, the empty ones too, and our own cells are not those of the view.
use crate::game::{Game, Which};
use crate::lamp_light::Shining;
use crate::operands::loads;
use crate::program::Program;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Afar {
    gain: f64,
    /// Metres that do not count, and the least that is left of a distance.
    near: f64,
    least: f64,
    /// It is gone when it is worth no more than this, and so much more later it is whole.
    from: f64,
    over: f64,
    whole: f64,
}

impl Afar {
    /// Err: what was not found; then none is dimmed.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let found = match game.which {
            Which::Anno1800 => {
                let worth = "f30f5c05????????0f28742460440f28442440440f284c2430440f28542420f30f5f05????????";
                let share = "f30f1035????????4533fff30f103d????????450f57edf3440f1005????????";
                loads(&program, 0x1_41E4_9005, worth, [8, 39])
                    .zip(loads(&program, 0x1_41E4_5C0D, share, [8, 19, 32]))
                    .map(|([near, least], [from, over, whole])| Self {
                        gain: 1.0,
                        near,
                        least,
                        from,
                        over,
                        whole,
                    })
            }
            Which::Anno117 => {
                let share = "c5fa1035????????c57a100d????????c57a1015????????";
                loads(&program, 0x1_4AC5_C7E1, "c5ea5935????????", [8])
                    .zip(loads(
                        &program,
                        0x1_4AC5_C818,
                        "c5fa5c05????????c5fa5f05????????",
                        [8, 16],
                    ))
                    .zip(loads(&program, 0x1_4251_B0FA, share, [8, 16, 24]))
                    .map(|(([gain], [near, least]), [whole, from, over])| Self {
                        gain,
                        near,
                        least,
                        from,
                        over,
                        whole,
                    })
            }
        };
        found.ok_or_else(|| "how far lamps shine, in the exe".into())
    }

    /// How much of *lamp* is left; 0: it is not there. *eye*: where the camera stands. *angle*: the root of the factor of
    /// its angle, view +0x6f4 (Anno 117 +0x694).
    pub fn share(&self, lamp: &Shining, eye: [f64; 3], angle: f64) -> f64 {
        let bright = lamp.color.iter().sum::<f64>().max(0.0).powf(0.25);
        let far = (0..3).map(|axis| (eye[axis] - lamp.place[axis]).powi(2)).sum::<f64>().sqrt();
        let worth = self.gain * lamp.reach * angle * bright / (far - self.near).max(self.least);
        ((worth - self.from) / self.over).max(0.0).min(self.whole)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lamp_goes_as_the_camera_leaves() {
        let own = Afar { gain: 1.0, near: 30.0, least: 0.5, from: 0.25, over: 0.5, whole: 1.0 };
        let lamp = Shining {
            place: [0.0; 3],
            reach: 2.0,
            color: [16.0, 0.0, 0.0],
            falloff: 0.0,
            back: [0.0; 3],
            cone: [0.0; 2],
        };
        let share = |far: f64| own.share(&lamp, [0.0, far, 0.0], 1.0);
        assert_eq!([share(5.0), share(34.0), share(38.0), share(46.0)], [1.0, 1.0, 0.5, 0.0]);
    }
}
