//! The clouds in the reflected sky of Anno 117: csAddReflectedClouds of sky.fx with functions_clouds.fxh, on the
//! processor like the sky itself (atmosphere_117). Its numbers are read from the shipped shaders and the exe.
//!
//! PROVEN: the pass draws over the cloudless sky (pass +0x98, 0x1425f2d92, 0x1425f3011), and stage 5 takes both what
//! shines back and the even light of the sky from the result (0x1425f1394, 0x1425f13cb). It ignores how far the clouds
//! have moved (GetCloudScrollFactor of sky.fx is 0). Flat clouds are never there: the game ships no positions.txt.
//!
//! The clouds lie on a dome around the camera; here that stands where the rays start.
use std::f64::consts::PI;

use crate::atmosphere_117::{Sky, Way, dot, plain_words};
use crate::bc7;
use crate::daylight::{Rgb, each};
use crate::game::Game;
use crate::operands::{float, written};
use crate::program::Program;
use crate::shadow::find;

const FOLDER: &str = "data/base/graphics/engine/clouds/";
const HEADER: usize = 148; // of a .dds with "DX10"
const OLD_HEADER: usize = 128;
const ONE_NUMBER: usize = 80; // DXGI_FORMAT_BC4_UNORM
const FOUR_NUMBERS: usize = 98; // DXGI_FORMAT_BC7_UNORM
const KINDS: usize = 6;

/// The numbers of a kind of cloud (GetCloudParams).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Kind {
    density: f64,
    base: f64,
    erosion: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct Rules {
    /// Between which heights they are, how wide the weather map is, and the radius of their dome.
    layer: [f64; 2],
    scale: f64,
    dome: f64,
    start: Rgb,
    lowest: f64,
    ground: f64,
    first_share: f64,
    longest: f64,
    steps: f64,
    more_steps: [f64; 2],
    phases: [f64; 2],
    thin: f64,
    level: [f64; 2],
    empty_level: f64,
    empty: f64,
    least_cover: f64,
    shifted: [f64; 2],
    kind_limit: [f64; 2],
    kind_row: [f64; 2],
    kinds: [Kind; KINDS],
    weights: [f64; 3],
    powers: [f64; 2],
    brighter: f64,
    back: [f64; 2],
    around: f64,
    by_height: [f64; 4],
    /// Towards the light: how much each place counts, how far it is, and how much coarser it is read.
    shadow: [[f64; 3]; 3],
}

