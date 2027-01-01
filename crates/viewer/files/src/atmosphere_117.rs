//! The sky of Anno 117, worked out from the air: the passes csComputeTransmittanceLUT, csComputeMultiscatLUT,
//! csComputeAtmosphericLight, csComputeSky and csConvolveSkyIrradianceSH of sky.fx with functions_atmosphere.fxh, on
//! the processor. Their numbers are read from the shipped shaders, what a document leaves out from the exe.
//!
//! The faults of the shaders stay: the table of the repeatedly scattered light leaves the scattering of the custom
//! layer out of what weakens the light.
//!
//! PROVEN: 0x1425efb83 to 0x1425efd93 fill cbAtmosphere from the block of a document. They divide every length by its
//! Scale and multiply every strength by it, so the shaders walk and compare in the units of the game, not in metres.
//!
//! PROVEN: cSkyStrength is 1 (0x1425f12f0, 0x1425f13af); 0x1425efd8b writes MoonLight as cAtmosphereMoonStrength.
//! MoonSkyStrength, written behind it (0x1425efda7) as cAtmosphereMoonScatterFactor, darkens the moon in the distant air
//! and on the clouds only (environment.fx, LgtSky); csComputeSky does not use it, so it is not read here.
//!
//! PROVEN: the sizes of the two tables are what 0x142475e50 makes them with; the sky's own is in `sky_cube_117`.
use std::f64::consts::{PI, TAU};

use crate::cfg::Node;
use crate::cores::shared;
use crate::daylight::{Rgb, each};
use crate::operands::written;
use crate::program::Program;
use crate::shadow::{find, words};

/// The numbers in the shaders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    /// Across and down of the table of what is left of light, and of the one of repeatedly scattered light.
    tables: [[usize; 2]; 2],
    sun_radius: f64,
    lowest_repeated: f64,
    lowest_moon: f64,
    clear: f64,
    through_steps: f64,
    directions: f64,
    fewest: f64,
    most: f64,
    per_length: f64,
    ground: f64,
    lowest_sun: f64,
    faintest_sun: f64,
    pub moon_scatters: [f64; 2],
    pub moon_shines: [f64; 2],
    pub sun_shines: [f64; 2],
    step: f64,
    growth: f64,
    lit_above: f64,
    projected: [f64; 9],
    evaluated: [f64; 9],
}

impl Rules {
    fn tables(program: &Program) -> Option<[[usize; 2]; 2]> {
        let first =
            written(program, 0x142475EAC, "c7442450????????41bd01000000c744245401000100", [4])?;
        let second =
            written(program, 0x142476051, "c7442430????????c744243401000100c7442438ffff0200", [4])?;
        let sizes = [first[0], second[0]].map(|own| {
            [[own[0], own[1]], [own[2], own[3]]].map(|own| usize::from(u16::from_le_bytes(own)))
        });
        sizes.iter().flatten().all(|own| (1..=4096).contains(own)).then_some(sizes)
    }

