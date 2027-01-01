//! Anno 117's light: a document of ambientsettings with the air it describes (atmosphere_117). The twin of the 117 part
//! of app/game_lighting.py with daytime_117.py, glow_strength.py; how each rule was found:
//! docs/shared/engine/shaders-117-1800.md. Python takes the sky from a file that was worked out before; here it is worked out when it is
//! asked for, so every document and every hour has one.
use std::f64::consts::{PI, TAU};

use crate::atmosphere_117::{self, Air, Lamp, Sky, Tables, step};
use crate::bound_sun::Bound;
use crate::clouds_117::{Clouds, Light};
use crate::daylight::{Daylight, Document, Moment, Rgb};
use crate::environment::{Cube, Environment};
use crate::finished_sky_117::Finished;
use crate::game::{Game, Which};
use crate::operands::loads;
use crate::program::Program;
use crate::shadow::{find, words};
use crate::sky_cube_117::{Rules, Whole};

pub(crate) const FOLDER: &str = "data/base/config/engine/ambientsettings/";
const GLOBALS: &str = "data/base/config/engine/globals.xml";
struct Numbers {
    /// Half a dawn, as a part of the day.
    edge: f64,
    /// The sines of the moon's lowest and highest place.
    moon: [f64; 2],
    /// The light never comes from lower than this angle.
    lowest: f64,
    glow_power: f64,
    air: [f64; 25],
    /// Between which parts of the day the first colour table comes and goes. None: the game's switch for the second
    /// one is off.
    tables: Option<[f64; 4]>,
}

/// The limits of the colour tables and their switch, which are set when the game makes its renderer.
fn tables(program: &Program) -> Option<Option<[f64; 4]>> {
    let set = "c783740f0000????????c783780f0000????????c7837c0f0000????????c783800f0000????????66c783840f0000??";
    let (_, code) = program.located(0x1425B41E8, set)?;
    let limit = |number: usize| {
        Some(f32::from_le_bytes(*code.get(number * 10 + 6..)?.first_chunk()?).into())
    };
    let limits = [limit(0)?, limit(1)?, limit(2)?, limit(3)?];
    Some((*code.last()? != 0).then_some(limits))
}

/// The share of the first colour table at a part of the day (0x142519ac9): it comes from the first to the second limit
/// and goes from the third to the fourth.
fn by_day([comes, there, leaves, gone]: [f64; 4], fraction: f64) -> f64 {
    let least = f64::from(f32::EPSILON); // a span as short as that is a step: 0x14632375c
    let share = |from: f64, to: f64| ((fraction - from) / (to - from)).clamp(0.0, 1.0);
    match fraction {
        at if at < comes => 0.0,
        at if there - comes > least && at <= there => share(comes, there),
        at if at <= there && there - comes <= least => 0.0,
        at if at < leaves => 1.0,
        at if at <= gone && gone - leaves > least => 1.0 - share(leaves, gone),
        _ => 0.0,
    }
}

/// The colour tables of a document with their shares: the second is there at night (0x142519a50), and a document
/// without one keeps the first all day.
fn color_tables([first, second]: [String; 2], by_day: Option<f64>) -> Vec<(String, f64)> {
    let share = by_day.filter(|_| !second.is_empty()).unwrap_or(1.0);
    let all =
        if first.is_empty() { Vec::new() } else { vec![(first, share), (second, 1.0 - share)] };
    all.into_iter().filter(|own| own.1 > 0.0).collect()
}

