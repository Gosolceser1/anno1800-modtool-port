//! How far from the camera the people, animals and carts at a building are seen: each goes at a distance of its own.
//!
//! PROVEN for each game in its own exe, with the same result. Anno 1800: 0x141864f40 (the share), 0x140ed4fb0 (the
//! steps), 0x140d560a0 (the distance). Anno 117: 0x143e2e500, 0x143c2da90, 0x143724240. The distance is that to the
//! box of the building, squared, with the factor of the camera, so all at one building have the same one. The end of
//! each lies between `ClipDistanceMin` and `ClipDistanceMax`, at one of 37 steps by its address in memory (here by
//! lot); over the last `FadeRange` its share falls to 0. While the share is at least 0.8 it comes, else it goes, by
//! 30 of 255 at each tick. Who is always visible has the distances of a `HugeVehicle`.
use super::assets::Assets;
use super::numbers::ReachNumbers;
use crate::cfg::Node;
use crate::game::Which;
use crate::quality;

/// The kinds of the dataset FeedbackSizeCategory, as the tags of `ClippingInfos` name them, and the levels.
const KINDS: [&str; 4] = ["smallanimal", "person", "vehicle", "hugevehicle"];
const LEVELS: [&str; 5] = ["low", "medium", "high", "veryhigh", "ultrahigh"];

/// Until where somebody is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// The squared distance up to which they come,
    seen_to: f64,
    /// and how long they take to come or go.
    pub seconds: f64,
}

impl Reach {
    /// Whether they are seen from so *far*, squared and with the factor of the camera.
    pub fn is_seen(&self, far: f64) -> bool {
        far <= self.seen_to
    }
}

/// The distances of one kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Clip {
    fades: f64,
    least: f64,
    most: f64,
}

/// Of each of `KINDS`, at each of `LEVELS`.
pub(super) type Clips = [[Option<Clip>; KINDS.len()]; LEVELS.len()];

/// *asked*: the texts that say it, assets.xml before properties.xml. What one leaves out, the next one says, each
/// number by itself (0x142908870 of Anno 117, 0x142066c90 of Anno 1800).
pub(super) fn clips(asked: &[Node]) -> Clips {
    LEVELS.map(|level| {
        KINDS.map(|kind| {
            let number = |path: &[&str], name: &str| {
                let own = |all: &Node| {
                    path.iter().try_fold(all, |own, part| own.child(part))?.number(name)
                };
                asked.iter().find_map(own)
            };
            let distance = |name: &str| number(&[kind, "clipdistances", level], name);
            Some(Clip {
                fades: number(&[kind], "faderange")?,
                least: distance("clipdistancemin")?,
                most: distance("clipdistancemax")?,
            })
        })
    })
}

/// The level of ViewDistance that counts now. The games take the first one for a level that they do not have
/// (0x14f677d44 of Anno 1800, 0x150cd494a of Anno 117).
fn level(which: Which) -> usize {
    let own = quality::level(which, "ViewDistance").unwrap_or(LEVELS.len() - 1);
    if own < LEVELS.len() { own } else { 0 }
}

impl Clip {
    fn reach(&self, lot: u32, numbers: &ReachNumbers) -> Reach {
        let share = f64::from((lot & numbers.mask) % numbers.parts) / f64::from(numbers.parts);
        let end = self.least * (1.0 - share) + self.most * share;
        let (end, from) = (end * end, (end - self.fades).powi(2));
        Reach { seen_to: from + (1.0 - numbers.whole) * (end - from), seconds: numbers.seconds }
    }
}

impl Assets {
    /// None: NOT FOUND, they are seen from everywhere. *lot*: any number, always the same for the same person.
    pub fn reach(
        &self,
        which: Which,
        (unit, is_always): (i64, bool),
        lot: u32,
        numbers: &ReachNumbers,
    ) -> Option<Reach> {
        // An actor whose asset is not there is a person (1: 0x140ed7b8d of Anno 1800, 0x143c31665 of Anno 117).
        let own = self.size_category(unit).to_lowercase();
        let kind =
            if is_always { 3 } else { KINDS.iter().position(|&kind| kind == own).unwrap_or(1) };
        Some(self.clips[level(which)][kind]?.reach(lot, numbers))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NUMBERS: ReachNumbers = ReachNumbers { mask: 0xFFF, parts: 4, whole: 0.8, seconds: 1.0 };

    #[test]
    fn each_goes_at_a_distance_of_its_own() {
        let own = Clip { fades: 3.0, least: 100.0, most: 110.0 };
        let ends: Vec<f64> = (0..4).map(|lot| own.reach(lot, &NUMBERS).seen_to.sqrt()).collect();
        assert!(ends.is_sorted_by(|a, b| a < b) && ends[0] > 97.0 && ends[3] < 107.5, "{ends:?}");
        assert!(
            own.reach(0, &NUMBERS).is_seen(97.0 * 97.0) && !own.reach(0, &NUMBERS).is_seen(1e4)
        );
    }

    #[test]
    fn what_a_level_leaves_out_another_text_says() {
        let first = Node::read(
            "<A><Person><ClipDistances><UltraHigh><ClipDistanceMax>9</ClipDistanceMax></UltraHigh>\
            </ClipDistances></Person></A>",
        );
        let usual = Node::read(
            "<A><Person><FadeRange>2</FadeRange><ClipDistances><UltraHigh><ClipDistanceMin>5</ClipDistanceMin>\
            <ClipDistanceMax>7</ClipDistanceMax></UltraHigh></ClipDistances></Person></A>",
        );
        let found = clips(&[first, usual].map(|own| own.child("a").cloned().unwrap_or(own)));
        assert_eq!(found[4][1], Some(Clip { fades: 2.0, least: 5.0, most: 9.0 }));
        assert_eq!((found[4][0], found[3][1]), (None, None));
    }

    /// ANNO_GAMES: folders of games, `;` between them. How many of a crowd are seen from where.
    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn a_crowd_thins_out() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = crate::game::Game::open(std::path::Path::new(folder)).unwrap();
            let people = super::super::People::read(&game, 1).unwrap();
            println!("{:?}: {:?}", game.which, people.numbers.reach);
            for (level, own) in LEVELS.iter().zip(&people.assets.clips) {
                println!(
                    "  {level}: {:?}",
                    own.map(|own| own.map(|own| [own.fades, own.least, own.most]))
                );
                assert!(own.iter().all(Option::is_some), "{level}");
            }
            let cfg = match game.which {
                Which::Anno1800 => {
                    "data/dlc09/graphics/buildings/public/monument_05/monument_05_01.cfg"
                }
                Which::Anno117 => {
                    "data/base/graphics/roman/buildings/public/theatre/theatre_01.cfg"
                }
            };
            let asked = super::super::Asked { state: None, ground: 0.0 };
            let all = people.on(cfg, &asked, &game).unwrap().actors;
            let reaches =
                all.iter().enumerate().map(|(lot, own)| people.reach(own, 7 * lot as u32).unwrap());
            let reaches: Vec<Reach> = reaches.collect();
            for far in [10.0, 60.0, 90.0, 96.0, 98.0, 100.0, 102.0, 104.0, 106.0, 108.0, 110.0] {
                let seen = reaches.iter().filter(|own| own.is_seen(far * far)).count();
                println!("  {far} m: {seen} of {}", all.len());
            }
        }
    }
}