    /// From the texts of functions_atmosphere.fxh, functions_volumetric.fxh, sky.fx and functions.fxh. Err: the
    /// pattern that is not there.
    pub fn read(
        program: &Program,
        air: &str,
        volume: &str,
        sky: &str,
        common: &str,
    ) -> Result<Self, String> {
        let tables = Self::tables(program).ok_or("the tables of the sky in the exe")?;
        let [air, volume, sky, common] = [air, volume, sky, common].map(plain_words);
        let one = |from: &[String], pattern: &str| {
            find(from, pattern).map(|own| own[0]).ok_or_else(|| pattern.to_owned())
        };
        let two = |from: &[String], pattern: &str| {
            find(from, pattern).map(|own| [own[0], own[1]]).ok_or_else(|| pattern.to_owned())
        };
        let clear = two(&volume, "if ( dot ( extinction , extinction ) < # * #")?;
        let [twice, thirds] = two(&common, "a1 = # * PI / #")?;
        let quarter = one(&common, "a2 = PI / #")?;
        let (mut projected, mut evaluated) = ([0.0; 9], [0.0; 9]);
        for (at, (projected, evaluated)) in projected.iter_mut().zip(&mut evaluated).enumerate() {
            *projected = one(&sky, &format!("skySH [ SkySHIndex ( dtID . xy , {at} ) ] * = #"))?;
            let (band, share) = match at {
                0 => ("a0", PI),
                1..4 => ("a1", twice * PI / thirds),
                _ => ("a2", PI / quarter),
            };
            *evaluated = share * one(&common, &format!("{band} * # * shCoeffs [ {at} ]"))?;
        }
        Ok(Self {
            tables,
            sun_radius: one(&air, "sunAngularRadius = #")?,
            lowest_repeated: -one(&air, "define ATMOSPHERE_MULTISCAT_MIN_MU_S - #")?,
            lowest_moon: -one(&air, "muNThreshold = - #")?,
            clear: clear[0] * clear[1],
            through_steps: one(&sky, "sampleCount = #")?,
            directions: one(&sky, "define ATMOSPHERE_MULTISCAT_SPHERE_SAMPLES #")?,
            fewest: one(&sky, "minRaySamples = #")?,
            most: one(&sky, "maxRaySamples = #")?,
            per_length: one(&sky, "maxRaySamples , saturate ( # * dist )")?,
            ground: one(&sky, "define GROUND_HEIGHT #")?,
            lowest_sun: one(&sky, "minMuS = #")?,
            faintest_sun: one(&sky, "minTransSun = #")?,
            moon_scatters: two(&air, "* LinearStep ( # , # , cDayNight . w )")?,
            moon_shines: two(&sky, "moonStrength = LinearStep ( # , # , cDayNight . w )")?,
            sun_shines: two(&sky, "sunStrength = LinearStep ( # , # , cDayNight . z )")?,
            step: one(&sky, "float stepLength = #")?,
            growth: one(&sky, "stepLength * = #")?,
            lit_above: one(&sky, "if ( dir . y > # ) { const float l = length")?,
            projected,
            evaluated,
        })
    }

    /// The first of the nine numbers of `even_light` as the game keeps it (AmbientRadianceSH).
    pub fn first_kept(&self, even: &[Rgb; 9]) -> Rgb {
        even[0].map(|own| own * PI / self.evaluated[0])
    }

    /// csConvolveSkyIrradianceSH and EvalSH9Cosine divided by PI: the light of a whole sky as it is *seen* by the direction of a
    /// surface, in the terms 1, y, z, x, xz, yz, 3yy-1, xy, xx-zz of the scene shader.
    pub fn even_light(&self, points: usize, seen: impl Fn(Rgb) -> Rgb + Sync) -> [Rgb; 9] {
        let sides = shared(6 * points, |row| {
            let (side, down) = (row / points, place(row % points, points));
            let mut found = ([[0.0; 3]; 9], 0.0);
            for across in (0..points).map(|own| place(own, points)) {
                let long = 1.0 + across * across + down * down;
                let weight = 4.0 / (long.sqrt() * long);
                let towards = cube(side, across, down).map(|own| own / long.sqrt());
                let light = seen(towards);
                for (sum, term) in found.0.iter_mut().zip(terms(towards)) {
                    *sum = each(|k| sum[k] + light[k] * weight * term);
                }
                found.1 += weight;
            }
            found
        });
        let weight: f64 = sides.iter().map(|own| own.1).sum();
        let own: [Rgb; 9] = std::array::from_fn(|at| {
            let share = 4.0 * PI / weight * self.projected[at] * self.evaluated[at] / PI;
            each(|k| sides.iter().map(|own| own.0[at][k]).sum::<f64>() * share)
        });
        for_scene(own)
    }
}

