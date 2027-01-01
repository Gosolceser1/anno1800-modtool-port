//! The wind of a session of either game: a heading that turns now and then, and a strength. Each game has its own
//! numbers and its own gust; the twin of app/weather.py, weather_1800.py and weather_117.py, where the proof is.
//!
//! OPEN: what events of a running game add to its strength.
use crate::game::{Game, Which};
use crate::operands::{float, loads, written};
use crate::program::Program;

/// When and how far it turns: milliseconds and degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turning {
    /// The first turn comes after so long, each other between those two after the one before.
    pub first: Option<i64>,
    pub waits: [i64; 2],
    pub blend: i64,
    pub most: f64,
}

/// The numbers of the tags in *text*, if all are there.
fn numbers<const N: usize>(text: &str, tags: [&str; N]) -> Option<[f64; N]> {
    let one = |tag: &str| {
        let rest = text.split_once(&format!("<{tag}>"))?.1;
        rest.split('<').next()?.trim().parse::<f64>().ok()
    };
    let found = tags.map(one);
    found.iter().all(Option::is_some).then(|| found.map(Option::unwrap_or_default))
}

fn inside<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let rest = text.split_once(&format!("<{tag}>"))?.1;
    rest.split_once(&format!("</{tag}>")).map(|own| own.0)
}

impl Turning {
    /// Anno 1800: from the WeatherFeature asset of assets.xml.
    pub fn of_1800(asset: &str) -> Option<Self> {
        let own = inside(inside(asset, "Default")?, "Wind")?;
        let tags = [
            "ChangeInterval",
            "ChangeIntervalRandomDeviation",
            "BlendInterval",
            "MaxDirectionChange",
        ];
        let [every, more, blend, most] = numbers(own, tags)?;
        let waits = [every - more, every + more].map(|own| own as i64);
        Some(Self { first: None, waits, blend: blend as i64, most })
    }

    /// Anno 117: from the first WindFeature of properties.xml that has them.
    pub fn of_117(properties: &str) -> Option<Self> {
        let one = |rest: &str| {
            let own = rest.split_once("</WindFeature>")?.0;
            let tags = ["ChangeAfter_Min", "ChangeAfter_Max", "BlendDuration", "MaxAngleChange"];
            let [least, longest, blend, most] = numbers(own, tags)?;
            let waits = [least as i64, longest as i64];
            Some(Self { first: Some((waits[0] + waits[1]) / 2), waits, blend: blend as i64, most })
        };
        properties.split("<WindFeature>").skip(1).find_map(one)
    }
}

#[derive(Clone, Copy, Debug)]
enum Gust {
    /// 0x141e73e00; the strength 0x141e73f10.
    Anno1800 {
        clock: f64,
        around: f64,
        sine: f64,
        cosine: f64,
        slow: f64,
        gust: f64,
        least: f64,
        most: f64,
    },
    /// 0x142570df0; the strength 0x142572300.
    Anno117 { clock: f64, around: f64, pace: f64, half: f64, reach: f64, one: f64, most: f64 },
}

/// The numbers of a game's exe.
#[derive(Clone, Copy, Debug)]
pub struct WindRules {
    gust: Gust,
    circle: f64,
    degree: f64,
    /// The strongest wind that particles take.
    pub limit: f64,
}

impl WindRules {
    /// None: NOT FOUND, and there is no wind.
    pub fn read(game: &Game) -> Option<Self> {
        let program = Program::open(&game.exe()).ok()?;
        match game.which {
            Which::Anno1800 => rules_1800(&program),
            Which::Anno117 => rules_117(&program),
        }
    }

    fn strength(&self, seconds: f64, ambient: f64) -> f64 {
        let ms = seconds.max(0.0) * 1000.0;
        match self.gust {
            Gust::Anno1800 { clock, around, sine, cosine, slow, gust, least, most } => {
                let t = ms / clock % around;
                let own =
                    (t * sine).sin() * (t * cosine).cos() - ((t * slow).cos() * (t * slow)).sin();
                (ambient + own * gust).max(least).min(most)
            }
            Gust::Anno117 { clock, around, pace, half, reach, one, most } => {
                let u = ms / clock % around * pace;
                (((u - u.sin() * half).sin() * reach + one) * ambient).max(0.0).min(most)
            }
        }
    }
}

