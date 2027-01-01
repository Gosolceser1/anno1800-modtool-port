//! Anno 1800's light: a local document of ambientsettings with the curves over the day of the global one it names.
//! The twin of the 1800 part of app/game_lighting.py with daytime_1800.py, glow_strength.py and the sun of
//! model_water_1800.py, where it is told how each rule was found; here the numbers that Python had typed for the way of
//! the sun are read from the exe, too.
use std::f64::consts::PI;

use crate::bound_sun::Bound;
use crate::cfg::Node;
use crate::daylight::{Daylight, Document, Moment, NightSprites, Rgb, around, each, sky, unit};
use crate::environment::{Environment, Skies};
use crate::game::{Game, Which};
use crate::operands::loads;
use crate::program::Program;
use crate::shadow::{find, words};

const LOCAL: &str = "data/config/engine/ambientsettings/local/";
const GLOBAL: &str = "data/config/engine/ambientsettings/global/";
const LIGHTING: &str = "data/shaders/include/functions_pbr_lighting.fxh";
const WATER: &str = "data/shaders/include/functions_water.fxh";
const SPRITES: &str = "data/shaders/fx/particle.fx";

/// The parts of a day, all in days (0x141e77c20 sets them, 0x14f9a79e0 uses them).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Clock {
    day_length: f64,
    /// From full night to full day.
    twilight: f64,
    night_length: f64,
    sunrise: f64,
    /// From night to sunrise, and from sunrise to day.
    half: f64,
    /// Full day from here, full night until there.
    day: f64,
    night: f64,
    /// How much of the night is over at midnight.
    midnight: f64,
}

/// The way of the sun over the sky (0x141c719f0).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Path {
    steps: f64,
    round: f64,
    /// So far below the horizon it rises and sets.
    dip: f64,
    quarter: f64,
    /// The light never comes from lower than this; upwards is less than 0.
    lowest: f64,
    /// The variances of a document fade out so far from its hour.
    fade: f64,
}

struct Rules {
    clock: Clock,
    path: Path,
    glow_power: f64,
    /// A whole turn, of which EnvironmentRotation is a share (0x141e79570).
    turn: f64,
    /// Of the blend of the sky's pictures: where the night begins, how fast it comes, and half a day.
    blend: [f64; 3],
}

impl Rules {
    fn read(program: &Program) -> Option<Self> {
        let near = |code: &[u8], at: usize| {
            Some(f64::from(f32::from_le_bytes(*code.get(at..)?.first_chunk()?)))
        };
        // mov dword [rdi + field], number: seven of them.
        let set = "c78758010000????????c78760010000????????c7875c010000????????c78764010000????????\
                   c78768010000????????c7876c010000????????c78770010000????????";
        let (_, set) = program.located(0x141E77D67, set)?;
        let set = |at: usize| near(&set, 10 * at + 6);
        let half_night = loads(program, 0x14F9A7A92, "f30f1005????????0f2fc8762a0f28c8eb25", [8])?;
        // The night's branch; that of the day has the same numbers.
        let angle = "f30f1087004d0000440f28c8f30f5905????????f3440f590d????????f30f5805????????e8????????440f28c0\
                     f3440f5e05????????f3440f5905????????410f28c0e8????????f3440f5c15????????";
        let [steps, round, dip] = loads(program, 0x141C71E3E, angle, [20, 37, 82])?;
        let place = "f3440f590d????????410f28c0e8????????f30f100d????????410f28f4f3410f59c2f30f5805????????";
        let [quarter, lowest] = loads(program, 0x141C71EBD, place, [9, 26])?;
        let [fade] = loads(program, 0x141C71AAB, "f30f1005????????410f28cff3410f5ccd", [8])?;
        let [glow_power] =
            loads(program, 0x141E796D5, "f3440f1005????????f30f104738410f28c8", [9])?;
        let [turn] = loads(program, 0x141E79838, "f30f590d????????f30f58f10f28c6", [8])?;
        let [by_night] = loads(program, 0x141E67D2D, "f3440f1015????????4c8b0d", [9])?;
        let parts = "f30f5c05????????f3410f1090804d0000f30f5c15????????f3410f59c2f30f58d2";
        let [dusk, half] = loads(program, 0x141E67D70, parts, [8, 25])?;
        Some(Self {
            clock: Clock {
                day_length: set(0)?,
                twilight: set(1)?,
                night_length: set(2)?,
                sunrise: set(3)?,
                half: set(4)?,
                day: set(5)?,
                night: set(6)?,
                midnight: half_night[0],
            },
            path: Path { steps, round, dip, quarter: quarter.abs(), lowest, fade },
            glow_power,
            turn,
            blend: [dusk, by_night, half],
        })
    }
}