/// The words of a shader; whole numbers without their `u`.
pub(crate) fn plain_words(text: &str) -> Vec<String> {
    let plain = |word: String| match word.strip_suffix('u') {
        Some(own) if own.parse::<u32>().is_ok() => own.to_owned(),
        _ => word,
    };
    words(text).into_iter().map(plain).collect()
}

/// PhysicalAtmosphere of a document, as cbAtmosphere has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    bottom: f64,
    top: f64,
    pub sun: Rgb,
    albedo: Rgb,
    mie_scatters: f64,
    mie_absorbs: f64,
    /// cAtmosphereMieAbsorption without the strength of Mie; the shader multiplies the custom layer by it.
    mie_absorbs_plain: f64,
    mie_height: f64,
    mie_g: f64,
    rayleigh: Rgb,
    rayleigh_height: f64,
    ozone: Rgb,
    ozone_height: f64,
    ozone_width: f64,
    custom_scatters: Rgb,
    custom_absorbs: Rgb,
    custom_height: f64,
    custom_width: f64,
    custom_strength: f64,
}

/// What the exe writes before it reads a document, by the place in the block (its constructor).
pub fn defaults(program: &Program) -> Option<[f64; 25]> {
    // mov dword [rcx + place], number
    const PLACES: [u8; 24] = [
        0x04, 0x08, 0x0C, 0x10, 0x14, 0x18, 0x1C, 0x20, 0x28, 0x24, 0x2C, 0x30, 0x34, 0x38, 0x3C,
        0x40, 0x44, 0x48, 0x4C, 0x50, 0x54, 0x58, 0x5C, 0x60,
    ];
    let code: String = PLACES.iter().map(|place| format!("c741{place:02x}????????")).collect();
    let (_, code) = program.located(0x14A3BBD9E, &format!("c701????????{code}"))?;
    let number = |at: usize| Some(f64::from(f32::from_le_bytes(*code.get(at..)?.first_chunk()?)));
    let mut found = [0.0; 25];
    found[0] = number(2)?;
    for (at, place) in PLACES.iter().enumerate() {
        found[usize::from(*place) / 4] = number(6 + 7 * at + 3)?;
    }
    Some(found)
}

impl Air {
    /// None: the document has no air, or no Scale for it.
    pub fn read(document: &Node, defaults: &[f64; 25]) -> Option<Self> {
        let block = document.find("physicalatmosphere");
        let scale = block?.number("scale").filter(|own| *own > 0.0)?;
        let known = |place: usize| defaults[place / 4];
        let one =
            |tag: &str, without: f64| block.and_then(|own| own.number(tag)).unwrap_or(without);
        let three = |tag: &str, without: Rgb| {
            let found = block
                .and_then(|own| own.child(tag))
                .map(|own| ["x", "y", "z"].map(|axis| own.number(axis)));
            found.and_then(|own| Some([own[0]?, own[1]?, own[2]?])).unwrap_or(without)
        };
        let row = |place: usize| each(|k| known(place + 4 * k));
        let [sun, mie, rayleigh, ozone] = [
            one("sunstrength", known(0x14)),
            one("miestrength", known(0x34)) * scale,
            one("rayleighstrength", known(0x48)) * scale,
            one("ozonestrength", known(0x58)) * scale,
        ];
        Some(Self {
            bottom: known(0) / scale,
            top: known(0x04) / scale,
            sun: three("sunirradiance", row(0x08)).map(|own| own * sun),
            albedo: three("groundalbedo", row(0x18)),
            mie_scatters: known(0x24) * mie,
            mie_absorbs: known(0x28) * mie,
            mie_absorbs_plain: known(0x28),
            mie_height: one("miescaleheight", known(0x2C)) / scale,
            mie_g: one("mieg", known(0x30)),
            rayleigh: three("rayleighscattering", row(0x38)).map(|own| own * rayleigh),
            rayleigh_height: one("rayleighscaleheight", known(0x44)) / scale,
            ozone: row(0x4C).map(|own| own * ozone),
            ozone_height: known(0x60) / scale,
            ozone_width: known(0x5C) / scale,
            custom_scatters: three("customscattering", [0.0; 3]),
            custom_absorbs: three("customabsorption", [0.0; 3]),
            custom_height: one("customheight", 0.0) / scale,
            custom_width: one("customwidth", 0.0) / scale,
            custom_strength: one("customstrength", 0.0) * scale,
        })
    }