impl Numbers {
    fn read(program: &Program) -> Option<Self> {
        let edge = "c5c25825????????c5c25c1d????????c5b25cefc5d25ec2";
        let highest = "c5fa1005????????e8????????c5fa5cd6c4c12a5cc9";
        let (_, lowest) = program.located(0x14AEF80B2, "c787e43f0000????????4088b7e83f0000")?;
        Some(Self {
            edge: loads(program, 0x14247593E, edge, [8])?[0],
            moon: [
                loads(program, 0x142475014, "c5fa1005????????c4c17057d5c5e014ca", [8])?[0],
                loads(program, 0x142475047, highest, [8])?[0],
            ],
            lowest: f32::from_le_bytes(*lowest.get(6..)?.first_chunk()?).into(),
            glow_power: loads(
                program,
                0x142584685,
                "c5fa100d????????c5fa1197a0000000c5fa1083c8040000",
                [8],
            )?[0],
            air: atmosphere_117::defaults(program)?,
            tables: tables(program)?,
        })
    }

    /// The day and night of a sun whose height goes from the angle *low* to *high*; around the time when it crosses
    /// the horizon it is neither.
    fn moment(&self, fraction: f64, [low, high]: [f64; 2]) -> Moment {
        if low > 0.0 || high < 0.0 {
            let day = f64::from(u8::from(low > 0.0)); // it never sets, or never rises
            return Moment {
                fraction,
                is_day: low > 0.0,
                day_ratio: day,
                day_value: day,
                night_value: 1.0 - day,
            };
        }
        let sunrise = (2.0 * -low / (high - low) - 1.0).asin() / TAU + 0.25;
        let into = (fraction - sunrise).min(1.0 - sunrise - fraction) / self.edge;
        Moment {
            fraction,
            is_day: into >= 0.0,
            day_ratio: (0.5 + into / 2.0).clamp(0.0, 1.0),
            day_value: into.clamp(0.0, 1.0),
            night_value: (-into).clamp(0.0, 1.0),
        }
    }
}

/// How high the sun is at a part of the day, from 0 at midnight to 1 at noon.
fn lift(fraction: f64) -> f64 {
    0.5 - 0.5 * (TAU * fraction).cos()
}

fn towards(height: f64, side: f64) -> Rgb {
    [height.cos() * side.cos(), height.sin(), height.cos() * side.sin()]
}

fn angle(sine: f64) -> f64 {
    sine.clamp(-1.0, 1.0).asin()
}

/// A document with all that stays the same through its day: a light that glides from one hour to another asks it for each
/// picture (`at`), and for its sky as often as it can be worked out (`sky`).
pub struct Kept {
    numbers: Numbers,
    /// The angles between which the sun goes up and down, and how far the sky is turned.
    heights: [f64; 2],
    turn: f64,
    /// Towards the sun and the moon of a document with fixed ones.
    fixed: Option<[Rgb; 2]>,
    moonlight: Rgb,
    makes: Makes,
    /// AmbientLightFactor, for what shines back, and with NorTAmbientFactor for the even light.
    factor: f64,
    share: f64,
    /// The sun that goes with the camera, by night and by day.
    bound: [Option<Bound>; 2],
    tables: [String; 2],
    /// How much of the sun that is kept above its lowest height the sun of the water has (GetWaterSunDirectionWS).
    water: Option<f64>,
    /// What does not change with the hour.
    plain: Daylight,
}

/// What makes the sky.
enum Makes {
    /// A finished picture, with the light on the ground.
    Finished(Box<(Finished, atmosphere_117::Rules, Rgb)>),
    Air(Box<Makings>),
}

struct Makings {
    air: Air,
    rules: atmosphere_117::Rules,
    tables: Tables,
    cubes: Rules,
    clouds: Option<Clouds>,
    ground: Rgb,
    least: f64,
}

/// Where the lamps of the sky are at a part of the day.
struct Lamps {
    moment: Option<Moment>,
    is_day: bool,
    /// Towards the one that lights the scene.
    light: Rgb,
    sun: Rgb,
    moon: Lamp,
}

/// The sky of an hour.
pub struct Seen {
    pub even: [Rgb; 9],
    pub shining: Cube,
}

/// Light a scene by a sky so *even*, as well as by its sun.
pub fn lit(own: &mut Daylight, even: [Rgb; 9]) {
    // What a surface gets that looks up.
    own.ambient = std::array::from_fn(|k| even[0][k] + even[1][k] + 2.0 * even[6][k]);
    own.sky = even;
}

