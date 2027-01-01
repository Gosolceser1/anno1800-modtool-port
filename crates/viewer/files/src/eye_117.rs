//! How far Anno 117 brightens a dark picture, its eye adaptation: data/shaders/fx/eye_adaptation.fx, the pass
//! 0x1426525f0 and the numbers that it starts with. The twin of app/eye_adaptation_117.py, where it is told what is
//! proven and what not.
//!
//! The goal is a middle grey times a factor each for day, twilight and night, and all three are 1 (0x1425b3f80 writes
//! +0xca0, +0xca4 and +0xca8). The shader stays where it is while the goal is no farther than cExposureTargetRange:
//! that is 0 (+0xcac, by the same instruction as +0xca8, 0x1425b3fc5).
//!
//! Only the building is measured here: the game's picture is full of land that is not there. By day, where that land
//! decides, it is therefore left out.
use crate::daylight::Document;
use crate::game::{Game, Which};
use crate::operands::{float, loads, written};
use crate::program::Program;
use crate::shadow::{find, words};

const GLOBALS: &str = "data/base/config/engine/globals.xml";
const EFFECT: &str = "data/shaders/fx/eye_adaptation.fx";
const SIZES: &str = "data/shaders/include/constants_eye_adaptation.fxh";
const DEFINES: &str = "data/shaders/include/defines.fxh";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    /// The logarithms of the luminance that count as black and as white.
    pub darkest: f64,
    pub brightest: f64,
    /// The share of the pixels, from the dark end, that begins to count, and the one that ends it.
    pub skip_dark: f64,
    pub skip_bright: f64,
    /// The least and the most that a picture is brightened.
    pub least: f64,
    pub most: f64,
    pub speed_up: f64,
    pub speed_down: f64,
    /// The middle grey.
    pub goal: f64,
    /// Into how many steps the logarithms are sorted.
    pub bins: usize,
    /// How much of red, green and blue is luminance.
    pub weights: [f64; 3],
    /// How fast it goes, and how far from the goal it hardly goes on.
    pub pace: [f64; 2],
}

/// Err: what was not found.
pub fn read(game: &Game) -> Result<Eye, String> {
    if game.which != Which::Anno117 {
        return Err("Anno 1800 has its eye adaptation switched off".into());
    }
    let program = Program::open(&game.exe())?;
    let code = "c787380c0000????????c7873c0c0000????????c787400c0000????????c787440c0000????????c787480c0000????????\
                c7874c0c0000????????c687500c000001c787540c0000????????c787580c0000????????";
    let starts = written(&program, 0x1_425B_51D3, code, [6, 16, 26, 36, 46, 73, 83]);
    let goal = loads(&program, 0x1_4265_3A39, "c5e25905????????c5fa1183b40200008b87ac0c0000", [8]);
    let (Some(starts), Some([goal])) = (starts, goal) else {
        return Err("the numbers of the eye adaptation in the exe".into());
    };
    let globals = Document::read(game, GLOBALS).map_err(|missing| missing.join(", "))?;
    let most =
        globals.number("eyeadaptionmaxexposure").ok_or("EyeAdaptionMaxExposure in globals.xml")?;
    let [darkest, brightest, skip_dark, skip_bright, least, speed_up, speed_down] =
        starts.map(float);
    let number = |file: &str, pattern: &str| {
        let text = String::from_utf8_lossy(&game.bytes(file)?).into_owned();
        find(&words(&text), pattern).ok_or_else(|| format!("in {file}: {pattern}"))
    };
    let bins = number(SIZES, "define HISTOGRAM_NUM_BINS #")?[0] as usize;
    let weights = number(DEFINES, "define LUMINANCE_CHANNEL_WEIGHTS float3 ( # , # , # )")?;
    let pace = number(
        EFFECT,
        "float fac = ( 1.0 - exp ( - # * ( diff - # ) * cRealTimer . y * adaptSpeed ) )",
    )?;
    let (Ok(weights), Ok(pace), true) = (weights.try_into(), pace.try_into(), bins > 0) else {
        return Err("the numbers of the eye adaptation in the shaders".into());
    };
    Ok(Eye {
        darkest,
        brightest,
        skip_dark,
        skip_bright,
        least,
        most,
        speed_up,
        speed_down,
        goal,
        bins,
        weights,
        pace,
    })
}

impl Eye {
    /// How far to brighten a picture of these linear *colors* (csCalculateExposure).
    pub fn wanted(&self, colors: impl Iterator<Item = [f64; 3]>) -> f64 {
        self.capped(self.direct(colors))
    }