    /// How much there is at a height of what: Rayleigh, Mie, ozone, the custom layer.
    fn density(&self, height: f64) -> [f64; 4] {
        let custom = if self.custom_width > 0.0 && self.custom_strength > 0.0 {
            self.custom_strength * (-(height - self.custom_height).abs() / self.custom_width).exp()
        } else {
            0.0
        };
        let ozone = (1.0 - (height - self.ozone_height).abs() / self.ozone_width).max(0.0);
        [(-height / self.rayleigh_height).exp(), (-height / self.mie_height).exp(), ozone, custom]
    }

    fn weakens(&self, [rayleigh, mie, ozone, custom]: [f64; 4]) -> Rgb {
        let mie = (self.mie_scatters + self.mie_absorbs) * mie;
        each(|k| {
            let own = (self.custom_scatters[k] + self.custom_absorbs[k]) * custom;
            mie + self.rayleigh[k] * rayleigh + self.ozone[k] * ozone + own
        })
    }

    /// How far it is from the radius *r* to a shell, where *up* is the cosine to the zenith.
    fn beyond(r: f64, up: f64, shell: f64) -> f64 {
        (r * r * (up * up - 1.0) + shell * shell).max(0.0).sqrt()
    }

    fn up_to_top(&self, r: f64, up: f64) -> f64 {
        (-r * up + Self::beyond(r, up, self.top)).max(0.0)
    }

    /// The way to the end of the air, and whether that is the ground.
    fn way(&self, r: f64, up: f64) -> (f64, bool) {
        if up < 0.0 && r * r * (up * up - 1.0) + self.bottom * self.bottom >= 0.0 {
            ((-r * up - Self::beyond(r, up, self.bottom)).max(0.0), true)
        } else {
            (self.up_to_top(r, up), false)
        }
    }

    /// The radius after a way.
    fn after(r: f64, up: f64, way: f64) -> f64 {
        (way * way + 2.0 * r * up * way + r * r).max(0.0).sqrt()
    }
}

fn size(own: Rgb) -> f64 {
    own.iter().map(|one| one * one).sum::<f64>().sqrt()
}

pub(crate) fn dot(a: Rgb, b: Rgb) -> f64 {
    (0..3).map(|k| a[k] * b[k]).sum()
}

/// LinearStep of the shaders.
pub fn step([from, to]: [f64; 2], own: f64) -> f64 {
    ((own - from) / (to - from)).clamp(0.0, 1.0)
}

/// Light along a way, and what is left of light from its end.
pub(crate) struct Way {
    pub(crate) light: Rgb,
    pub(crate) through: Rgb,
}

impl Way {
    pub(crate) const NEW: Self = Self { light: [0.0; 3], through: [1.0; 3] };

    /// IntegrateStep.
    pub(crate) fn go(&mut self, clear: f64, light: Rgb, weakens: Rgb, length: f64) {
        if dot(weakens, weakens) < clear {
            return;
        }
        for k in 0..3 {
            let left = (-weakens[k] * length).exp();
            self.light[k] += self.through[k] * light[k] * (1.0 - left) / weakens[k];
            self.through[k] *= left;
        }
    }
}

/// A table that is read between its texels, both places from 0 to 1.
struct Table {
    across: usize,
    down: usize,
    texels: Vec<Rgb>,
}