impl Kept {
    /// The document *name* of Anno 117. Err: the names of what was not found.
    pub fn open(game: &Game, name: &str) -> Result<Self, Vec<String>> {
        if game.which != Which::Anno117 {
            return Err(vec!["a document of Anno 117".into()]);
        }
        let program = Program::open(&game.exe()).map_err(|error| vec![error])?;
        let numbers = Numbers::read(&program)
            .ok_or_else(|| vec!["the numbers of the sky in the exe".to_owned()])?;
        let text = |path: &str| {
            let bytes = game.bytes(path).map_err(|_| vec![path.to_owned()])?;
            Ok::<_, Vec<String>>(String::from_utf8_lossy(&bytes).into_owned())
        };
        let shader = text("data/shaders/fx/sky.fx")?;
        let rules = atmosphere_117::Rules::read(
            &program,
            &text("data/shaders/include/functions_atmosphere.fxh")?,
            &text("data/shaders/include/functions_volumetric.fxh")?,
            &shader,
            &text("data/shaders/include/functions.fxh")?,
        )
        .map_err(|missing| vec![missing])?;
        let mut own = Document::read(game, &format!("{FOLDER}{}.xml", name.to_lowercase()))?;
        let mut globals = Document::read(game, GLOBALS)?;

        let axes = ["x", "y", "z"];
        let heights = [own.need("minsunelevation"), own.need("maxsunelevation")].map(angle);
        let turn = own.need("camyrotoffset2") + 3.0 * PI / 4.0;
        let factor = own.need("ambientlightfactor");
        let share = factor * globals.need("nortambientfactor");
        let least = globals.need("minimumskylight");
        // The files say where the light goes, not where it comes from.
        let is_fixed = own.number("staticlightdir").is_some_and(|own| own != 0.0);
        let fixed = is_fixed.then(|| {
            ["sundirection", "moondirection"].map(|tag| from_file(own.need_three(tag, axes)))
        });

        let mut without = Vec::new();
        let moonlight = own.numbers("moonlight", axes).unwrap_or_else(|| {
            without.push("moonlight".into());
            [0.0; 3]
        });
        let mut glow = |tag: &str, by: &str| {
            let found = own.number(tag).zip(globals.number(by));
            without.extend(found.is_none().then(|| tag.to_owned()));
            found.map_or(0.0, |(own, by)| own.max(0.0).powf(numbers.glow_power) * by)
        };
        let (glow, night_glow) =
            (glow("glowbrightness", "glowfactor"), glow("nightglowbrightness", "nightglowfactor"));
        let [sun_occlusion, shine_occlusion, occlusion, exposure, brightest, white] = [
            "sunao",
            "specocclusionintensity",
            "aointensity",
            "exposure",
            "tonemappingmaxlinear",
            "tonemappingwhite",
        ]
        .map(|tag| own.need(tag));
        let lows = ["tonemaplowedge", "tonemaplowpower"].map(|tag| globals.need(tag));
        own.missing.append(&mut globals.missing);
        if !own.missing.is_empty() {
            return Err(own.missing);
        }

        let water = text("data/shaders/include/functions_water.fxh").map(|own| words(&own));
        let of_water = water
            .as_ref()
            .ok()
            .and_then(|own| find(own, "- normalize ( cLgtDirectionUncapped + cLgtDirection * # )"));
        let bound = water.and_then(|water| {
            let one = |is_day: bool| {
                Bound::read(&program, game.which, &own, &water, is_day.then_some(-turn))
            };
            Ok([
                Some(one(false).map_err(|why| vec![why])?),
                Some(one(true).map_err(|why| vec![why])?),
            ])
        });
        let bound = bound.unwrap_or_else(|why| {
            without.push(format!("the sun that goes with the camera: {}", why.join(", ")));
            [None; 2]
        });
        without.extend(of_water.is_none().then(|| "the sun of the water".to_owned()));
        // A document with a finished picture of its sky has its light on the ground from the file too.
        let picture = own.path("environmentmappath");
        let is_finished = own.number("useatmosphere") == Some(0.0);
        let finished = (is_finished && !picture.is_empty()).then(|| {
            let turn = own.number("environmentmaprotation").unwrap_or(0.0);
            let color = own.numbers("lightcolor", axes).ok_or("lightcolor")?;
            Ok::<_, String>((Finished::read(game, &program, &shader, &picture, turn)?, color))
        });
        let finished = finished
            .transpose()
            .map_err(|why| without.push(format!("its finished sky, one is worked out: {why}")));
        if is_finished && picture.is_empty() {
            without.push("its finished sky: it names none, so one is worked out".into());
        }
        let makes = if let Some((own, color)) = finished.ok().flatten() {
            // Its light on the ground is the file's own color: no moon takes part.
            without.retain(|own| own != "moonlight");
            Makes::Finished(Box::new((own, rules, color)))
        } else {
            let air = Air::read(&own.root, &numbers.air)
                .ok_or_else(|| vec!["physicalatmosphere".to_owned()])?;
            let cubes = Rules::read(&program)
                .ok_or_else(|| vec!["the size of the sky in the exe".to_owned()])?;
            // 13 of the documents with a finished sky are without it.
            let ground = own.numbers("groundcolorambient", axes);
            let ground = ground.ok_or_else(|| vec!["groundcolorambient".to_owned()])?;
            let weather = own.path("weathermap");
            // For a document that names no weather the game binds one texel of its own as the map (0x142504161 to
            // 0x1425042d9), so its sky is covered alike everywhere. How much is filled in by protected code
            // (0x14ac3dbe0): UNKNOWN, 0 here.
            let clouds = (!weather.is_empty()).then(|| {
                let albedo = own.numbers("cloudalbedo", axes).ok_or("cloudalbedo")?;
                Clouds::read(game, &program, &weather, albedo)
            });
            let clouds = clouds
                .transpose()
                .map_err(|why| without.push(format!("the clouds that shine back: {why}")));
            let clouds = clouds.ok().flatten();
            // The game too works these out only when the document changes (0x1425f1223).
            let tables = Tables::new(&air, &rules);
            Makes::Air(Box::new(Makings { air, rules, tables, cubes, clouds, ground, least }))
        };
        let plain = Daylight {
            moment: None,
            sun: [0.0; 3],
            sun_color: [0.0; 3],
            water_sun: [0.0; 3],
            uncapped_sun: [0.0; 3],
            scattered_sun: [0.0; 3],
            ambient: [0.0; 3],
            sky: [[0.0; 3]; 9],
            around: [[0.0; 3]; 3], // the cube shines back; without it nothing does, and `without` says so
            sky_turn: None,
            bound: None,
            sun_occlusion,
            shine_occlusion,
            occlusion,
            exposure,
            lows: Some(lows),
            brightest,
            white,
            glow,
            night_glow,
            wind_strength: own.number("windstrength"),
            wind: own.numbers("winddirection", ["x", "y"]),
            color_tables: Vec::new(),
            environment: None,
            night_sprites: None,
            without,
        };
        let tables = [own.path("luttexturepath"), own.path("luttexturetwopath")];
        Ok(Self {
            numbers,
            heights,
            turn,
            fixed,
            moonlight,
            makes,
            factor,
            share,
            bound,
            tables,
            water: of_water.map(|own| own[0]),
            plain,
        })
    }

