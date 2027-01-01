//! The light of a place in one of the games, as numbers: what app/game_lighting.py calls a light. How each game comes
//! to them is its own: daylight_1800, daylight_117.
use crate::bound_sun::Bound;
use crate::cfg::Node;
use crate::clock::Period;
use crate::environment::Environment;
use crate::game::Game;

pub type Rgb = [f64; 3];

/// One time of the day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// The part of the day that is over: 0 at midnight, 0.5 at noon.
    pub fraction: f64,
    pub is_day: bool,
    /// cDayNight.x; its y is 1 less this.
    pub day_ratio: f64,
    /// cDayNight.z and .w.
    pub day_value: f64,
    pub night_value: f64,
}

/// What time it is for all that is there only at some hours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hour {
    /// None: it is only known whether it is night.
    pub moment: Option<Moment>,
    pub is_night: bool,
    pub period: Period,
}

impl Hour {
    /// The day or the night, and nothing between them.
    pub fn plain(is_night: bool) -> Self {
        Self { moment: None, is_night, period: Period::plain(is_night) }
    }

    /// How far the day has come for the people: 0 all night, 1 all day.
    pub fn day(&self) -> f64 {
        self.period.daylight
    }

    /// Whether what has that TimeSlice (DAYNIGHT_TRANSFORM) is there now.
    ///
    /// PROVEN in each game on its own, with the same result: a switch over the byte +0x25 of its settings, Anno1800.exe
    /// 0x141c9c4be (cDayNight at +0x4d04), Anno117.exe 0x1423278b2 (at +0x3c90). ApplyRandomOffset, by which
    /// placed objects differ a little, is taken from the object's id in a world: a file that is looked at has none, and
    /// no offset (Anno1800.exe 0x141c9c457).
    pub fn shows(&self, slice: i64) -> bool {
        let Some(own) = self.moment else {
            return match slice {
                0..=2 => self.is_night,
                3..=5 => !self.is_night,
                _ => true,
            };
        };
        match slice {
            0 => own.night_value >= 1.0,    // Night Begin to Night End
            1 => own.night_value > 0.0,     // Sundown to Sunrise
            2 => 1.0 - own.day_ratio > 0.0, // Day End to Day Begin
            3 => own.day_value >= 1.0,      // Day Begin to Day End
            4 => own.day_value > 0.0,       // Sunrise to Sundown
            5 => own.day_ratio > 0.0,       // Night End to Day End
            _ => true,
        }
    }
}

/// What is left of the light of a sprite at night.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NightSprites {
    pub lit: f64,
    pub additive: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Daylight {
    /// None: the light as the document has it, by day.
    pub moment: Option<Moment>,
    /// Towards the sun, or towards the moon while that is the light.
    pub sun: Rgb,
    pub sun_color: Rgb,
    pub water_sun: Rgb,
    /// Towards the sun; Anno 1800: also when that is lower than the light ever stands.
    pub uncapped_sun: Rgb,
    pub scattered_sun: Rgb,
    /// cLgtAmbient.
    pub ambient: Rgb,
    /// The sky by the direction of a surface, in the nine terms of the scene shader.
    pub sky: [Rgb; 9],
    /// What shines back in a mirror, in three terms: even, by height, by its square.
    pub around: [Rgb; 3],
    /// Anno 1800: by how much its sky pictures are turned further than to where the light shines.
    pub sky_turn: Option<f64>,
    /// The sun while it goes with the camera; None: not found, and in `without`.
    pub bound: Option<Bound>,
    pub sun_occlusion: f64,
    pub shine_occlusion: f64,
    pub occlusion: f64,
    pub exposure: f64,
    /// Anno 117: below which value a colour is lifted, and by which power (FixLows of tonemap.fxh).
    pub lows: Option<[f64; 2]>,
    pub brightest: f64,
    pub white: f64,
    pub glow: f64,
    pub night_glow: f64,
    pub wind_strength: Option<f64>,
    pub wind: Option<[f64; 2]>,
    /// The tables that change the colours of the picture, each with its share; none: they stay as they are.
    pub color_tables: Vec<(String, f64)>,
    /// The sky that shines back; None: not found, and in `without`.
    pub environment: Option<Environment>,
    pub night_sprites: Option<NightSprites>,
    /// What was not found and is therefore left out; whoever takes the light tells it.
    pub without: Vec<String>,
}

