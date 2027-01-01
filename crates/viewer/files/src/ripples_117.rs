//! The numbers of Anno 117's small waves: the highest band of the engine's ocean simulation (cWaveGradients, slice
//! NUM_OCEAN_BANDS - 1), which model_water.fx takes its ripples from, and the light on the ground below water. The twin
//! of app/wave_settings_117.py.
//!
//! The game turns the wind, and the waves with it (`Wind`); until somebody tells it, it is the way that the wind object
//! is made with.
use crate::color_table_117::define;
use crate::daylight_117::FOLDER;
use crate::game::{Game, Which};
use crate::operands::{float, written};
use crate::program::Program;
use crate::shadow::words;

#[derive(Clone, Debug, PartialEq)]
pub struct Ripples {
    /// Texels a side, and how many sizes the picture of the slopes has.
    pub size: u32,
    pub sizes: u32,
    /// Metres a side, and the least and largest wave number in it.
    pub patch: f64,
    pub waves: [f64; 2],
    /// The slice; the phases begin with it.
    pub band: u32,
    /// The clock of the waves when a session begins, in seconds.
    pub start: f64,
    pub wind: [f64; 2],
    pub fetch: f64,
    pub wind_speed: f64,
    pub directionality: f64,
    pub depth: f64,
    pub seed: u32,
    /// The numbers of the formula, by the names in `STATEMENTS`.
    pub numbers: Vec<(String, f64)>,
}

const SIMULATION: &str = "data/shaders/fx/ocean_simulation.fx";
const MODEL_WATER: &str = "data/shaders/fx/model_water.fx";
const FUNCTIONS: &str = "data/shaders/include/functions.fxh";
const FUNCTIONS_WATER: &str = "data/shaders/include/functions_water.fxh";
const CONSTANTS_WATER: &str = "data/shaders/include/constants_water.fxh";
const DEFINES: &str = "data/shaders/include/defines.fxh";

/// Shipped statements; an @name stands where a number is read. A changed formula fits none of them.
const STATEMENTS: [(&str, &str); 21] = [
    (
        SIMULATION,
        "float gamma = @gamma; float sigma = (omega <= omegaP) ? @sigma_below : @sigma_above;",
    ),
    (SIMULATION, "float g = @gravity;"),
    (SIMULATION, "return alpha * g2/omega5 * exp(@peak_falloff * frac4) * pow(gamma, r);"),
    (SIMULATION, "if (omega_h <= @shallow_end)"),
    (SIMULATION, "phi = omega_h2/@shallow_divisor;"),
    (SIMULATION, "else if (omega_h < @deep_start)"),
    (SIMULATION, "phi = 1.0 - @deep_curve * (@deep_centre - omega_h)*(2.0 - omega_h);"),
    (
        SIMULATION,
        "if (frac < @spread_low_end) { beta = @spread_low_scale * pow(frac, @spread_low_power); } \
         else if (frac < @spread_mid_end) { beta = @spread_mid_scale * pow(frac, @spread_mid_power); } \
         else { beta = pow(@spread_high_base, @spread_high_offset + @spread_high_scale \
         * exp(@spread_high_decay * log(frac * frac))); }",
    ),
    (SIMULATION, "float donelanBanner = @spread_share * beta * sechValue * sechValue / tanhValue;"),
    (SIMULATION, "float alpha = @alpha_scale * pow((U * U) / (F * g), @alpha_power);"),
    (SIMULATION, "float omegaP = @peak_scale * pow((g * g)/(U * F), @peak_power);"),
    (SIMULATION, "h0 *= sqrt(@energy_scale * tmaWavenumber * dirSpread * deltaK * deltaK);"),
    (SIMULATION, "float distX = @difference_span * gridSpacing;"),
    (
        FUNCTIONS,
        "uint TeaRand(uint v0, uint v1) { const uint delta = @tea_delta; \
         const uint k[4] = { @tea_key0, @tea_key1, @tea_key2, @tea_key3 }; \
         v0 += ((v1 << @tea_left) + k[0]) ^ (v1 + delta) ^ ((v1 >> @tea_right) + k[1]);",
    ),
    (FUNCTIONS_WATER, "if (u1 < @gauss_floor)"),
    (FUNCTIONS_WATER, "return sqrt(@gauss_scale * log(u1)) * cos(2*PI * u2);"),
    (DEFINES, "#define METERS_PER_WORLD_UNIT @meters_per_unit"),
    (CONSTANTS_WATER, "#define IOR_AIR @ior_air"),
    (CONSTANTS_WATER, "#define IOR_WATER @ior_water"),
    (
        MODEL_WATER,
        "const float offsetWS = @caustic_step * cBand3PatchDims / (scale * GetTextureSize(cWaveGradients).x \
         * METERS_PER_WORLD_UNIT);",
    ),
    (
        MODEL_WATER,
        "return @caustic_base + @caustic_share * pow(@caustic_top - min(sum / weight, 1), @caustic_power);",
    ),
];