impl Clock {
    fn moment(&self, fraction: f64) -> Moment {
        let near = fraction.min(1.0 - fraction); // the evening runs as the morning, backwards
        let is_day = near >= self.sunrise;
        let [day_ratio, day_value, night_value] = if near >= self.day {
            [1.0, 1.0, 0.0]
        } else if near <= self.night {
            [0.0, 0.0, 1.0]
        } else {
            [
                (near - self.night) / self.twilight,
                ((near - self.sunrise) / self.half).max(0.0),
                1.0 - ((near - self.night) / self.half).min(1.0),
            ]
        };
        Moment { fraction, is_day, day_ratio, day_value, night_value }
    }

    /// How much of the day or, on the other side of the world, of the night is over.
    fn progress(&self, fraction: f64) -> (f64, bool) {
        if self.sunrise <= fraction && fraction <= 1.0 - self.sunrise {
            return (((fraction - self.sunrise) / self.day_length).clamp(0.0, 1.0), true);
        }
        let own = if fraction > self.sunrise {
            ((fraction - (1.0 - self.sunrise)) / self.night_length).clamp(0.0, self.midnight)
        } else {
            (fraction / self.night_length + self.midnight).clamp(self.midnight, 1.0)
        };
        (own, false)
    }
}

/// Towards the light at a part of the day. *light*: LightDirection, where it shines to at noon. Not *capped*
/// (cLgtDirectionUncapped): neither in steps nor kept above its lowest height.
fn sun(clock: &Clock, path: &Path, light: Rgb, fraction: f64, capped: bool) -> Rgb {
    let light = unit(light);
    let (around, height) = (light[2].atan2(light[0]), light[1].clamp(-1.0, 1.0).asin());
    let (own, is_day) = clock.progress(fraction.rem_euclid(1.0));
    let own = if capped { (own * path.steps + path.round).floor() / path.steps } else { own };
    let (rise, along) = (PI * own).sin_cos();
    let around = around + if is_day { path.quarter } else { -path.quarter } * along;
    let height = rise * (height - path.dip) + path.dip;
    let height = if capped { height.min(path.lowest) } else { height };
    [-around.cos() * height.cos(), -height.sin(), -around.sin() * height.cos()]
}

/// A curve over the day; between its keys the engine blends colours that were multiplied by their strength.
fn curve(document: &Node, tag: &str, at: f64) -> Option<Rgb> {
    let keys = document.find(tag)?.child("array")?.children.iter().map(|key| {
        let strength = key.number("c.a")?;
        let color = [key.number("c.r")?, key.number("c.g")?, key.number("c.b")?];
        Some((key.number("t")?, color.map(|one| one * strength)))
    });
    let keys: Vec<(f64, Rgb)> = keys.collect::<Option<_>>()?;
    let (first, last) = (keys.first()?, keys.last()?);
    if at <= first.0 {
        return Some(first.1);
    }
    let found = keys.windows(2).find(|pair| at <= pair[1].0).map(|pair| {
        let ((start, from), (end, to)) = (pair[0], pair[1]);
        let share = if end > start { (at - start) / (end - start) } else { 0.0 };
        each(|k| from[k] + (to[k] - from[k]) * share)
    });
    Some(found.unwrap_or(last.1))
}