impl Table {
    /// Every texel by its places; the cores share the rows.
    fn new([across, down]: [usize; 2], texel: impl Fn(f64, f64) -> Rgb + Sync) -> Self {
        let place = |at: usize, count: usize| at as f64 / (count - 1) as f64;
        let row = |y: usize| {
            (0..across).map(|x| texel(place(x, across), place(y, down))).collect::<Vec<_>>()
        };
        Self { across, down, texels: shared(down, row).concat() }
    }

    fn at(&self, x: f64, y: f64) -> Rgb {
        let near = |own: f64, count: usize| {
            let own = own.clamp(0.0, 1.0) * (count - 1) as f64;
            let first = (own as usize).min(count - 2);
            (first, own - first as f64)
        };
        let ((x, right), (y, below)) = (near(x, self.across), near(y, self.down));
        let row = |y: usize| {
            let at = y * self.across + x;
            each(|k| self.texels[at][k] * (1.0 - right) + self.texels[at + 1][k] * right)
        };
        let (upper, lower) = (row(y), row(y + 1));
        each(|k| upper[k] * (1.0 - below) + lower[k] * below)
    }
}

/// A light at the sky: towards it, and its strength.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub towards: Rgb,
    pub strength: Rgb,
}

/// The tables of an air, the same at all hours.
pub struct Tables {
    /// What is left of light that comes from outside, by the way to the top and the height.
    through: Table,
    /// Light that was scattered more than once, by the height of the sun and the own height.
    repeated: Option<Table>,
}

impl Tables {
    pub fn new(air: &Air, rules: &Rules) -> Self {
        let whole = (air.top * air.top - air.bottom * air.bottom).sqrt();
        // RayFromTransmittanceUV
        let through = Table::new(rules.tables[0], |x, y| {
            let rho = whole * y;
            let r = (rho * rho + air.bottom * air.bottom).sqrt();
            let nearest = air.top - r;
            let way = nearest + x * (rho + whole - nearest);
            let up = if way == 0.0 {
                1.0
            } else {
                (whole * whole - rho * rho - way * way) / (2.0 * r * way)
            };
            weakened(air, rules, r, up.clamp(-1.0, 1.0))
        });
        let mut own = Self { through, repeated: None };
        let none = [0.0; 3];
        let sky = Sky::new(air, rules, &own, none, None, none, 0.0);
        let repeated = Table::new(rules.tables[1], |x, y| {
            let sun = rules.lowest_repeated + x * (1.0 - rules.lowest_repeated);
            sky.scattered_again(air.bottom + y * (air.top - air.bottom), sun)
        });
        own.repeated = Some(repeated);
        own
    }
}

/// The sky with its tables.
pub struct Sky<'a> {
    air: &'a Air,
    rules: &'a Rules,
    tables: &'a Tables,
    pub sun: Lamp,
    /// The moon, while it scatters.
    pub moon: Option<Lamp>,
    /// GroundColorAmbient and MinimumSkyLight.
    pub ground: Rgb,
    pub least: f64,
}

impl<'a> Sky<'a> {
    pub fn new(
        air: &'a Air,
        rules: &'a Rules,
        tables: &'a Tables,
        sun: Rgb,
        moon: Option<Lamp>,
        ground: Rgb,
        least: f64,
    ) -> Self {
        Self {
            air,
            rules,
            tables,
            sun: Lamp { towards: sun, strength: air.sun },
            moon,
            ground,
            least,
        }
    }

    /// LookupTransmittanceToSun: what is left of the light of a lamp whose cosine to the zenith is *up*.
    fn to_lamp(&self, r: f64, up: f64) -> Rgb {
        let (top, bottom) = (self.air.top, self.air.bottom);
        let whole = (top * top - bottom * bottom).sqrt();
        let rho = (r * r - bottom * bottom).max(0.0).sqrt();
        let nearest = top - r;
        let found = self
            .tables
            .through
            .at((self.air.up_to_top(r, up) - nearest) / (rho + whole - nearest), rho / whole);
        let sine = bottom / r;
        let horizon = -(1.0 - sine * sine).max(0.0).sqrt();
        let edge = sine * self.rules.sun_radius;
        let seen = step([-edge, edge], up - horizon);
        found.map(|own| own * seen * seen * (3.0 - 2.0 * seen))
    }