impl Rules {
    fn read(program: &Program, sky: &str, clouds: &str) -> Result<Self, String> {
        let bounds =
            "c74567????????4c8d4567488d15????????488d4db7e8????????c74567????????4c8d4567488d15";
        let layer = written(program, 0x1425EEC64, bounds, [3, 30])
            .ok_or("the heights of the clouds in the exe")?;
        let scale = "48c78164010000????????";
        let scale = written(program, 0x142570DD7, scale, [7])
            .ok_or("the width of the weather map in the exe")?;
        let dome =
            written(program, 0x142570D5A, "c78174010000????????c78178010000????????4889", [16]);
        let dome = dome.ok_or("the dome of the clouds in the exe")?;
        let [sky, clouds] = [sky, clouds].map(plain_words);
        fn all<const N: usize>(from: &[String], pattern: &str) -> Result<[f64; N], String> {
            find(from, pattern)
                .and_then(|own| own.try_into().ok())
                .ok_or_else(|| pattern.to_owned())
        }
        // What the shader leaves out is left out here too.
        let _: [f64; 0] = all(&sky, "define CLOUD_CURL_DISABLE")?;
        let _: [f64; 0] = all(&sky, "define CLOUD_DISABLE_DETAIL")?;
        let _: [f64; 0] = all(&clouds, "dome . innerRadius ) / CLOUD_LAYER_THICKNESS")?;
        let row = ["{ # , # , # * # , # * # , # }"; KINDS].join(" , ");
        let kinds: [f64; 7 * KINDS] = all(&clouds, &row)?;
        let one = "density + = # * SampleCloudDensity ( position + # * toLight , lod + # ) ;";
        let shadow: [f64; 9] = all(&clouds, &format!("endif {}", [one; 3].join(" ")))?;
        let [ground] = all(&sky, "r = cAtmosphereRadiusBottom + #")?;
        Ok(Self {
            layer: layer.map(|own| f64::from(u32::from_le_bytes(own))),
            scale: float(scale[0]),
            dome: float(dome[0]),
            start: all(&sky, "float3 worldPosition = float3 ( # , # , # )")?,
            lowest: all::<1>(&sky, "if ( dir . y < = # )")?[0],
            ground,
            first_share: all::<2>(&sky, "SampleAtmosphere ( ray , l / # , # , atmosFlags )")?[0],
            longest: all::<1>(&sky, "l = min ( l , # )")?[0],
            steps: all::<1>(&sky, "uint numSamples = # ;")?[0],
            more_steps: all::<3>(&sky, "numSamples + = pow ( # - dir . y , # ) * #")
                .map(|own| [own[1], own[2]])?,
            phases: [
                all::<1>(&sky, "PhaseOctave0 = ComputeHGPhase ( # ,")?[0],
                all::<1>(&sky, "PhaseOctave1 = ComputeHGPhase ( # ,")?[0],
            ],
            thin: all::<1>(&sky, "if ( avgTrans < # )")?[0],
            level: all(&clouds, "lod = ( distance - # ) / #")?,
            empty_level: all::<1>(&clouds, "float testLOD = #")?[0],
            empty: all::<1>(&clouds, "weatherSamplePosition , testLOD ) . r < #")?[0],
            least_cover: all::<1>(&clouds, "cloudCoverage < #")?[0],
            shifted: all(&clouds, "( positionWS . xz / cWeathermapScale ) + float2 ( # , # )")?,
            kind_limit: all(&clouds, "min ( weatherSample . y , # ) * #")?,
            kind_row: all(&clouds, "( cloudTypeId + # ) / #")?,
            kinds: std::array::from_fn(|at| {
                let own = &kinds[7 * at..];
                Kind { density: own[0], base: own[2] * own[3], erosion: own[4] * own[5] }
            }),
            weights: [
                all::<1>(&clouds, "phase0Weight = #")?[0],
                all::<1>(&clouds, "phase1Weight = #")?[0],
                all::<1>(&clouds, "phase2Weight = #")?[0],
            ],
            powers: [
                all::<1>(&clouds, "transmittance1 = pow ( transmittanceToSun , # )")?[0],
                all::<1>(&clouds, "transmittance2 = pow ( transmittanceToSun , # )")?[0],
            ],
            brighter: all::<1>(&clouds, "phaseFn * = #")?[0],
            back: [
                all::<1>(&clouds, "minBackscatter = #")?[0],
                all::<1>(&clouds, "maxBackscatter = #")?[0],
            ],
            around: all::<1>(&clouds, "ambientStrength = #")?[0],
            by_height: all(&clouds, "Remap ( sampleHeight , # , # , # , # )")?,
            shadow: std::array::from_fn(|at| {
                [shadow[3 * at], shadow[3 * at + 1], shadow[3 * at + 2]]
            }),
        })
    }
}

/// A picture with depth or a flat one, read between its texels and going on beyond its edges.
#[derive(Clone, Debug, PartialEq)]
struct Picture {
    /// From fine to coarse: how many texels wide, and the texels.
    levels: Vec<(usize, Vec<f32>)>,
}

fn number(file: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(*file.get(at..)?.first_chunk()?)).ok()
}