    fn lamps(&self, at: Option<f64>) -> Lamps {
        let Self { numbers, heights, turn, .. } = self;
        let moment = at.map(|at| numbers.moment(at, *heights));
        // Both go once around a day, the moon the other way and highest at midnight.
        let fraction = at.unwrap_or(0.5);
        let blended = |[low, high]: [f64; 2], share: f64| low + (high - low) * share;
        let sun_height = blended(*heights, lift(fraction));
        let moon_height = blended(numbers.moon.map(angle), 1.0 - lift(fraction));
        let (sun_side, moon_side) = (TAU * fraction + turn, PI - TAU * fraction + turn);
        let is_day = moment.is_none_or(|own| own.is_day);
        let [sun, moon] =
            self.fixed.unwrap_or([towards(sun_height, sun_side), towards(moon_height, moon_side)]);
        let light = match moment {
            _ if self.fixed.is_some() => shining_of([sun, moon]),
            None => sun,
            Some(_) if is_day => towards(sun_height.max(numbers.lowest), sun_side),
            Some(_) => towards(moon_height.max(numbers.lowest), moon_side),
        };
        let strength = if at.is_some() { self.moonlight } else { [0.0; 3] };
        Lamps { moment, is_day, light, sun, moon: Lamp { towards: moon, strength } }
    }