/// How strong the wind is from second 0 on, for what cannot work it out itself, as a file. A whole round of the gusts of
/// both games takes more than an hour and a half.
#[derive(Clone, Debug, PartialEq)]
pub struct Course {
    /// Seconds between two numbers.
    pub every: f64,
    pub strength: Vec<f64>,
    /// `Wind::blown` of a wind that keeps its direction: how far.
    pub blown: Vec<f64>,
}

impl WindRules {
    /// *many* numbers after the first one, *every* so many seconds.
    pub fn course(&self, ambient: f64, every: f64, many: usize) -> Course {
        let at = |number: usize| self.strength(number as f64 * every, ambient);
        let strength: Vec<f64> = (0..=many).map(at).collect();
        let mut blown = vec![0.0];
        for two in strength.windows(2) {
            blown.push(blown[blown.len() - 1] + (two[0] + two[1]) / 2.0 * every);
        }
        Course { every, strength, blown }
    }
}

fn rules_1800(program: &Program) -> Option<WindRules> {
    let one = |address: u64, code: &str| {
        loads(program, address, &format!("{code}????????"), [code.len() / 2 + 4]).map(|own| own[0])
    };
    Some(WindRules {
        gust: Gust::Anno1800 {
            clock: one(0x1_41E7_3E39, "f30f5e05")?,
            around: one(0x1_41E7_3E22, "f30f100d")?,
            sine: one(0x1_41E7_3E70, "f30f5905")?,
            cosine: one(0x1_41E7_3E8A, "f3440f590d")?,
            slow: one(0x1_41E7_3E78, "f30f5935")?,
            gust: one(0x1_41E7_3EBD, "f30f593d")?,
            least: one(0x1_41E7_3F5A, "f30f1005")?,
            most: one(0x1_41E7_3F7E, "f30f1005")?,
        },
        circle: one(0x1_468C_6E16, "f30f1035")?,
        degree: one(0x1_468C_6E89, "f30f5915")?,
        limit: one(0x1_41D9_91C9, "f30f5d05")?,
    })
}

fn rules_117(program: &Program) -> Option<WindRules> {
    const ANY: &str = "????????";
    let wave = format!(
        "c5fa100d{ANY}8983{ANY}c5f857c0488b85{ANY}8b88{ANY}898b{ANY}488b85{ANY}8b48??c4e1fa2ac1c5fa5e05{ANY}e8{ANY}\
         c5fa590d{ANY}c57a1005{ANY}c7433c0000000048b90000000040000000488b05{ANY}488588{ANY}7552c5f2597348c5f828c6e8{ANY}\
         c4c17a59c8c5ca5cc1e8{ANY}c5fa597b44c5fa1005{ANY}e8{ANY}c4c17a59f0c5fa1005{ANY}e8{ANY}c5ca59c8c4c17258d0c5c259da\
         c5fa115b3c"
    );
    let [around, clock, speed, half, first, second] =
        loads(program, 0x1_4257_1FEF, &wave, [8, 60, 73, 81, 155, 173])?;
    let limits = format!(
        "c5fa104f3cc5f2580d{ANY}c5fa117f54c5fa114758c5f25993{ANY}c5ea585f40c5d857e4c5f82fe3c5f828e87606c5e057dbeb13\
         c5fa100d{ANY}"
    );
    let [one, most] = loads(program, 0x1_4257_349F, &limits, [13, 64])?;
    let turn = format!(
        "c5f8297424??c5fa5935{ANY}e8{ANY}c5c8570d{ANY}c5f828d6488bcf4c63f0e8{ANY}807e2800488bbc24{ANY}7504c6462801\
         c5fa104e38c5fa1035{ANY}"
    );
    let [degree, circle] = loads(program, 0x1_43BF_C949, &turn, [14, 73])?;
    let made = format!("48c74754{ANY}c74744{ANY}c74748{ANY}48c7475c{ANY}");
    let [reach, pace] = written(program, 0x1_4257_124F, &made, [11, 18])?.map(float);
    let share = format!("c5fa104050c5f25997f4000000c5fa5d05{ANY}c5ea59c8c4c17a114f78");
    let [limit] = loads(program, 0x1_425A_4358, &share, [21])?;
    let reach = reach * (first.sin() * half * second.sin() + half);
    let gust = Gust::Anno117 { clock, around, pace: speed * pace, half, reach, one, most };
    Some(WindRules { gust, circle, degree, limit })
}