/// The sixteen numbers of a block (BC4), from 0 to 1.
fn unpacked(block: &[u8; 8]) -> [f32; 16] {
    let [first, last] = [f32::from(block[0]), f32::from(block[1])];
    let between = |share: f32, whole: f32| (first * (whole - share) + last * share) / whole;
    let chosen = u64::from_le_bytes(*block) >> 16;
    std::array::from_fn(|at| {
        let own = match (chosen >> (3 * at) & 7, block[0] > block[1]) {
            (0, _) => first,
            (1, _) => last,
            (own, true) => between((own - 1) as f32, 7.0),
            (6, false) => 0.0,
            (7, false) => 255.0,
            (own, false) => between((own - 1) as f32, 5.0),
        };
        own / 255.0
    })
}

fn near(place: f64, side: usize) -> ([usize; 2], f32) {
    let at = place * side as f64 - 0.5;
    let first = at.floor();
    let whole = |own: f64| (own as i64).rem_euclid(side as i64) as usize;
    ([whole(first), whole(first + 1.0)], (at - first) as f32)
}

fn between(a: f32, b: f32, share: f32) -> f32 {
    a + (b - a) * share
}

impl Picture {
    /// One number a texel, as deep as it is wide.
    fn deep(file: &[u8]) -> Option<Self> {
        let is_it = file.starts_with(b"DDS ")
            && file.get(84..88)? == b"DX10"
            && number(file, 128)? == ONE_NUMBER;
        let (side, across, deep) = (number(file, 12)?, number(file, 16)?, number(file, 24)?);
        (is_it && side == across && side == deep && (1..=512).contains(&side)).then_some(())?;
        let mut left = file.get(HEADER..)?;
        let mut levels = Vec::new();
        for level in 0..number(file, 28)?.clamp(1, side.ilog2() as usize + 1) {
            let side = side >> level;
            let blocks = side.div_ceil(4);
            let slice = blocks * blocks * 8;
            let (own, rest) = left.split_at_checked(slice * side)?;
            left = rest;
            let mut texels = vec![0.0; side * side * side];
            for (at, block) in own.as_chunks::<8>().0.iter().enumerate() {
                let (z, y, x) = (at / (blocks * blocks), at / blocks % blocks * 4, at % blocks * 4);
                for (k, own) in unpacked(block).into_iter().enumerate() {
                    let (x, y) = (x + k % 4, y + k / 4);
                    if x < side && y < side {
                        texels[(z * side + y) * side + x] = own;
                    }
                }
            }
            levels.push((side, texels));
        }
        Some(Self { levels })
    }

    /// Red, green and nothing else of the finest level and of that *coarse* one.
    fn weather(file: &[u8], coarse: usize) -> Option<[Self; 3]> {
        let is_it = file.starts_with(b"DDS ") && file.get(84..88)? == b"DX10";
        let (side, across) = (number(file, 12)?, number(file, 16)?);
        let is_it = is_it && number(file, 128)? == FOUR_NUMBERS && side == across;
        (is_it && side.is_power_of_two() && side <= 1 << 13 && coarse < number(file, 28)?)
            .then_some(())?;
        let size = |level: usize| (side >> level).div_ceil(4).pow(2) * 16;
        let read = |level: usize| {
            let (side, before) = (side >> level, (0..level).map(size).sum::<usize>());
            let blocks = file.get(HEADER + before..HEADER + before + size(level))?;
            let mut pixels = vec![0; side * side * 4];
            bc7::unpack(blocks, side, &mut pixels)?;
            Some((side, pixels))
        };
        let of = |(side, pixels): &(usize, Vec<u8>), k: usize| Self {
            levels: vec![(
                *side,
                pixels.as_chunks::<4>().0.iter().map(|own| f32::from(own[k]) / 255.0).collect(),
            )],
        };
        let (fine, coarse) = (read(0)?, read(coarse)?);
        Some([of(&fine, 0), of(&fine, 1), of(&coarse, 0)])
    }

    fn flat(&self, [x, y]: [f64; 2]) -> f64 {
        let (side, texels) = &self.levels[0];
        let ((x, right), (y, below)) = (near(x, *side), near(y, *side));
        let row = |y: usize| between(texels[y * side + x[0]], texels[y * side + x[1]], right);
        between(row(y[0]), row(y[1]), below).into()
    }