    /// A texel of csComputeMultiscatLUT.
    fn scattered_again(&self, r: f64, sun: f64) -> Rgb {
        let (air, rules) = (self.air, self.rules);
        let even = 1.0 / (4.0 * PI);
        let count = rules.directions as u32;
        let (mut light, mut again) = ([0.0; 3], [0.0; 3]);
        for at in 0..count {
            let up = -1.0 + 2.0 * f64::from(at.reverse_bits()) / 2f64.powi(32);
            let side =
                (1.0 - up * up).max(0.0).sqrt() * (f64::from(at) / f64::from(count) * TAU).cos();
            let along = up * sun + side * (1.0 - sun * sun).max(0.0).sqrt();
            let (way, is_ground) = air.way(r, up);
            let steps = (rules.fewest
                + (rules.most - rules.fewest) * (rules.per_length * way).clamp(0.0, 1.0))
            .floor();
            let length = way / steps;
            let (mut lit, mut full) = (Way::NEW, Way::NEW);
            for at in 0..steps as u32 {
                let gone = f64::from(at) * length;
                let here = Air::after(r, up, gone).clamp(air.bottom, air.top);
                let above = ((r * sun + gone * along) / here).clamp(-1.0, 1.0);
                let [rayleigh, mie, ozone, custom] = air.density(here - air.bottom);
                // As shipped: without what the custom layer scatters.
                let others = air.weakens([rayleigh, mie, ozone, 0.0]);
                let weakens =
                    each(|k| others[k] + (air.custom_absorbs[k] + air.mie_absorbs_plain) * custom);
                let scatters = each(|k| {
                    air.mie_scatters * mie
                        + air.rayleigh[k] * rayleigh
                        + air.custom_scatters[k] * custom
                });
                let sun = self.to_lamp(here, above);
                full.go(rules.clear, scatters, weakens, length);
                lit.go(rules.clear, each(|k| scatters[k] * even * sun[k]), weakens, length);
            }
            if is_ground {
                let above = ((r * sun + way * along) / air.bottom).clamp(-1.0, 1.0);
                let sun = self.to_lamp(air.bottom, above);
                for k in 0..3 {
                    lit.light[k] += lit.through[k] * air.albedo[k] * sun[k] * above.max(0.0) / PI;
                }
            }
            for k in 0..3 {
                light[k] += lit.light[k] * even;
                again[k] += full.light[k] * even;
            }
        }
        let share = 4.0 * PI / f64::from(count);
        each(|k| light[k] * share / (1.0 - again[k] * share))
    }