/// The wind of one session.
#[derive(Clone, Debug)]
pub struct Wind {
    pub rules: WindRules,
    turning: Option<Turning>,
    /// WindStrength of the light document.
    ambient: f64,
    first: f64,
    /// Milliseconds.
    next: Option<f64>,
    /// Start, end, heading before, change.
    turns: Vec<[f64; 4]>,
    seed: u64,
    /// How far it has blown after each whole `STEP`.
    blown: Vec<[f64; 2]>,
}

/// Seconds: how finely the way of the wind is added up. The games do it each frame. Not a value of a game.
const STEP: f64 = 1.0;

impl Wind {
    /// *seed*: what its headings are drawn from. *turning*: None: it keeps its first heading.
    pub fn new(rules: WindRules, turning: Option<Turning>, ambient: f64, seed: u64) -> Self {
        let mut own = Self {
            rules,
            turning,
            ambient,
            first: 0.0,
            next: None,
            turns: Vec::new(),
            seed,
            blown: vec![[0.0; 2]],
        };
        own.first = own.draw() * rules.circle;
        own.next = own.after(0.0, true);
        own
    }

    /// It blows to *degrees* and never turns, from x (0) to z (90) of the game: for a check, no rule of a game.
    pub fn held(mut self, degrees: f64) -> Self {
        self.first = (degrees * self.rules.degree).rem_euclid(self.rules.circle);
        (self.turning, self.next) = (None, None);
        self
    }