    fn at(&self, [x, y, z]: Rgb, level: f64) -> f64 {
        let level = level.clamp(0.0, (self.levels.len() - 1) as f64);
        let one = |level: usize| {
            let (side, texels) = &self.levels[level];
            let ((x, right), (y, below), (z, behind)) =
                (near(x, *side), near(y, *side), near(z, *side));
            let row = |y: usize, z: usize| {
                let at = (z * side + y) * side;
                between(texels[at + x[0]], texels[at + x[1]], right)
            };
            let slice = |z: usize| between(row(y[0], z), row(y[1], z), below);
            between(slice(z[0]), slice(z[1]), behind)
        };
        let share = level.fract() as f32;
        let first = one(level as usize);
        if share > 0.0 {
            between(first, one(level as usize + 1), share).into()
        } else {
            first.into()
        }
    }
}

/// What shines on the clouds.
pub struct Light {
    /// Towards the light as the scene has it, and where it really is.
    pub towards: Rgb,
    pub really: Rgb,
    /// LgtDiffuse, which is the light divided by pi.
    pub strength: Rgb,
    /// AmbientRadianceClearSH\[0\].
    pub around: Rgb,
}

/// The clouds of a document.
pub struct Clouds {
    rules: Rules,
    /// How much cloud there is, its kind, and coarsely whether there is any.
    weather: [Picture; 3],
    base: Picture,
    erosion: Picture,
    /// How dense a kind is by the height: across, down, texels.
    dense: (usize, usize, Vec<f32>),
    albedo: Rgb,
}

/// The file of a texture that a document names.
pub(crate) fn shipped(path: &str) -> String {
    let path = path.replace('\\', "/").to_lowercase();
    let stem = path.rsplit_once('.').map_or(path.as_str(), |own| own.0);
    format!("{stem}_0.dds")
}

/// Remap from a span to another.
fn turned(own: f64, from: f64, to: f64) -> f64 {
    (own - from) / (to - from)
}

/// ComputeHGPhase.
fn phase(g: f64, along: f64) -> f64 {
    (1.0 - g * g) / (4.0 * PI * (1.0 + g * g - 2.0 * g * along).powf(1.5))
}

impl Clouds {
    /// Those of the weather map *weather*. Err: what was not found.
    pub fn read(
        game: &Game,
        program: &Program,
        weather: &str,
        albedo: Rgb,
    ) -> Result<Self, String> {
        let bytes = |path: &str| game.bytes(path).map_err(|_| path.to_owned());
        let text =
            |path: &str| Ok::<_, String>(String::from_utf8_lossy(&bytes(path)?).into_owned());
        let clouds = text("data/shaders/include/functions_clouds.fxh")?;
        let rules = Rules::read(program, &text("data/shaders/fx/sky.fx")?, &clouds)?;
        let deep = |name: &str| {
            let path = format!("{FOLDER}{name}.dds");
            Picture::deep(&bytes(&path)?).ok_or(path)
        };
        let path = format!("{FOLDER}cloud_types.dds");
        let file = bytes(&path)?;
        let dense = || {
            let (down, across) = (number(&file, 12)?, number(&file, 16)?);
            let is_it = file.starts_with(b"DDS ") && number(&file, 88)? == 8 && across > 1;
            let texels = file.get(OLD_HEADER..OLD_HEADER + across.checked_mul(down)?)?;
            let texels = texels.iter().map(|own| f32::from(*own) / 255.0).collect();
            (is_it && down as f64 == rules.kind_row[1]).then_some((across, down, texels))
        };
        let dense = dense().ok_or(path)?;
        let path = shipped(weather);
        let weather = Picture::weather(&bytes(&path)?, rules.empty_level as usize).ok_or(path)?;
        Ok(Self {
            weather,
            base: deep("base_noise")?,
            erosion: deep("erosion_noise")?,
            dense,
            albedo,
            rules,
        })
    }