const BAND: (u64, &str) = (
    0x1_4260_B1D7,
    "c7 02 ?? ?? ?? ?? c7 42 04 ?? ?? ?? ?? c7 42 08 ?? ?? ?? ?? 48 83 44 24 78 0c eb",
);
const SIZE: (u64, &str) = (0x1_4235_325C, "c7 45 c7 ?? ?? ?? ?? 4c 89 41 30 4c 8d 79 18 49 bd");
const SIZES: (u64, &str) = (0x1_4235_3544, "c7 44 24 20 ?? ?? ?? ?? 41 b1 1e 45 0f b6 c1 b2 1c");
const START: (u64, &str) = (
    0x1_4AFA_A0F3,
    "c7 83 ?? ?? ?? ?? ?? ?? ?? ?? c7 83 ?? ?? ?? ?? ff ff ff ff c5 f8 77 48 8b 5c 24 30",
);
/// A 64-bit store of a number of 32 bits with its sign: x, and y above it.
const WIND: (u64, &str) = (
    0x1_4257_124F,
    "48 c7 47 54 ?? ?? ?? ?? c7 47 44 ?? ?? ?? ?? c7 47 48 ?? ?? ?? ?? 48 c7 47 5c ?? ?? ?? ?? 89 77 64 48 c7 47 68",
);

impl Ripples {
    /// For the light document *name*, whose <Water> says how the sea of its region is. Err: what was NOT FOUND.
    pub fn read(game: &Game, name: &str) -> Result<Self, String> {
        if game.which != Which::Anno117 {
            return Err("the ripples are those of Anno 117".into());
        }
        let text =
            |name: &str| Ok::<_, String>(String::from_utf8_lossy(&game.bytes(name)?).into_owned());
        let document = text(&format!("{FOLDER}{}.xml", name.to_lowercase()))?;
        let [fetch, wind_speed, directionality, depth, seed] = sea(&document)?;
        let mut numbers = Vec::new();
        let mut last = ("", Vec::new());
        for (file, statement) in STATEMENTS {
            if last.0 != file {
                last = (file, words(&text(file)?));
            }
            numbers
                .extend(fits(&last.1, statement).ok_or_else(|| format!("in {file}: {statement}"))?);
        }
        let program = Program::open(&game.exe())?;
        let one = |(at, code), place, what: &str| {
            let [found] =
                written(&program, at, code, [place]).ok_or(format!("{what} in the exe"))?;
            Ok::<_, String>(found)
        };
        let [patch, least, most] = written(&program, BAND.0, BAND.1, [2, 9, 16])
            .ok_or("the band of the waves in the exe")?
            .map(float);
        let wind = one(WIND, 4, "the first way of the wind")?;
        let above = if i32::from_le_bytes(wind) < 0 { [0xFF; 4] } else { [0; 4] };
        let bands = define(game, b"NUM_OCEAN_BANDS\0")
            .filter(|&own| own >= 1.0)
            .ok_or("NUM_OCEAN_BANDS")?;
        let size = u32::from_le_bytes(one(SIZE, 3, "the size of the waves")?);
        if !(2..=4096).contains(&size) || !size.is_power_of_two() {
            return Err(format!("waves on a grid of {size}"));
        }
        Ok(Self {
            size,
            sizes: u32::from_le_bytes(one(SIZES, 4, "the sizes of the waves")?),
            patch,
            waves: [least, most],
            band: bands as u32 - 1,
            start: float(one(START, 6, "when the waves begin")?),
            wind: [wind, above].map(float),
            fetch,
            wind_speed,
            directionality,
            depth,
            seed: seed as u32,
            numbers,
        })
    }