    /// 0 to 1.
    fn draw(&mut self) -> f64 {
        self.seed = self.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut own = self.seed;
        own = (own ^ (own >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        own = (own ^ (own >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((own ^ (own >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn after(&mut self, now: f64, is_first: bool) -> Option<f64> {
        let own = self.turning?;
        let [least, longest] = own.waits.map(|own| own as f64);
        let drawn = least + (self.draw() * (longest - least + 1.0)).floor();
        let wait = own.first.filter(|_| is_first).map_or(drawn, |own| own as f64);
        (wait > 0.0).then_some(now + wait)
    }

    fn heading(&self, now: f64) -> f64 {
        let turn = self.turns.iter().rev().find(|own| own[0] <= now);
        turn.map_or(self.first, |&[start, end, before, change]| {
            let share = if end > start { ((now - start) / (end - start)).min(1.0) } else { 1.0 };
            (before + change * share).rem_euclid(self.rules.circle)
        })
    }

    /// The way it blows to, x and z of the game, and how strong it is.
    pub fn at(&mut self, seconds: f64) -> ([f64; 2], f64) {
        let now = seconds.max(0.0) * 1000.0;
        while let Some((start, turning)) = self.next.filter(|own| *own <= now).zip(self.turning) {
            let circle = self.rules.circle;
            let before = self.heading(start);
            let change = (self.draw() * 2.0 - 1.0) * turning.most * self.rules.degree;
            let change = change.rem_euclid(circle);
            let change = if change < circle / 2.0 { change } else { change - circle };
            self.turns.push([start, start + turning.blend as f64, before, change]);
            self.next = self.after(start, false);
        }
        let angle = self.heading(now);
        ([angle.cos(), angle.sin()], self.rules.strength(seconds, self.ambient))
    }

    /// Its direction times its strength, added up since second 0 (cAccumulatedWind; 0x141e67fe1 to 0x141e68084 in Anno
    /// 1800, 0x14256459c to 0x1425645c4 in Anno 117).
    pub fn blown(&mut self, seconds: f64) -> [f64; 2] {
        let seconds = seconds.max(0.0);
        let whole = (seconds / STEP) as usize;
        while self.blown.len() <= whole {
            let last = self.blown.len() - 1;
            let next = self.further(self.blown[last], last as f64 * STEP, STEP);
            self.blown.push(next);
        }
        let start = whole as f64 * STEP;
        self.further(self.blown[whole], start, seconds - start)
    }

    fn further(&mut self, way: [f64; 2], start: f64, span: f64) -> [f64; 2] {
        let ([x, z], strong) = self.at(start + span / 2.0);
        [way[0] + x * strong * span, way[1] + z * strong * span]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: WindRules = WindRules {
        gust: Gust::Anno117 {
            clock: 1.0,
            around: 100.0,
            pace: 0.0,
            half: 0.5,
            reach: 1.0,
            one: 1.0,
            most: 1.5,
        },
        circle: 6.0,
        degree: 0.01,
        limit: 2.0,
    };

    #[test]
    fn a_course_of_gusts_is_that_of_the_wind() {
        let Gust::Anno117 { around, half, reach, one, most, .. } = RULES.gust else { panic!() };
        let gust = Gust::Anno117 { clock: 1000.0, around, pace: 0.7, half, reach, one, most };
        let rules = WindRules { gust, ..RULES };
        let own = rules.course(1.0, 0.25, 400);
        assert_eq!((own.strength.len(), own.blown.len()), (401, 401));
        let mut wind = Wind::new(rules, None, 1.0, 1).held(0.0);
        for number in [0, 4, 77, 399] {
            let seconds = number as f64 * own.every;
            assert!((own.strength[number] - wind.at(seconds).1).abs() < 1e-9);
            // `Wind::blown` adds up by whole seconds: too coarse for these quick gusts.
            let fine = |step: usize| wind.at((step as f64 + 0.5) / 1000.0).1 / 1000.0;
            let blown: f64 = (0..number * 250).map(fine).sum();
            assert!((own.blown[number] - blown).abs() < 0.01, "{} {blown}", own.blown[number]);
        }
    }

    #[test]
    fn each_game_says_when_it_turns() {
        let own = "<Default><Wind><ChangeInterval>90</ChangeInterval><ChangeIntervalRandomDeviation>30\
                   </ChangeIntervalRandomDeviation><BlendInterval>12</BlendInterval><MaxDirectionChange>45\
                   </MaxDirectionChange></Wind></Default>";
        let wanted = Turning { first: None, waits: [60, 120], blend: 12, most: 45.0 };
        assert_eq!(Turning::of_1800(own), Some(wanted));
        let own = "<WindFeature></WindFeature><WindFeature><ChangeAfter_Min>10</ChangeAfter_Min><ChangeAfter_Max>30\
                   </ChangeAfter_Max><BlendDuration>5</BlendDuration><MaxAngleChange>90</MaxAngleChange></WindFeature>";
        let wanted = Turning { first: Some(20), waits: [10, 30], blend: 5, most: 90.0 };
        assert_eq!(Turning::of_117(own), Some(wanted));
    }

    #[test]
    fn it_turns_without_a_jump_and_not_too_far() {
        let turning = Turning { first: Some(1000), waits: [1000, 2000], blend: 500, most: 90.0 };
        let mut own = Wind::new(RULES, Some(turning), 1.0, 7);
        let mut last = own.at(0.0).0;
        for step in 1..20_000 {
            let now = own.at(f64::from(step) * 0.001).0;
            assert!((now[0] - last[0]).hypot(now[1] - last[1]) < 0.003);
            last = now;
        }
        assert!(own.turns.len() > 8 && own.turns.iter().all(|own| own[3].abs() <= 0.9));
        let mut still = Wind::new(RULES, None, 9.0, 7);
        assert_eq!(still.at(5.0).0, still.at(5e4).0);
        assert_eq!(still.at(5.0).1, 1.5);
        let mut held = Wind::new(RULES, Some(turning), 1.0, 7).held(0.0);
        assert_eq!((held.at(0.0).0, held.at(5e4).0), ([1.0, 0.0], [1.0, 0.0]));
    }
}