    /// ComputeCloudSampleHeight: 0 at the lower side of the clouds, 1 at the upper one.
    fn height(&self, at: Rgb) -> f64 {
        let rules = &self.rules;
        let [low, high] = rules.layer;
        let inner = (rules.dome * rules.dome + low * low) / (2.0 * rules.dome);
        let away = [at[0] - rules.start[0], at[1] - (low - inner), at[2] - rules.start[2]];
        (dot(away, away).sqrt() - inner) / (high - low)
    }

    /// SampleCloudDensity with SampleWeathermap, without detail.
    fn density(&self, at: Rgb, level: f64, height: f64) -> f64 {
        let rules = &self.rules;
        if !(0.0..=1.0).contains(&height) {
            return 0.0;
        }
        let place = [
            at[0] / rules.scale + rules.shifted[0],
            1.0 - (at[2] / rules.scale + rules.shifted[1]),
        ];
        let [cover, kind, any] = &self.weather;
        if any.flat(place) < rules.empty {
            return 0.0;
        }
        let cover = cover.flat(place);
        if cover < rules.least_cover {
            return 0.0;
        }
        let row = ((kind.flat(place).min(rules.kind_limit[0]) * rules.kind_limit[1]) as usize)
            .min(KINDS - 1);
        let kind = &rules.kinds[row];
        let own = self.base.at(at.map(|own| own / kind.base), level);
        let own = turned(own, 1.0 - self.dense_at(height, row), 1.0);
        let own = turned(own, 1.0 - self.erosion.at(at.map(|own| own / kind.erosion), level), 1.0);
        let own = turned(turned(own, kind.density, 1.0), 1.0 - cover, 1.0);
        // As on the card: what is no number becomes 0.
        if own > 0.0 { own.min(1.0) } else { 0.0 }
    }

    fn dense_at(&self, height: f64, row: usize) -> f64 {
        let (across, down, texels) = &self.dense;
        let at = (height * *across as f64 - 0.5).clamp(0.0, (across - 1) as f64);
        let first = (at as usize).min(across - 2);
        let texels = &texels[row.min(down - 1) * across..];
        between(texels[first], texels[first + 1], (at - first as f64) as f32).into()
    }

    /// CloudShadowMarch.
    fn shaded(&self, at: Rgb, level: f64, light: &Light) -> f64 {
        let one = |[much, far, coarser]: [f64; 3]| {
            let at = each(|k| at[k] + far * light.towards[k]);
            much * self.density(at, level + coarser, self.height(at))
        };
        self.rules.shadow.map(one).iter().sum()
    }

    /// CloudInscattering.
    fn lit(&self, light: &Light, phases: [f64; 2], height: f64, density: f64, shaded: f64) -> Rgb {
        let rules = &self.rules;
        let left = (-shaded).exp();
        let whole: f64 = rules.weights.iter().sum();
        let [first, second, third] = rules.weights.map(|own| own / whole);
        let own = first * left * phases[0]
            + second * left.powf(rules.powers[0]) * phases[1]
            + third * left.powf(rules.powers[1]);
        let back = (rules.back[0] + (rules.back[1] - rules.back[0]) * density) / PI;
        let own = (own * rules.brighter).max(back);
        let [from, to, low, high] = rules.by_height;
        let above = (low + (high - low) * turned(height, from, to)).clamp(0.0, 1.0);
        each(|k| {
            self.albedo[k] * (PI * light.strength[k] * own + rules.around * light.around[k] * above)
        })
    }