fn text(game: &Game, path: &str) -> String {
    game.bytes(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
}

/// What EnvIrradiance gives where there is no picture of the sky.
fn even_sky(lighting: &str) -> Option<Rgb> {
    let own = words(lighting);
    let start = own.windows(3).position(|at| at == ["float3", "EnvIrradiance", "("])?;
    let end = start + own[start..].iter().position(|word| word == "}")?;
    find(&own[start..end], "return float3 ( # , # , # )")?.try_into().ok()
}

/// Which pictures of the sky light a moment: the first, the one it is blended with, and the share of that. PROVEN:
/// 0x141e79a2c takes noon (0) while the value of the day is over one half, else night (2), and always dawn (1) as the
/// second; 0x141e67d67 to 0x141e67db3 work out cPrefilteredCubeMapLerpFac.
fn cubes([dusk, by_night, half]: [f64; 3], moment: Option<&Moment>) -> (usize, Option<f64>) {
    let Some(moment) = moment else { return (0, None) };
    let first = if moment.day_value > half { 0 } else { 2 };
    let night = ((1.0 - moment.day_ratio - dusk) * by_night).clamp(0.0, 1.0);
    let over = moment.day_value - half;
    let day = (over + over).clamp(0.0, 1.0); // the exe adds it to itself
    (first, Some(1.0 - (night + day)))
}

/// How much a lit sprite and one that adds its light keep in full night.
fn night_sprites(game: &Game) -> Option<[f64; 2]> {
    let own = words(&text(game, SPRITES));
    let lit = find(&own, "timeOfDayFactor = 1.0 - ( cDayNight . y * # * DarkenAtNight ( ) )")?[0];
    let additive =
        find(&own, "timeOfDayFactor = lerp ( 1.0 , # , cDayNight . y * DarkenAtNight ( ) )")?[0];
    Some([lit, additive])
}

/// The mean colour of each side (+x, -x, +y, -y, +z, -z) in the smallest size of a .dds cube of half floats.
fn sides(file: &[u8]) -> Option<[Rgb; 6]> {
    const HALF_FLOATS: u32 = 113; // D3DFMT_A16B16G16R16F
    let number = |at: usize| Some(u32::from_le_bytes(*file.get(at..)?.first_chunk()?));
    if !file.starts_with(b"DDS ") {
        return None;
    }
    let (width, sizes) = (number(16)?, number(28)?.clamp(1, u32::BITS));
    let start = match number(84)? {
        own if own == u32::from_le_bytes(*b"DX10") => 148,
        HALF_FLOATS => 128,
        _ => return None,
    };
    let texels = |size: u32| usize::try_from(u64::from((width >> size).max(1)).pow(2)).ok();
    let whole = (0..sizes).map(texels).sum::<Option<usize>>()?.checked_mul(8)?;
    let count = texels(sizes - 1)?;
    let mut found = [[0.0; 3]; 6];
    for (side, own) in found.iter_mut().enumerate() {
        let end = whole.checked_mul(side + 1)?.checked_add(start)?;
        let last = file.get(end.checked_sub(count * 8)?..end)?;
        for texel in last.as_chunks::<8>().0 {
            for (sum, raw) in own.iter_mut().zip(texel.as_chunks::<2>().0.iter()) {
                *sum += half(u16::from_le_bytes([raw[0], raw[1]])) / count as f64;
            }
        }
    }
    Some(found)
}

/// A number of 16 bits.
fn half(raw: u16) -> f64 {
    let (power, rest) = (i32::from(raw >> 10 & 31), f64::from(raw & 1023) / 1024.0);
    let own = match power {
        0 => rest * 2f64.powi(-14),
        31 if rest == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (1.0 + rest) * 2f64.powi(power - 15),
    };
    if raw >> 15 == 1 { -own } else { own }
}

/// What such a cube shows upwards, level (the mean of four sides) and downwards, blended with a second one.
fn seen([first, second]: [Option<[Rgb; 6]>; 2], share: f64) -> Option<[Rgb; 3]> {
    let mut own = first?;
    for (own, second) in own.iter_mut().zip(second.into_iter().flatten()) {
        *own = each(|k| own[k] + (second[k] - own[k]) * share);
    }
    Some([
        own[2],
        each(|k| [0, 1, 4, 5].iter().map(|&side| own[side][k]).sum::<f64>() / 4.0),
        own[3],
    ])
}

/// The kinds of the sky's pictures, as their tags begin: of the light on dull surfaces and on shining ones.
const KINDS: [&str; 2] = ["diffuse", "specular"];

/// A document of which one asks for one moment after the other: what does not change with the hour is read once.
pub struct Kept {
    rules: Rules,
    /// The exponent of GammaToLinear.
    gamma: f64,
    own: Document,
    curves: Document,
    /// Of the capped sun in that of the water.
    water: Option<f64>,
    bound: Result<Bound, String>,
    lighting: String,
    sprites: Option<[f64; 2]>,
    /// Of each kind, by the number in the tag of its picture.
    sides: [[Option<[Rgb; 6]>; 3]; 2],
}

/// The light of the local document *name*, at a part of the day or at the document's own hour, with its sky. Err: the
/// names of what was not found.
pub fn read(game: &Game, name: &str, at: Option<f64>) -> Result<Daylight, Vec<String>> {
    Kept::open(game, name)?.whole(game, at)
}

impl Kept {
    /// The local document *name*. Err: the names of what was not found.
    pub fn open(game: &Game, name: &str) -> Result<Self, Vec<String>> {
        if game.which != Which::Anno1800 {
            return Err(vec!["a document of Anno 1800".into()]);
        }
        let lacks = |own: &str| vec![own.to_owned()];
        let program = Program::open(&game.exe()).map_err(|error| vec![error])?;
        let rules = Rules::read(&program).ok_or_else(|| lacks("the way of the sun in the exe"))?;
        let gamma = game.shaders().gamma.ok_or_else(|| lacks("the exponent of GammaToLinear"))?;
        let own = Document::read(game, &format!("{LOCAL}{}.xml", name.to_lowercase()))?;
        let global =
            own.root.find("globalname").map_or(String::new(), |own| own.text.to_lowercase());
        let curves = Document::read(game, &format!("{GLOBAL}{global}.xml"))?;
        let water = words(&text(game, WATER));
        let share = find(&water, "- normalize ( cLgtDirectionUncapped + cLgtDirection * # )");
        let one = |kind: &str, number: usize| {
            let path = own.path(&format!("{kind}cubepath{number}"));
            let file =
                Some(path).filter(|own| !own.is_empty()).and_then(|own| game.bytes(&own).ok())?;
            sides(&file)
        };
        let sides = std::thread::scope(|scope| {
            let one = &one;
            let all =
                KINDS.map(|kind| [0, 1, 2].map(|number| scope.spawn(move || one(kind, number))));
            all.map(|own| own.map(|one| one.join().ok().flatten()))
        });
        Ok(Self {
            gamma,
            sides,
            bound: Bound::read(&program, game.which, &own, &water, None),
            water: share.map(|own| own[0]),
            lighting: text(game, LIGHTING),
            sprites: night_sprites(game),
            rules,
            own,
            curves,
        })
    }

    /// Which pictures of the sky light a part of the day.
    pub fn skies(&self, at: Option<f64>) -> Skies {
        let (first, share) =
            cubes(self.rules.blend, at.map(|at| self.rules.clock.moment(at)).as_ref());
        Skies { first, second: 1, share: share.unwrap_or(0.0) }
    }

    /// The paths of those pictures, of dull surfaces and of shining ones.
    pub fn pictures(&self, skies: Skies) -> [[String; 2]; 2] {
        let path = |kind: &str, number: usize| self.own.path(&format!("{kind}cubepath{number}"));
        KINDS.map(|kind| [path(kind, skies.first), path(kind, skies.second)])
    }

    /// One of its three pictures of the sky as it is, for a card that blends them itself. Err: what was not found.
    pub fn picture(&self, game: &Game, number: usize) -> Result<Environment, String> {
        let [even, shining] = self.pictures(Skies { first: number, second: number, share: 0.0 });
        Environment::shipped(game, &even, &shining, 0.0)
    }

    /// The document's own hour, as a part of the day.
    pub fn own_hour(&self) -> Option<f64> {
        self.own.number("time")
    }

    /// The light at a part of the day or at the document's own hour, with its sky. Err: as `at`.
    pub fn whole(&self, game: &Game, at: Option<f64>) -> Result<Daylight, Vec<String>> {
        let mut found = self.at(at)?;
        let skies = self.skies(at);
        let [even, shining] = self.pictures(skies);
        match Environment::shipped(game, &even, &shining, skies.share) {
            Ok(own) => found.environment = Some(own),
            Err(why) => found.without.push(format!("the sky that shines back: {why}")),
        }
        Ok(found)
    }

    /// The same without the pictures of the sky. Err: the names of what was not found.
    pub fn at(&self, at: Option<f64>) -> Result<Daylight, Vec<String>> {
        let lacks = |own: &str| vec![own.to_owned()];
        let (rules, mut own, mut curves) = (&self.rules, self.own.clone(), self.curves.clone());
        let hour = own.need("time");
        let time = at.unwrap_or(hour);
        let moment = at.map(|at| rules.clock.moment(at));
        let varies = if at.is_some() && own.number("timeenabled").is_some_and(|on| on != 0.0) {
            (1.0 - (hour - time).abs() / rules.path.fade).max(0.0)
        } else {
            1.0
        };
        let colors = ["r", "g", "b"];
        let varied =
            [own.need_three("diffusevariance", colors), own.need_three("ambientvariance", colors)];
        let shade = |tag: &str, by: Rgb| {
            let color = curve(&curves.root, tag, time)?;
            Some(each(|k| (color[k] * (1.0 + (by[k] - 1.0) * varies)).max(0.0).powf(self.gamma)))
        };
        let (sun_color, ambient) =
            (shade("diffusegraph", varied[0]), shade("ambientgraph", varied[1]));
        // No variance: 0x141da2ef0 raises the three as they are.
        let scattered = shade("suncolorgraph", [1.0; 3]);
        curves.missing.extend(sun_color.is_none().then(|| "DiffuseGraph".to_owned()));
        curves.missing.extend(ambient.is_none().then(|| "AmbientGraph".to_owned()));
        let (sun_color, ambient) = (sun_color.unwrap_or_default(), ambient.unwrap_or_default());

        let direction = own.need_three("lightdirection", ["x", "y", "z"]);
        let [low, high] =
            [false, true].map(|capped| sun(&rules.clock, &rules.path, direction, time, capped));
        let water_sun = self.water.map_or(high, |share| unit(each(|k| low[k] + high[k] * share)));
        let mut without = Vec::new();
        without.extend(self.water.is_none().then(|| "the sun of the water".to_owned()));
        let bound = self.bound.clone();
        let bound = bound
            .map_err(|why| without.push(format!("the sun that goes with the camera: {why}")))
            .ok();

        let skies = self.skies(at);
        let seen = |kind: usize| {
            let second = self.sides[kind][skies.second].filter(|_| skies.share > 0.0);
            seen([self.sides[kind][skies.first], second], skies.share)
        };
        let even = || even_sky(&self.lighting).map(|own| [own; 3]);
        let light = seen(0).or_else(even).ok_or_else(|| lacks("EnvIrradiance"))?;
        let mirrored = seen(1).unwrap_or(light);

        let mut glow = |tag: &str| {
            let found = own.number(tag);
            without.extend(found.is_none().then(|| tag.to_owned()));
            found.map_or(0.0, |own| own.max(0.0).powf(rules.glow_power))
        };
        let (glow, night_glow) = (glow("glowbrightness"), glow("nightglowbrightness"));
        let night_sprites = moment.as_ref().zip(self.sprites).map(|(moment, [lit, additive])| {
            let night = 1.0 - moment.day_ratio;
            NightSprites { lit: 1.0 - night * lit, additive: 1.0 + (additive - 1.0) * night }
        });
        let found = Daylight {
            sun: high,
            sun_color,
            water_sun,
            uncapped_sun: low,
            scattered_sun: scattered.unwrap_or(sun_color),
            ambient,
            sky: sky(around(light.map(|own| each(|k| ambient[k] * own[k])))),
            around: around(mirrored),
            sky_turn: Some(own.need("environmentrotation") * rules.turn),
            bound,
            sun_occlusion: own.need("sunao"),
            shine_occlusion: own.need("specocclusionintensity"),
            occlusion: own.need("aointensity"),
            exposure: own.need("exposure"),
            lows: None,
            brightest: own.need("tonemappingmaxlinear"),
            white: own.need("tonemappingwhite"),
            glow,
            night_glow,
            wind_strength: own.number("windstrength"),
            wind: own.numbers("winddirection", ["x", "y"]),
            color_tables: Vec::from([(own.path("luttexturepath"), 1.0)]),
            environment: None,
            night_sprites,
            moment,
            without,
        };
        own.missing.append(&mut curves.missing);
        if own.missing.is_empty() { Ok(found) } else { Err(own.missing) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made up for these tests; the real ones are read from the exe.
    const CLOCK: Clock = Clock {
        day_length: 0.5,
        twilight: 0.25,
        night_length: 0.5,
        sunrise: 0.25,
        half: 0.125,
        day: 0.375,
        night: 0.125,
        midnight: 0.5,
    };
    const PATH: Path = Path {
        steps: 1024.0,
        round: 0.5,
        dip: 0.125,
        quarter: PI / 2.0,
        lowest: -0.25,
        fade: 0.125,
    };

    #[test]
    fn the_day_goes_from_night_to_night() {
        let own = |at| CLOCK.moment(at);
        assert_eq!((own(0.5).day_ratio, own(0.0).night_value, own(0.25).is_day), (1.0, 1.0, true));
        assert_eq!(
            (own(0.25).day_ratio, own(0.25).day_value, own(0.25).night_value),
            (0.5, 0.0, 0.0)
        );
        assert_eq!(own(0.75).day_ratio, own(0.25).day_ratio);
        assert_eq!(
            [0.25, 0.5, 0.75].map(|at| CLOCK.progress(at)),
            [(0.0, true), (0.5, true), (1.0, true)]
        );
        assert_eq!(
            [0.0, 0.125, 0.875].map(|at| CLOCK.progress(at)),
            [(0.5, false), (0.75, false), (0.25, false)]
        );
    }

    #[test]
    fn at_noon_the_sun_stands_where_the_light_comes_from() {
        let light = unit([0.6, -0.8, 0.3]);
        let found = sun(&CLOCK, &PATH, light, 0.5, true);
        assert!((0..3).all(|k| (found[k] + light[k]).abs() < 1e-12));
        let rising = [true, false].map(|capped| sun(&CLOCK, &PATH, light, 0.25, capped)[1]);
        assert!(
            (rising[0] - 0.25f64.sin()).abs() < 1e-12 && (rising[1] + 0.125f64.sin()).abs() < 1e-12
        );
    }

    #[test]
    fn a_curve_blends_colours_times_their_strength() {
        let key = |t: f64, r: f64, a: f64| {
            format!("<i><t>{t}</><c.r>{r}</><c.g>1</><c.b>0</><c.a>{a}</></>")
        };
        let own = Node::read(&format!(
            "<G><size>2</><array>{}{}</></>",
            key(0.25, 1.0, 2.0),
            key(0.75, 0.5, 1.0)
        ));
        assert_eq!(curve(&own, "g", 0.0), Some([2.0, 2.0, 0.0]));
        assert_eq!(curve(&own, "g", 0.5), Some([1.25, 1.5, 0.0]));
        assert_eq!(curve(&own, "g", 1.0), Some([0.5, 1.0, 0.0]));
        assert_eq!(curve(&own, "h", 1.0), None);
    }

    #[test]
    fn half_floats_are_read() {
        assert_eq!(
            [0x3C00, 0xC000, 0x3555, 0x0001, 0].map(half),
            [1.0, -2.0, 1365.0 / 4096.0, 2f64.powi(-24), 0.0]
        );
        let mut file = vec![0u8; 128 + 6 * (4 + 1) * 8];
        file[..4].copy_from_slice(b"DDS ");
        (file[16], file[28], file[84]) = (2, 2, 113);
        file[128 + 40 * 2 + 32..][..2].copy_from_slice(&0x3C00u16.to_le_bytes());
        assert_eq!(sides(&file).unwrap()[2], [1.0, 0.0, 0.0]);
        assert_eq!(sides(&file[..file.len() - 1]), None);
    }

    #[test]
    fn the_hour_says_which_pictures_light() {
        let lighting = "float3 EnvIrradiance(float3 N)\n{\n return float3(0.5, 0.25, 1);\n}\n";
        assert_eq!(even_sky(lighting), Some([0.5, 0.25, 1.0]));
        assert_eq!(cubes([0.25, 4.0, 0.5], None), (0, None));
        assert_eq!(cubes([0.25, 4.0, 0.5], Some(&CLOCK.moment(0.5))), (0, Some(0.0)));
        assert_eq!(cubes([0.25, 4.0, 0.5], Some(&CLOCK.moment(0.25))), (2, Some(0.0)));
        assert_eq!(cubes([0.25, 4.0, 0.5], Some(&CLOCK.moment(0.3125))), (2, Some(1.0)));
    }

    #[test]
    #[ignore = "needs the installed game: ANNO_1800"]
    fn the_exe_says_how_the_skies_blend() {
        let game = Game::open(std::env::var("ANNO_1800").unwrap().as_ref()).unwrap();
        let own = Rules::read(&Program::open(&game.exe()).unwrap()).unwrap();
        assert!((own.turn - 2.0 * PI).abs() < 1e-6); // a turn, in the angles that sines take
        assert_eq!(own.blend, [0.25, 4.0, 0.5]);
        // Noon and midnight have a picture of their own, and between them no share is out of its range.
        let all: Vec<_> = (0..=96)
            .map(|at| cubes(own.blend, Some(&own.clock.moment(f64::from(at) / 96.0))))
            .collect();
        assert_eq!((all[0], all[48], all[96]), ((2, Some(0.0)), (0, Some(0.0)), (2, Some(0.0))));
        assert!(all.iter().all(|own| own.1.is_some_and(|share| (0.0..=1.0).contains(&share))));
    }
}