    /// What the eye goes to when it would go to *direct*: never past `most`.
    pub fn capped(&self, direct: f64) -> f64 {
        direct.min(self.most).max(self.least)
    }

    /// The same without the upper limit (cExposureBuffer[6]): what has no light of its own, as a
    /// blueprint or the build grid, is divided by it (GetUnshadedExposureFactor).
    pub fn direct(&self, colors: impl Iterator<Item = [f64; 3]>) -> f64 {
        let span = self.brightest - self.darkest;
        let mut bins = vec![0_i64; self.bins];
        for color in colors {
            let light = (0..3).map(|at| color[at] * self.weights[at]).sum::<f64>();
            let share = if light > 0.0 { (light.log2() - self.darkest) / span } else { 0.0 };
            bins[((self.bins as f64 * share.clamp(0.0, 1.0)) as usize).min(self.bins - 1)] += 1;
        }
        let all = bins.iter().sum::<i64>() as f64;
        let mut skip = (all * self.skip_dark).round_ties_even() as i64;
        let mut room = (all * self.skip_bright).round_ties_even() as i64;
        let (mut total, mut used) = (0.0, 0);
        for (at, &count) in bins.iter().enumerate() {
            let dark = count.min(skip);
            skip -= dark;
            room -= dark;
            let count = (count - dark).min(room);
            room -= count;
            used += count;
            total += (self.darkest + (at as f64 + 0.5) * span / self.bins as f64) * count as f64;
        }
        if used == 0 {
            return self.least;
        }
        (self.goal / (total / used as f64).exp2()).max(self.least)
    }

    /// The same some *seconds* after it was *last*, on its way to *goal*.
    pub fn step(&self, last: f64, goal: f64, seconds: f64) -> f64 {
        let speed = if goal > last { self.speed_down } else { self.speed_up };
        let apart = (goal / last).max(last / goal);
        let [fast, near] = self.pace;
        last + (goal - last) * (1.0 - (-fast * (apart - near) * seconds * speed).exp())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: Eye = Eye {
        darkest: -6.0,
        brightest: 4.0,
        skip_dark: 0.2,
        skip_bright: 0.9,
        least: 1.0,
        most: 5.0,
        speed_up: 1.0,
        speed_down: 0.8,
        goal: 0.25,
        bins: 64,
        weights: [0.299, 0.587, 0.114],
        pace: [0.6, 0.7],
    };

    /// Only where the game is installed.
    #[test]
    fn the_shaders_say_how_it_is_measured() {
        let folder = "C:/Program Files (x86)/Steam/steamapps/common/Anno 117 - Pax Romana";
        let Ok(game) = Game::open(folder.as_ref()) else { return };
        let own = read(&game).unwrap();
        assert_eq!((own.bins, own.weights, own.pace), (EYE.bins, EYE.weights, EYE.pace));
    }

    #[test]
    fn dark_pictures_are_brightened_up_to_the_limit() {
        let grey = |light: f64| EYE.wanted(std::iter::repeat_n([light; 3], 100));
        assert_eq!((grey(1.0), grey(0.001), grey(0.0)), (1.0, 5.0, 5.0));
        assert!((2.0..3.2).contains(&grey(0.1)));
        assert_eq!(EYE.wanted(std::iter::empty()), 1.0);
        let direct = |light: f64| EYE.direct(std::iter::repeat_n([light; 3], 100));
        assert_eq!((direct(1.0), direct(0.1)), (grey(1.0), grey(0.1)));
        assert!(direct(0.001) > 5.0, "what has no light knows no upper limit");
    }

    #[test]
    fn the_darkest_and_the_brightest_do_not_count() {
        let mixed = |dark: usize, bright: usize| {
            let own = [(0.0001, dark), (0.1, 80), (9.0, bright)];
            EYE.wanted(
                own.into_iter().flat_map(|(light, count)| std::iter::repeat_n([light; 3], count)),
            )
        };
        assert_eq!(mixed(10, 10), mixed(20, 0));
        assert!(mixed(10, 30) < mixed(10, 10));
    }

    #[test]
    fn it_goes_to_its_goal_with_time() {
        let up = EYE.step(1.0, 4.0, 0.5);
        assert!(1.0 < up && up < EYE.step(1.0, 4.0, 1.0));
        assert!((EYE.step(4.0, 1.0, 60.0) - 1.0).abs() < 1e-6);
        assert_eq!((EYE.step(2.0, 2.0, 1.0), EYE.step(2.0, 3.0, 0.0)), (2.0, 2.0));
    }
}