    /// csComputeSky: what is seen from the ground in a direction.
    pub fn seen(&self, towards: Rgb) -> Rgb {
        let (air, rules) = (self.air, self.rules);
        let (r, up) = (air.bottom + rules.ground, towards[1]);
        let (way, is_ground) = air.way(r, up);
        let lamps: Vec<_> = std::iter::once((&self.sun, f64::NEG_INFINITY))
            .chain(self.moon.as_ref().map(|moon| (moon, rules.lowest_moon)))
            .map(|(lamp, lowest)| {
                let along = dot(lamp.towards, towards);
                let (g, even) = (air.mie_g, 3.0 * (1.0 + along * along) / (16.0 * PI));
                let mie = (1.0 - g * g) / (4.0 * PI * (1.0 + g * g - 2.0 * g * along).powf(1.5));
                (lamp, lowest, along, even, mie)
            })
            .collect();
        let mut found = Way::NEW;
        let (mut gone, mut length) = (0.0, rules.step);
        while gone < way {
            let here = Air::after(r, up, gone).clamp(air.bottom, air.top);
            let density = air.density(here - air.bottom);
            let (rayleigh, mie) =
                (air.rayleigh.map(|own| own * density[0]), air.mie_scatters * density[1]);
            let mut light = [0.0; 3];
            for (at, &(lamp, lowest, along, by_rayleigh, by_mie)) in lamps.iter().enumerate() {
                let above = ((r * lamp.towards[1] + gone * along) / here).clamp(-1.0, 1.0);
                if above <= lowest {
                    continue;
                }
                let lit = self.to_lamp(here, above);
                let again = self.again(here, above);
                for k in 0..3 {
                    // The custom layer scatters the sun alone.
                    let custom = if at == 0 { air.custom_scatters[k] * density[3] } else { 0.0 };
                    let once = mie * by_mie + rayleigh[k] * by_rayleigh + custom;
                    light[k] += lamp.strength[k] * (once * lit[k] + again[k] * (rayleigh[k] + mie));
                }
            }
            found.go(rules.clear, light, air.weakens(density), length);
            gone += length;
            length *= rules.growth;
        }
        if is_ground {
            let above =
                ((r * self.sun.towards[1] + way * lamps[0].2) / air.bottom).clamp(-1.0, 1.0);
            let lit = self.to_lamp(air.bottom, above);
            let share = above.max(0.0) / PI;
            return each(|k| {
                found.light[k] + found.through[k] * self.ground[k] * lit[k] * air.sun[k] * share
            });
        }
        self.at_least(up, found.light)
    }

    /// Light from above the horizon, not darker than MinimumSkyLight.
    pub(crate) fn at_least(&self, up: f64, light: Rgb) -> Rgb {
        let own = size(light);
        let is_dark = up > self.rules.lit_above && own > 0.0 && own < self.least;
        if is_dark { light.map(|one| one * self.least / own) } else { light }
    }

    /// The least strength that Way::go counts.
    pub(crate) fn clear(&self) -> f64 {
        self.rules.clear
    }

    /// SampleAtmosphere without ozone and moon, as csAddReflectedClouds asks for it: what the air scatters towards the
    /// eye and what it takes away, after a way that starts that high above the *ground*.
    pub(crate) fn piece(&self, ground: f64, towards: Rgb, gone: f64) -> (Rgb, Rgb) {
        let (air, sun) = (self.air, &self.sun);
        let r = air.bottom + ground;
        let here = Air::after(r, towards[1], gone).clamp(air.bottom, air.top);
        let along = dot(sun.towards, towards);
        let above = ((r * sun.towards[1] + gone * along) / here).clamp(-1.0, 1.0);
        let [rayleigh, mie, _, custom] = air.density(here - air.bottom);
        let (g, even) = (air.mie_g, 3.0 * (1.0 + along * along) / (16.0 * PI));
        let by_mie = (1.0 - g * g) / (4.0 * PI * (1.0 + g * g - 2.0 * g * along).powf(1.5));
        let (lit, again, dust) =
            (self.to_lamp(here, above), self.again(here, above), air.mie_scatters * mie);
        let scatters = each(|k| {
            let gas = air.rayleigh[k] * rayleigh;
            let once = dust * by_mie + gas * even + air.custom_scatters[k] * custom;
            sun.strength[k] * (once * lit[k] + again[k] * (gas + dust))
        });
        (scatters, air.weakens([rayleigh, mie, 0.0, custom]))
    }

    fn again(&self, r: f64, up: f64) -> Rgb {
        let lowest = self.rules.lowest_repeated;
        let height = step([self.air.bottom, self.air.top], r);
        self.tables
            .repeated
            .as_ref()
            .map_or([0.0; 3], |own| own.at(step([lowest, 1.0], up), height))
    }

