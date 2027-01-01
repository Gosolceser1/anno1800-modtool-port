//! How bright, colourful, busy, shiny and rough the materials of a mod are, beside those of the
//! game's buildings that are most like them. This is the viewer's own, and no rule of a game.
//!
//! A bright wall must not be compared with bright pictures only, or every one would fit. So the
//! `KIN` pictures most like it are found without its brightness, its strength of colour and its
//! contrast: by its hues, and by how fine its pattern is. Then these three are compared. A value
//! outside of all that the kin have stands out. The same kin are asked for what the other two
//! pictures say. Which channel says what is read in the shader source that each game ships:
//! model_common.fxh takes the normal from red and green (`2 v - 1`) and adds up the alpha as gloss,
//! times `cGlossinessFactor`; functions_pbr.fxh takes the metal from the red of the metal map
//! (read in both games, 2026-12-29).
//! How often that happens to the game's own pictures
//! among each other is counted, too (`Judged::alarms`).
use std::collections::{BTreeSet, HashMap, HashSet};

use crate::game::Game;
use crate::material::Material;
use crate::style_kept::keeps;
use crate::style_work::{Failed, each};

/// So many of the game's pictures are the kin of one. Our own choice: of chance alone one of twenty
/// lies outside of what forty others have.
const KIN: usize = 40;
/// What lies outside by less than this part of the way from the middle of the kin to that end does
/// not stand out. Our own choice, by the games' own buildings (`the_games_own_are_judged`): one of
/// Anno 117 has about twenty materials, and each of them is asked for five things.
const CLEAR: f64 = 0.75;
/// The same for the strength of normals, as a factor.
const STEEP: f64 = 2.5;
/// A picture is looked at with so many pixels a side at most.
pub const SIDE: u32 = 128;
/// Hues are sorted into so many parts of the circle, and one more for grey.
const HUES: usize = 8;
/// Weaker colours are grey, and from twice as strong on they are none: a difference that one
/// hardly sees (CIE Lab).
const GREY: f64 = 5.0;
/// So many steps from the finest pattern to the coarsest.
const STEPS: usize = 5;
/// A side with fewer pixels says nothing of a pattern. A long narrow picture gets no smaller than
/// one pixel across: the coarser steps are then empty.
const LEAST: usize = 8;

/// Unpacks a picture of the game to its width and its pixels, at most `SIDE` a side.
pub type Unpack<'a> = &'a (dyn Fn(&[u8]) -> Option<(usize, Vec<[u8; 4]>)> + Sync);

pub const MEASURES: [&str; 6] =
    ["brightness", "contrast", "strength of colour", "shine", "metal", "strength of its normals"];
/// That of `MEASURES` which is only told. Whether a thing is of metal cannot be seen by its hues: the
/// games' own lamps and glasses stood out in every second building.
pub const TOLD: usize = 4;
/// The first of them are of the picture of colours itself.
const OF_COLOUR: usize = 3;

/// The pictures of a material.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Paint {
    pub effect: String,
    pub diffuse: String,
    pub normal: Option<String>,
    pub metallic: Option<String>,
    /// `cGlossinessFactor` in parts of 1000; None: it could not be read.
    pub gloss: Option<i64>,
}
keeps!(Paint { effect, diffuse, normal, metallic, gloss });

impl Paint {
    /// None: the material has no picture of colours.
    pub fn of(own: &Material) -> Option<Self> {
        Some(Self {
            effect: own.effect.rsplit('/').next().unwrap_or(&own.effect).into(),
            diffuse: own.diffuse.clone()?,
            normal: own.normal.clone(),
            metallic: own.metallic.clone(),
            gloss: own.surface.gloss_factor.map(|own| (own * 1000.0).round() as i64),
        })
    }
}

/// What the other two pictures say as means, from 0 to 1: the alpha, the red, and how far a normal
/// leans, which is the length of its red and green as `2 v - 1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Means {
    alpha: f64,
    red: f64,
    lean: f64,
}
keeps!(Means { alpha, red, lean });