    /// The paths of its two colour tables, by day and by night. None: it has the same one all day.
    pub fn color_tables(&self) -> Option<[&str; 2]> {
        let [first, second] = self.tables.each_ref().map(String::as_str);
        (!first.is_empty() && !second.is_empty() && first != second).then_some([first, second])
    }

    /// The light at a part of the day, or with the sun at its highest, without its sky.
    pub fn at(&self, at: Option<f64>) -> Daylight {
        let own = self.lamps(at);
        let sun_color = match &self.makes {
            Makes::Finished(own) => own.2,
            Makes::Air(makings) => makings.shining(&own),
        };
        let shares = self.numbers.tables.map(|limits| by_day(limits, at.unwrap_or(0.5)));
        // 0x142474de0: cLgtDirectionUncapped (+0x3CD0) is by day the sun's own way (0x1424750db), at night the moon's
        // (0x1424750f6), by the byte +0x3C84 (0x142475089), confirmed 2026-12-28; with fixed ways it is the one that shines.
        let uncapped = match (self.fixed, own.is_day) {
            (Some(_), _) => own.light,
            (None, true) => own.sun,
            (None, false) => own.moon.towards,
        };
        let water_sun = self.water.map_or(own.light, |share| {
            let both: Rgb = std::array::from_fn(|k| uncapped[k] + own.light[k] * share);
            let long = both.iter().map(|own| own * own).sum::<f64>().sqrt();
            both.map(|own| own / long)
        });
        Daylight {
            moment: own.moment,
            sun: own.light,
            sun_color,
            water_sun,
            uncapped_sun: uncapped,
            scattered_sun: sun_color,
            bound: self.bound[usize::from(own.is_day)],
            color_tables: color_tables(self.tables.clone(), shares),
            ..self.plain.clone()
        }
    }

    /// The sky then. This takes about a tenth of a second on eight cores.
    pub fn sky(&self, at: Option<f64>) -> Seen {
        let (even, shining) = match &self.makes {
            Makes::Finished(own) => {
                let (own, rules, _) = &**own;
                (
                    rules.even_light(own.side() / 2, |towards| own.at(towards)),
                    own.blurred(self.factor),
                )
            }
            Makes::Air(own) => own.sky(&self.lamps(at), self.factor),
        };
        Seen { even: even.map(|own| own.map(|one| one * self.share)), shining }
    }
}