/// A document of a game, and the names of what it lacks.
#[derive(Clone)]
pub(crate) struct Document {
    pub root: Node,
    pub missing: Vec<String>,
}

impl Document {
    pub fn read(game: &Game, path: &str) -> Result<Self, Vec<String>> {
        let bytes = game.bytes(path).map_err(|_| vec![path.to_owned()])?;
        Ok(Self { root: Node::read(&String::from_utf8_lossy(&bytes)), missing: Vec::new() })
    }

    pub fn number(&self, tag: &str) -> Option<f64> {
        self.root.find(tag)?.text.parse().ok()
    }

    /// 0 where it is missing: that is never used, because the missing name stops the reading.
    pub fn need(&mut self, tag: &str) -> f64 {
        self.number(tag).unwrap_or_else(|| {
            self.missing.push(tag.to_owned());
            0.0
        })
    }

    pub fn numbers<const N: usize>(&self, tag: &str, axes: [&str; N]) -> Option<[f64; N]> {
        let own = self.root.find(tag)?;
        let found = axes.map(|axis| own.number(axis));
        found.iter().all(Option::is_some).then(|| found.map(Option::unwrap_or_default))
    }

    pub fn need_three(&mut self, tag: &str, axes: [&str; 3]) -> Rgb {
        self.numbers(tag, axes).unwrap_or_else(|| {
            self.missing.push(tag.to_owned());
            [0.0; 3]
        })
    }

    /// The path of a file as the archives have it; "" without one.
    pub fn path(&self, tag: &str) -> String {
        self.root.find(tag).map_or(String::new(), |own| own.text.replace('\\', "/").to_lowercase())
    }
}

pub(crate) fn each(own: impl Fn(usize) -> f64) -> Rgb {
    std::array::from_fn(own)
}

pub(crate) fn unit(own: Rgb) -> Rgb {
    let length = own.iter().map(|one| one * one).sum::<f64>().sqrt();
    if length > 0.0 { own.map(|one| one / length) } else { own }
}

/// The three terms c0 + c1 y + c6 (3 y^2 - 1) that go through what is seen upwards, level and downwards.
pub(crate) fn around([up, level, down]: [Rgb; 3]) -> [Rgb; 3] {
    let square = each(|k| ((up[k] + down[k]) / 2.0 - level[k]) / 3.0);
    [each(|k| level[k] + square[k]), each(|k| (up[k] - down[k]) / 2.0), square]
}

/// Those three as the nine terms of a sky.
pub(crate) fn sky([even, height, square]: [Rgb; 3]) -> [Rgb; 9] {
    let mut found = [[0.0; 3]; 9];
    (found[0], found[1], found[6]) = (even, height, square);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terms_go_through_what_they_were_made_from() {
        let seen = [[3.0, 1.0, 0.5], [1.0, 2.0, 0.25], [0.5, 4.0, 1.0]];
        let own = around(seen);
        for (height, wanted) in [1.0f64, 0.0, -1.0].into_iter().zip(seen) {
            let found = each(|k| {
                own[0][k] + own[1][k] * height + own[2][k] * (3.0 * height * height - 1.0)
            });
            assert!(found.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-12));
        }
        assert_eq!(sky(own)[6], own[2]);
    }

    #[test]
    fn each_slice_has_its_hours() {
        let at = |day_ratio, day_value, night_value| {
            let moment = Moment {
                fraction: 0.0,
                is_day: day_value > 0.0,
                day_ratio,
                day_value,
                night_value,
            };
            let own = Hour { moment: Some(moment), ..Hour::plain(day_value <= 0.0) };
            (0..7).filter(|&slice| own.shows(slice)).collect::<Vec<_>>()
        };
        assert_eq!(at(1.0, 1.0, 0.0), [3, 4, 5, 6]);
        assert_eq!(at(0.75, 0.5, 0.0), [2, 4, 5, 6]);
        assert_eq!(at(0.25, 0.0, 0.5), [1, 2, 5, 6]);
        assert_eq!(at(0.0, 0.0, 1.0), [0, 1, 2, 6]);
        assert_eq!(
            (0..7).filter(|&own| Hour::plain(true).shows(own)).collect::<Vec<_>>(),
            [0, 1, 2, 6]
        );
        assert_eq!(
            (0..7).filter(|&own| Hour::plain(false).shows(own)).collect::<Vec<_>>(),
            [3, 4, 5, 6]
        );
    }
}