    /// csComputeAtmosphericLight: the light on the ground, by the shares of the sun and of *moon*.
    pub fn shining(&self, sun_share: f64, moon: Lamp, moon_share: f64) -> Rgb {
        let r = self.air.bottom + self.rules.ground;
        let mut left = self.to_lamp(r, self.sun.towards[1].max(self.rules.lowest_sun));
        let own = size(left);
        if own > 0.0 && own < self.rules.faintest_sun {
            left = left.map(|one| one * self.rules.faintest_sun / own);
        }
        let by_moon = self.to_lamp(r, moon.towards[1]);
        each(|k| {
            (left[k] * self.air.sun[k] * sun_share + moon.strength[k] * by_moon[k] * moon_share)
                / PI
        })
    }
}

/// The middle of a place of a side, from -1 to 1.
fn place(at: usize, points: usize) -> f64 {
    (2 * at + 1) as f64 / points as f64 - 1.0
}

fn cube(side: usize, a: f64, b: f64) -> Rgb {
    match side {
        0 => [1.0, a, b],
        1 => [-1.0, a, b],
        2 => [a, 1.0, b],
        3 => [a, -1.0, b],
        4 => [a, b, 1.0],
        _ => [a, b, -1.0],
    }
}

/// The nine terms of the game's shaders.
fn terms([x, y, z]: Rgb) -> [f64; 9] {
    [1.0, y, z, x, x * y, y * z, 3.0 * z * z - 1.0, x * z, x * x - y * y]
}

/// Those nine as the ones of the scene shader. On a sphere 3zz-1 = -(3yy-1)/2 - 3(xx-zz)/2 and
/// xx-yy = -(3yy-1)/2 + (xx-zz)/2.
fn for_scene(own: [Rgb; 9]) -> [Rgb; 9] {
    let height = each(|k| -(own[6][k] + own[8][k]) / 2.0);
    let side = each(|k| (own[8][k] - 3.0 * own[6][k]) / 2.0);
    [own[0], own[1], own[2], own[3], own[7], own[5], height, own[4], side]
}

/// A texel of csComputeTransmittanceLUT.
fn weakened(air: &Air, rules: &Rules, r: f64, up: f64) -> Rgb {
    let length = air.up_to_top(r, up) / rules.through_steps;
    let mut sum = [0.0; 4];
    for at in 0..=rules.through_steps as u32 {
        let is_end = at == 0 || f64::from(at) == rules.through_steps;
        let weight = if is_end { length / 2.0 } else { length };
        let density = air.density(Air::after(r, up, f64::from(at) * length) - air.bottom);
        for (sum, own) in sum.iter_mut().zip(density) {
            *sum += weight * own.clamp(0.0, 1.0);
        }
    }
    air.weakens(sum).map(|own| (-own).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terms_of_the_game_are_those_of_the_scene() {
        let own: [Rgb; 9] =
            std::array::from_fn(|at| [at as f64 + 1.0, 0.5 - at as f64, 0.25 * at as f64]);
        let turned = for_scene(own);
        for towards in [[0.6, 0.0, 0.8], [0.48, 0.6, 0.64], [-0.8, 0.6, 0.0], [0.0, -1.0, 0.0]] {
            let [x, y, z] = towards;
            let scene = [1.0, y, z, x, x * z, y * z, 3.0 * y * y - 1.0, x * y, x * x - z * z];
            for k in 0..3 {
                let sum = |own: [Rgb; 9], by: [f64; 9]| {
                    own.iter().zip(by).map(|(a, b)| a[k] * b).sum::<f64>()
                };
                assert!((sum(own, terms(towards)) - sum(turned, scene)).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn a_table_is_read_between_its_texels() {
        let own = Table::new([3, 2], |x, y| [x, y, x * y]);
        assert_eq!(own.at(0.25, 0.5), [0.25, 0.5, 0.125]);
        assert_eq!(own.at(2.0, -1.0), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn whole_numbers_lose_their_mark() {
        let own = plain_words("uint menu = 64u; // 3");
        assert_eq!(own, ["uint", "menu", "=", "64", ";"]);
    }
}