    pub fn number(&self, name: &str) -> f64 {
        self.numbers.iter().find(|own| own.0 == name).map_or(0.0, |own| own.1)
    }

    /// CalculateModelWaterCausticIntensity: tiles a unit of the world, the step between two samples for a scale of 1,
    /// and how light bends.
    pub fn caustic(&self) -> [f64; 3] {
        let metres = self.number("meters_per_unit");
        let step = self.number("caustic_step") * self.patch / (f64::from(self.size) * metres);
        [metres / self.patch, step, self.number("ior_air") / self.number("ior_water")]
    }

    /// And how bright that makes the ground.
    pub fn caustic_curve(&self) -> [f64; 4] {
        ["caustic_base", "caustic_share", "caustic_top", "caustic_power"]
            .map(|name| self.number(name))
    }
}

/// How the sea near the coast is. Closing tags are written "</>", so the end of the block cannot be looked for.
fn sea(document: &str) -> Result<[f64; 5], String> {
    let water = document.split_once("<Water>").map_or("", |own| own.1);
    let mut found = [0.0; 5];
    let tags = [
        "CoastalWaveFetch",
        "CoastalWaveWindSpeed",
        "CoastalWaveDirectionality",
        "CoastalWaveOceanDepth",
        "WaveSeed",
    ];
    for (own, tag) in found.iter_mut().zip(tags) {
        let rest = water.split_once(&format!("<{tag}>")).map(|own| own.1);
        let text = rest.and_then(|own| own.split('<').next());
        *own = text
            .and_then(|own| own.trim().parse().ok())
            .ok_or_else(|| format!("{tag} of the light document"))?;
    }
    Ok(found)
}

/// The numbers in *text* at the @names of the *statement*, where that first fits.
fn fits(text: &[String], statement: &str) -> Option<Vec<(String, f64)>> {
    let pattern = words(statement);
    (0..text.len()).find_map(|start| {
        let (mut found, mut at) = (Vec::new(), start);
        let mut wanted = pattern.iter();
        while let Some(own) = wanted.next() {
            if own == "@" {
                let sign = if text.get(at)? == "-" { -1.0 } else { 1.0 };
                at += usize::from(sign < 0.0);
                found.push((wanted.next()?.clone(), sign * number(text.get(at)?)?));
            } else if text.get(at)? != own {
                return None;
            }
            at += 1;
        }
        Some(found)
    })
}

fn number(word: &str) -> Option<f64> {
    match word.strip_prefix("0x") {
        Some(digits) => u32::from_str_radix(digits, 16).ok().map(f64::from),
        None => word.trim_end_matches(['f', 'F']).parse().ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_statement_gives_its_numbers_and_a_changed_one_none() {
        let text = words("x = 1; if (a < 0.5f) // no\n { y = -2.0 * pow(a, 0xff); }");
        let found = fits(&text, "if (a < @first) { y = @second * pow(a, @third); }").unwrap();
        let numbers: Vec<f64> = found.iter().map(|own| own.1).collect();
        assert_eq!((numbers, found[1].0.as_str()), (vec![0.5, -2.0, 255.0], "second"));
        assert_eq!(fits(&text, "if (a > @first)"), None);
    }

    #[test]
    fn the_sea_is_that_of_the_water() {
        let rest = "<CoastalWaveWindSpeed>2</><CoastalWaveDirectionality>0.5</><CoastalWaveOceanDepth>3</>";
        let text = format!("<WaveSeed>1</><Water><CoastalWaveFetch> 9 </>{rest}<WaveSeed>7</>");
        assert_eq!(sea(&text), Ok([9.0, 2.0, 0.5, 3.0, 7.0]));
        assert!(sea("<Water>").is_err());
    }
}