impl Makings {
    fn seen(&self, own: &Lamps) -> Sky<'_> {
        let night = own.moment.map_or(0.0, |own| own.night_value);
        let scatters = step(self.rules.moon_scatters, night);
        let scattered = Lamp { strength: own.moon.strength.map(|own| own * scatters), ..own.moon };
        let moon = (scatters > 0.0).then_some(scattered);
        Sky::new(&self.air, &self.rules, &self.tables, own.sun, moon, self.ground, self.least)
    }

    /// The light on the ground.
    fn shining(&self, own: &Lamps) -> Rgb {
        let night = own.moment.map_or(0.0, |own| own.night_value);
        let by_day = own.moment.map_or(1.0, |own| step(self.rules.sun_shines, own.day_value));
        self.seen(own).shining(by_day, own.moon, step(self.rules.moon_shines, night))
    }

    fn sky(&self, own: &Lamps, factor: f64) -> ([Rgb; 9], Cube) {
        let (rules, sky, side) = (&self.rules, self.seen(own), self.cubes.side);
        let clear = Whole::new(side, |towards| sky.seen(towards));
        // Between four texels each (csConvolveSkyIrradianceSH).
        let even = rules.even_light(side / 2, |towards| clear.at(towards));
        // Both what shines back and the even light are taken from the sky with its clouds.
        let Some(clouds) = &self.clouds else { return (even, clear.blurred(&self.cubes, factor)) };
        let shines = Light {
            towards: own.light,
            really: if own.is_day { own.sun } else { own.moon.towards },
            strength: self.shining(own),
            around: rules.first_kept(&even),
        };
        let whole = clear.behind(|at, behind| clouds.over(&sky, &shines, at, behind));
        (
            rules.even_light(side / 2, |towards| whole.at(towards)),
            whole.blurred(&self.cubes, factor),
        )
    }
}

/// The light of the document *name*, at a part of the day or with the sun at its highest. Err: the names of what was
/// not found.
pub fn read(game: &Game, name: &str, at: Option<f64>) -> Result<Daylight, Vec<String>> {
    Ok(Kept::open(game, name)?.whole(game, at))
}

impl Kept {
    /// The light then with its sky.
    pub fn whole(&self, game: &Game, at: Option<f64>) -> Daylight {
        let (mut own, Seen { even, shining }) = (self.at(at), self.sky(at));
        lit(&mut own, even);
        let environment = Environment::made(game, shining);
        own.environment = environment
            .map_err(|why| own.without.push(format!("the sky that shines back: {why}")))
            .ok();
        own
    }
}

/// Where a light comes from whose way a document gives (0x142474eaf: taken as it stands, not turned).
fn from_file(way: [f64; 3]) -> [f64; 3] {
    way.map(|own| 0.0 - own)
}