    /// What the *sky* shows in a direction, *behind*, with the clouds before it.
    pub fn over(&self, sky: &Sky, light: &Light, towards: Rgb, behind: Rgb) -> Rgb {
        let (rules, up) = (&self.rules, towards[1]);
        if up <= rules.lowest {
            return behind;
        }
        let mut found = Way::NEW;
        let mut at = rules.start;
        let mut gone = (rules.layer[0] - at[1]) / up;
        let (scatters, weakens) = sky.piece(rules.ground, towards, gone / rules.first_share);
        found.go(sky.clear(), scatters, weakens, gone);
        at = each(|k| at[k] + towards[k] * gone);

        let long = ((rules.layer[1] - rules.layer[0]) / up).min(rules.longest);
        let count =
            (rules.steps + (1.0 - up).powf(rules.more_steps[0]) * rules.more_steps[1]).floor();
        let along = dot(towards, light.really);
        let phases = rules.phases.map(|g| phase(g, along));
        let length = long / count;
        for _ in 0..count as u32 {
            at = each(|k| at[k] + towards[k] * length);
            gone += length;
            let level = (gone - rules.level[0]) / rules.level[1];
            let height = self.height(at);
            let density = self.density(at, level, height);
            let (mut scatters, mut weakens) = sky.piece(rules.ground, towards, gone);
            if density > 0.0 {
                let lit = self.lit(light, phases, height, density, self.shaded(at, level, light));
                scatters = each(|k| scatters[k] + density * lit[k]);
                weakens = weakens.map(|own| own + density);
            }
            found.go(sky.clear(), scatters, weakens, length);
        }
        let left = found.through.iter().sum::<f64>() / 3.0;
        if left >= rules.thin {
            return behind;
        }
        sky.at_least(up, each(|k| left * behind[k] + found.light[k]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_has_eight_or_six_steps() {
        // Every texel takes the third number.
        let packed = |first: u8, last: u8| {
            let chosen = (0..16).fold(0_u64, |own, at| own | 2 << (3 * at));
            let chosen = chosen.to_le_bytes();
            [first, last, chosen[0], chosen[1], chosen[2], chosen[3], chosen[4], chosen[5]]
        };
        assert!(unpacked(&packed(210, 0)).iter().all(|own| (own - 180.0 / 255.0).abs() < 1e-6));
        assert!(unpacked(&packed(0, 200)).iter().all(|own| (own - 40.0 / 255.0).abs() < 1e-6));
    }

    #[test]
    fn a_picture_goes_on_beyond_its_edges() {
        let own = Picture {
            levels: vec![(2, vec![0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0]), (1, vec![0.5])],
        };
        assert_eq!(own.at([0.25, 0.3, 0.9], 0.0), 0.0);
        assert_eq!(own.at([0.75, 0.3, 0.9], 0.0), 1.0);
        assert_eq!((own.at([1.0, 0.0, 0.0], 0.0), own.at([-0.25, 0.0, 0.0], 0.0)), (0.5, 1.0));
        assert_eq!((own.at([0.25, 0.0, 0.0], 0.5), own.at([0.25, 0.0, 0.0], 9.0)), (0.25, 0.5));
    }

    #[test]
    fn a_texture_is_found_under_its_shipped_name() {
        assert_eq!(shipped(r"data\Clouds\roman_01.png"), "data/clouds/roman_01_0.dds");
    }

    /// ANNO_GAMES: folders of games, `;` between them. Every light of Anno 117 at noon.
    #[test]
    #[ignore = "needs the games"]
    fn the_clouds_of_all_lights_are_read() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let own = Game::open(folder.as_ref())
                .ok()
                .filter(|own| own.which == crate::game::Which::Anno117);
            let Some(game) = own else { continue };
            let program = Program::open(&game.exe()).unwrap();
            let folder = crate::daylight_117::FOLDER;
            let names = game.names().filter(|own| own.starts_with(folder) && own.ends_with(".xml"));
            let mut found = std::collections::BTreeMap::<String, usize>::new();
            for name in names {
                let own = crate::daylight::Document::read(&game, name).unwrap();
                *found.entry(own.path("weathermap")).or_default() += 1;
            }
            for (path, count) in found {
                let told = match Clouds::read(&game, &program, &path, [1.0; 3]) {
                    _ if path.is_empty() => "none named".to_owned(),
                    Ok(own) => {
                        println!("{:?}", own.rules);
                        "read".to_owned()
                    }
                    Err(why) => format!("NOT FOUND: {why}"),
                };
                println!("{count:4} {path}: {told}");
            }
        }
    }
}