impl Means {
    fn of(pixels: &[[u8; 4]]) -> Self {
        let mean = |of: &dyn Fn(&[u8; 4]) -> f64| {
            pixels.iter().map(of).sum::<f64>() / pixels.len().max(1) as f64
        };
        let part = |own: u8| f64::from(own) / 255.0;
        let side = |own: u8| 2.0 * part(own) - 1.0;
        Self {
            alpha: mean(&|own| part(own[3])),
            red: mean(&|own| part(own[0])),
            lean: mean(&|own| side(own[0]).hypot(side(own[1])).min(1.0)),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// `MEASURES`, each from 0 to about 100. None: the material has no such picture.
    pub own: [Option<f64>; 6],
    /// What makes it like another.
    kin: Vec<f64>,
}
keeps!(Look { own, kin });

/// What a picture says: its look, None where it is too small, and its means.
pub(crate) type Seen = (Option<Look>, Means);

/// The pictures of a game that were looked at, and the `alarms` of those that were compared.
pub(crate) type Kept = (Vec<(String, Seen)>, Vec<(Vec<Paint>, [usize; 6])>);

/// CIE L*, a*, b* of a stored colour: sRGB, white D65.
fn lab(pixel: [u8; 4]) -> [f64; 3] {
    let [r, g, b] = [0, 1, 2].map(|at| {
        let own = f64::from(pixel[at]) / 255.0;
        if own <= 0.04045 { own / 12.92 } else { ((own + 0.055) / 1.055).powf(2.4) }
    });
    let bent = |own: f64| {
        if own > 0.008_856 { own.cbrt() } else { 7.787 * own + 16.0 / 116.0 }
    };
    let x = bent((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.9505);
    let y = bent(0.2126 * r + 0.7152 * g + 0.0722 * b);
    let z = bent((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.089);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

fn mean(all: &[f64]) -> f64 {
    all.iter().sum::<f64>() / all.len().max(1) as f64
}

fn variance(all: &[f64]) -> f64 {
    let middle = mean(all);
    all.iter().map(|own| (own - middle).powi(2)).sum::<f64>() / all.len().max(1) as f64
}

/// Half as many each way, each the mean of four.
fn halved(all: &[f64], across: usize) -> (Vec<f64>, usize) {
    let (wide, high) = (across / 2, all.len() / across / 2);
    let at = |x: usize, y: usize| all[y * across + x];
    let one = |x: usize, y: usize| {
        (at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1))
            / 4.0
    };
    ((0..high).flat_map(|y| (0..wide).map(move |x| one(x, y))).collect(), wide)
}

impl Look {
    /// None: it is too small to say anything.
    pub fn of(across: usize, pixels: &[[u8; 4]]) -> Option<Self> {
        if across < LEAST || pixels.len() < across * LEAST {
            return None;
        }
        let all: Vec<[f64; 3]> = pixels.iter().map(|own| lab(*own)).collect();
        let light: Vec<f64> = all.iter().map(|own| own[0]).collect();
        let strength: Vec<f64> = all.iter().map(|own| own[1].hypot(own[2])).collect();
        let mut hues = [0.0; HUES + 1];
        for (own, strength) in all.iter().zip(&strength) {
            let turn = own[2].atan2(own[1]).rem_euclid(std::f64::consts::TAU);
            let part = turn / std::f64::consts::TAU * HUES as f64;
            // Between two parts it counts for both, and a weak colour also as grey: a small
            // difference must stay small.
            let coloured = (strength / GREY - 1.0).clamp(0.0, 1.0) / all.len() as f64;
            let next = part.fract();
            hues[part as usize % HUES] += coloured * (1.0 - next);
            hues[(part as usize + 1) % HUES] += coloured * next;
            hues[HUES] += 1.0 / all.len() as f64 - coloured;
        }
        let whole = variance(&light);
        let mut kin: Vec<f64> = hues.to_vec();
        let (mut level, mut wide, mut left) = (light.clone(), across, whole);
        for _ in 0..STEPS {
            if wide < 2 || level.len() < wide * 2 {
                kin.push(0.0);
                continue;
            }
            (level, wide) = halved(&level, wide);
            let next = variance(&level).min(left);
            // The share of the pattern that is of this size.
            kin.push(if whole > 0.0 { (left - next) / whole } else { 0.0 });
            left = next;
        }
        let own = [mean(&light), whole.sqrt(), mean(&strength)].map(Some);
        Some(Self { own: std::array::from_fn(|at| own.get(at).copied().flatten()), kin })
    }

    fn away(&self, other: &Self) -> f64 {
        self.kin.iter().zip(&other.kin).map(|(own, other)| (own - other).powi(2)).sum()
    }

    /// How different the measures are, too, each as a part of 100.
    fn away_in_all(&self, other: &Self) -> f64 {
        let both = self.own.into_iter().zip(other.own).take(OF_COLOUR);
        let far = both.filter_map(|(own, other)| Some(((own? - other?) / 100.0).powi(2)));
        self.away(other) + far.sum::<f64>()
    }
}

/// A measure of a picture and of its kin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Judged {
    /// Its place in `MEASURES`.
    pub measure: usize,
    pub own: f64,
    /// The least, the middle and the most of its kin.
    pub kin: [f64; 3],
    /// How many pictures of the game lie outside of what their own kin have.
    pub alarms: usize,
}

impl Judged {
    /// Some(false): it stands out with too little; Some(true): with too much.
    pub fn is_more(&self) -> Option<bool> {
        is_more(self.measure, self.own, self.kin)
    }
}

/// One picture of a mod.
#[derive(Clone, Debug, PartialEq)]
pub struct Painted {
    pub file: String,
    pub effect: String,
    /// In the order of `MEASURES`.
    pub measures: [Option<Judged>; 6],
    /// The picture of the game that is most like it by all these numbers, and among how many. It
    /// can show something else: a program does not see what is painted.
    pub nearest: String,
    pub of: usize,
    /// Whether its shader reads `cGlossinessFactor`.
    pub scales_gloss: bool,
}

/// The kin of *own* among *all*, without the one at *but*.
fn kin(own: &Look, all: &[(String, Look)], but: Option<usize>) -> Vec<usize> {
    let mut near: Vec<(f64, usize)> =
        (0..all.len()).filter(|at| Some(*at) != but).map(|at| (own.away(&all[at].1), at)).collect();
    near.sort_by(|one, other| one.0.total_cmp(&other.0).then(one.1.cmp(&other.1)));
    near.into_iter().take(KIN).map(|own| own.1).collect()
}

/// The least, the middle and the most of each measure.
/// None: fewer than half of them have it.
fn ends(kin: &[usize], all: &[(String, Look)]) -> [Option<[f64; 3]>; 6] {
    std::array::from_fn(|measure| {
        let mut own: Vec<f64> = kin.iter().filter_map(|at| all[*at].1.own[measure]).collect();
        own.sort_by(f64::total_cmp);
        (own.len() * 2 >= KIN).then(|| [own[0], own[own.len() / 2], own[own.len() - 1]])
    })
}

/// Whether *own* lies clearly outside of its kin, and on which side.
fn is_more(measure: usize, own: f64, [least, middle, most]: [f64; 3]) -> Option<bool> {
    if measure == OF_COLOUR + 2 {
        // Half as strong is half as steep: that is a matter of how many times.
        return if own * STEEP < least {
            Some(false)
        } else {
            (own > most * STEEP).then_some(true)
        };
    }
    if own < least - (middle - least) * CLEAR {
        return Some(false);
    }
    (own > most + (most - middle) * CLEAR).then_some(true)
}

/// How many of *all* stand out among their own kin, by measure.
fn alarms(all: &[(String, Look)]) -> [usize; 6] {
    let mut found = [0; 6];
    for (at, (_, own)) in all.iter().enumerate() {
        let ends = ends(&kin(own, all, Some(at)), all);
        for measure in 0..found.len() {
            let (Some(ends), Some(own)) = (ends[measure], own.own[measure]) else { continue };
            found[measure] += usize::from(is_more(measure, own, ends).is_some());
        }
    }
    found
}

/// How a material looks; None: its picture of colours could not be read.
fn look(known: &HashMap<String, Option<Seen>>, own: &Paint) -> Option<(String, Look)> {
    let (look, _) = known.get(&own.diffuse)?.as_ref()?;
    let mut look = look.clone()?;
    let means = |own: &Option<String>| Some(known.get(own.as_ref()?)?.as_ref()?.1);
    if let Some(normal) = means(&own.normal) {
        let shine = own.gloss.map(|own| normal.alpha * own as f64 / 1000.0);
        look.own[OF_COLOUR] = shine.map(|own| own.clamp(0.0, 1.0) * 100.0);
        look.own[OF_COLOUR + 2] = Some(normal.lean * 100.0);
    }
    look.own[OF_COLOUR + 1] = means(&own.metallic).map(|own| own.red * 100.0);
    Some((own.diffuse.clone(), look))
}

/// What was read of the pictures of a game, each once.
pub struct Looks<'a> {
    game: &'a Game,
    unpack: Unpack<'a>,
    known: HashMap<String, Option<Seen>>,
    /// The pictures that were compared last with each effect, and their `alarms`.
    alarms: HashMap<Vec<Paint>, [usize; 6]>,
    pub(crate) failed: Failed,
}

impl<'a> Looks<'a> {
    /// *kept*: what was seen of the same game before.
    pub(crate) fn new(game: &'a Game, unpack: Unpack<'a>, (seen, alarms): Kept) -> Self {
        let known = seen.into_iter().map(|(name, own)| (name, Some(own))).collect();
        let alarms = alarms.into_iter().collect();
        Self { game, unpack, known, alarms, failed: Failed::new() }
    }

    pub(crate) fn count(&self) -> usize {
        self.known.values().flatten().count() + self.alarms.len()
    }

    pub(crate) fn kept(&self) -> Kept {
        let all = self.known.iter();
        let seen = all.filter_map(|(name, own)| Some((name.clone(), own.clone()?))).collect();
        (seen, self.alarms.iter().map(|(all, own)| (all.clone(), *own)).collect())
    }

    fn reads<'b>(&mut self, all: impl Iterator<Item = &'b Paint>) {
        let game = self.game;
        let all = all.flat_map(|own| {
            [Some(&own.diffuse), own.normal.as_ref(), own.metallic.as_ref()].into_iter().flatten()
        });
        let left: BTreeSet<&String> = all.filter(|own| !self.known.contains_key(*own)).collect();
        let of = |own: &str| {
            let (across, pixels) = game.bytes(own).ok().and_then(|own| (self.unpack)(&own))?;
            Some((Look::of(across, &pixels), Means::of(&pixels)))
        };
        // A picture of the largest size takes about 20 MB until it is unpacked.
        let found = each(&left, 8, of, &mut self.failed);
        self.known.extend(found);
    }

    /// The *own* materials of a mod beside *others*, those of the game: only those of the same
    /// shader are compared. Then the pictures of the mod that are not compared, each
    /// with why.
    pub fn judged(
        &mut self,
        own: &BTreeSet<Paint>,
        others: &BTreeSet<Paint>,
        games: &mut Looks,
    ) -> (Vec<Painted>, Vec<(String, &'static str)>) {
        let mut left_out = Vec::new();
        if own.is_empty() {
            return (Vec::new(), left_out);
        }
        self.reads(own.iter());
        games.reads(others.iter());
        let mut found = Vec::new();
        let effects: BTreeSet<&String> = own.iter().map(|own| &own.effect).collect();
        for effect in effects {
            let of = |all: &BTreeSet<Paint>, by: &Looks| -> Vec<(Paint, (String, Look))> {
                // One picture of colours counts once, with the first of its materials.
                let mut known = HashSet::new();
                let all = all.iter().filter(|own| own.effect == *effect);
                all.filter(|own| known.insert(&own.diffuse))
                    .filter_map(|own| Some((own.clone(), look(&by.known, own)?)))
                    .collect()
            };
            let unread =
                own.iter().filter(|own| own.effect == *effect && look(&self.known, own).is_none());
            let unread: BTreeSet<&String> = unread.map(|own| &own.diffuse).collect();
            left_out.extend(unread.into_iter().map(|own| (own.clone(), "it cannot be read")));
            let (own, all) = (of(own, self), of(others, games));
            let own: Vec<_> = own.into_iter().map(|own| own.1).collect();
            let (names, all): (Vec<Paint>, Vec<_>) = all.into_iter().unzip();
            if all.len() <= KIN {
                let why = "the game has too few with this shader";
                left_out.extend(own.into_iter().map(|own| (own.0, why)));
                continue;
            }
            if own.is_empty() {
                continue;
            }
            let alarms = *games.alarms.entry(names).or_insert_with(|| alarms(&all));
            for (file, look) in own {
                let ends = ends(&kin(&look, &all, None), &all);
                let far = |one: &&(String, Look)| look.away_in_all(&one.1);
                let first = all.iter().min_by(|one, other| far(one).total_cmp(&far(other)));
                found.push(Painted {
                    file,
                    effect: effect.clone(),
                    measures: std::array::from_fn(|at| {
                        Some(Judged {
                            measure: at,
                            own: look.own[at]?,
                            kin: ends[at]?,
                            alarms: alarms[at],
                        })
                    }),
                    nearest: first.map(|own| own.0.clone()).unwrap_or_default(),
                    of: all.len(),
                    scales_gloss: self.game.shaders().scales_gloss(effect),
                });
            }
        }
        (found, left_out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(color: [u8; 3], other: [u8; 3], wide: usize) -> Look {
        let of = |at: usize| {
            let own =
                if (at % 64 / wide + at / 64 / wide).is_multiple_of(2) { color } else { other };
            [own[0], own[1], own[2], 255]
        };
        Look::of(64, &(0..64 * 64).map(of).collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn a_picture_is_measured() {
        let of = |own: Look| [0, 1, 2].map(|at| own.own[at].unwrap());
        let white = of(plain([255; 3], [255; 3], 1));
        assert!((white[0] - 100.0).abs() < 0.1 && white[1] < 1e-6 && white[2] < 0.1);
        let grey = of(plain([0; 3], [255; 3], 1));
        assert!((grey[0] - 50.0).abs() < 0.1 && (grey[1] - 50.0).abs() < 0.1);
        // The strongest red of sRGB: L* 53, a strength of 105.
        let red = of(plain([255, 0, 0], [255, 0, 0], 1));
        assert!((red[0] - 53.2).abs() < 0.3 && (red[2] - 104.6).abs() < 0.6);
        assert!(Look::of(4, &[[0; 4]; 256]).is_none());
        // A narrow one: 24 by 128.
        assert_eq!(Look::of(24, &[[9; 4]; 24 * 128]).unwrap().kin.len(), HUES + 1 + STEPS);
    }

    #[test]
    fn the_other_pictures_tell_shine_metal_and_normals() {
        // Half of it lies flat and is dull, half leans wholly to one side and shines.
        let normal = Means::of(&[[128, 128, 0, 0], [255, 128, 0, 255]]);
        assert!((normal.alpha - 0.5).abs() < 1e-6 && (normal.lean - 0.5).abs() < 0.01);
        let metal = Means::of(&[[255, 0, 0, 0], [0; 4], [0; 4], [0; 4]]);
        let mut looks = HashMap::new();
        let red = plain([255, 0, 0], [255, 0, 0], 1);
        let known = [("d", (Some(red), metal)), ("n", (None, normal)), ("m", (None, metal))];
        looks.extend(known.map(|(name, own)| (name.to_string(), Some(own))));
        let mut paint = Paint {
            effect: "x.fx".into(),
            diffuse: "d".into(),
            normal: Some("n".into()),
            metallic: Some("m".into()),
            gloss: Some(500),
        };
        let own = look(&looks, &paint).unwrap().1.own;
        assert!((own[3].unwrap() - 25.0).abs() < 1e-6 && (own[4].unwrap() - 25.0).abs() < 1e-6);
        assert!((own[5].unwrap() - 50.0).abs() < 1.0);
        paint.gloss = None;
        paint.metallic = None;
        let own = look(&looks, &paint).unwrap().1.own;
        assert!(own[3].is_none() && own[4].is_none() && own[5].is_some());
    }

    #[test]
    fn kin_are_found_by_hue_and_pattern_and_not_by_brightness() {
        let dark = plain([60, 30, 20], [70, 35, 25], 1);
        let bright = plain([200, 120, 90], [220, 130, 95], 1);
        let coarse = plain([60, 30, 20], [70, 35, 25], 8);
        let blue = plain([20, 30, 60], [25, 35, 70], 1);
        let near = dark.away(&bright);
        assert!(near < 0.1, "{near}");
        assert!(dark.away(&coarse) > 5.0 * near && dark.away(&blue) > 5.0 * near);
    }

    #[test]
    fn what_no_kin_has_stands_out() {
        let of = |at: usize| {
            let own = 60 + at as u8;
            (at.to_string(), plain([own; 3], [own + 10; 3], 1))
        };
        let all: Vec<_> = (0..KIN + 20).map(of).collect();
        let bright = plain([230; 3], [240; 3], 1);
        let own = ends(&kin(&bright, &all, None), &all)[0].unwrap();
        assert!(bright.own[0].unwrap() > own[2] && own[0] < own[1] && own[1] < own[2]);
        assert!(alarms(&all)[0] < all.len());
    }
}