/// Which of the sun and the moon of a document with fixed directions (StaticLightDir) is the light, whatever the hour:
/// the moon only when the sun is not above the horizon (0x142474ee7).
fn shining_of([sun, moon]: [[f64; 3]; 2]) -> [f64; 3] {
    if sun[1] > 0.0 { sun } else { moon }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_sun_comes_from_where_the_document_says() {
        let [high, low] = [[0.6, -0.8, 0.0], [0.6, 0.8, 0.0]].map(from_file);
        assert_eq!(high, [-0.6, 0.8, 0.0]);
        let moon = from_file([0.0, -1.0, 0.0]);
        assert_eq!(shining_of([high, moon]), high);
        assert_eq!(
            [shining_of([low, moon]), shining_of([from_file([1.0, 0.0, 0.0]), moon])],
            [moon; 2]
        );
    }

    #[test]
    fn a_day_begins_when_the_sun_crosses_the_horizon() {
        let air = [0.0; 25];
        let own = Numbers {
            edge: 0.0625,
            moon: [0.0; 2],
            lowest: 0.0,
            glow_power: 1.0,
            air,
            tables: None,
        };
        let even = [-0.5, 0.5]; // crosses it at a quarter of the day
        let at = |fraction| own.moment(fraction, even);
        assert_eq!((at(0.25).is_day, at(0.25).day_ratio, at(0.5).day_value), (true, 0.5, 1.0));
        assert_eq!(
            (at(0.21875).night_value, at(0.78125).night_value, at(0.0).is_day),
            (0.5, 0.5, false)
        );
        assert_eq!(own.moment(0.0, [0.1, 0.5]).day_ratio, 1.0);
        assert_eq!(own.moment(0.5, [-0.5, -0.1]).night_value, 1.0);
    }

    /// ANNO_GAMES: folders of games, `;` between them. Every light of Anno 117 at noon, at midnight and between them.
    #[test]
    #[ignore = "needs the games"]
    fn the_colour_tables_of_all_lights_are_read() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let Some(game) =
                Game::open(folder.as_ref()).ok().filter(|own| own.which == Which::Anno117)
            else {
                continue;
            };
            let limits = tables(&Program::open(&game.exe()).unwrap()).unwrap();
            println!("limits {limits:?}");
            let names = game.names().filter(|own| own.starts_with(FOLDER) && own.ends_with(".xml"));
            let (mut kinds, mut wrong) =
                (std::collections::BTreeMap::<String, usize>::new(), Vec::new());
            for name in names {
                let own =
                    Document::read(&game, name).unwrap_or_else(|why| panic!("{name}: {why:?}"));
                let paths = || [own.path("luttexturepath"), own.path("luttexturetwopath")];
                for at in [0.5, 0.0, 0.2] {
                    let all = color_tables(paths(), limits.map(|own| by_day(own, at)));
                    let short = |own: &(String, f64)| {
                        format!("{:.2} {}", own.1, own.0.rsplit('/').next().unwrap())
                    };
                    let told = all.iter().map(short).collect::<Vec<_>>().join(" + ");
                    *kinds.entry(format!("{at}: {told}")).or_default() += 1;
                    if let Err(why) = crate::color_table::read(&game, &all) {
                        wrong.push(format!("{name} at {at}: {why}"));
                    }
                }
            }
            kinds.iter().for_each(|(own, count)| println!("{count:4} {own}"));
            wrong.iter().for_each(|own| println!("WRONG {own}"));
        }
    }

    /// The same folders. With the sun at its highest all three are one way; when it sets, the water's lies between.
    #[test]
    #[ignore = "needs the games"]
    fn the_sun_of_the_water_lies_between_the_two() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let Some(game) =
                Game::open(folder.as_ref()).ok().filter(|own| own.which == Which::Anno117)
            else {
                continue;
            };
            let own = Kept::open(&game, "amb_roman_01").unwrap();
            assert_eq!(own.water, Some(0.5));
            for at in [0.0, 0.2, 0.24, 0.27, 0.3, 0.5, 0.75] {
                let own = own.at(Some(at));
                println!("{at}: {:.3?} {:.3?} {:.3?}", own.uncapped_sun, own.water_sun, own.sun);
                let [low, middle, high] = [own.uncapped_sun[1], own.water_sun[1], own.sun[1]];
                assert!(low <= middle + 1e-9 && middle <= high + 1e-9, "{at}");
                let long: f64 = own.water_sun.iter().map(|own| own * own).sum();
                assert!((long - 1.0).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn the_second_colour_table_is_that_of_the_night() {
        let limits = [0.25, 0.5, 0.75, 0.875];
        let shares =
            [0.0, 0.25, 0.375, 0.5, 0.625, 0.75, 0.8125, 0.875, 1.0].map(|at| by_day(limits, at));
        assert_eq!(shares, [0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 0.5, 0.0, 0.0]);
        let named = |own: &[(&str, f64)]| {
            own.iter().map(|own| (own.0.to_owned(), own.1)).collect::<Vec<_>>()
        };
        let both = || ["day".to_owned(), "night".to_owned()];
        assert_eq!(color_tables(both(), Some(0.25)), named(&[("day", 0.25), ("night", 0.75)]));
        assert_eq!(color_tables(both(), Some(0.0)), named(&[("night", 1.0)]));
        assert_eq!(color_tables(both(), None), named(&[("day", 1.0)]));
        assert_eq!(
            color_tables(["day".to_owned(), String::new()], Some(0.0)),
            named(&[("day", 1.0)])
        );
        assert!(color_tables([String::new(), "night".to_owned()], Some(0.0)).is_empty());
    }
}
