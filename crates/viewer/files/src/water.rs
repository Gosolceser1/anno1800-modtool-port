//! What all water of a game shares: the pictures of foam and noise that the engine binds, and the small waves of Anno
//! 1800. The twin of app/water_waves.py. What a material says of its own is in `layers::Water`.
//! The ripples of Anno 117 are in ripples_117.rs.
use crate::game::{Game, Which};
use crate::operands::{loads, place};
use crate::program::Program;
use crate::shadow::{find, words};

/// How Anno 1800 makes the slopes of its waves from their heights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveClock {
    /// How often it goes through all heights in a second (cWaveTime).
    pub rate: f64,
    /// The sizes that the picture of the slopes has.
    pub sizes: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Waters {
    /// Its shader works out what the water swallows in another way.
    pub is_117: bool,
    /// Names of shipped files.
    pub foam: Option<String>,
    pub noise: Option<String>,
    /// Anno 1800: the heights of the small waves, a slice for each moment.
    pub waves: Option<(String, WaveClock)>,
    /// The upward part of a wave's normal, before it is made one long.
    pub wave_height: Option<f64>,
    /// Anno 117 has it in its shader; None: a material says it.
    pub reflectivity: Option<f64>,
    /// Whether the slopes of the small waves are there for the shader: whoever draws them says so. Without them the water
    /// keeps its normal map.
    pub moves: bool,
    /// What was NOT FOUND.
    pub missing: Vec<&'static str>,
}

const SHADER: &str = "data/shaders/fx/model_water.fx";
const STRENGTH_117: &str = "data/shaders/include/functions_water.fxh";
/// Where the paths are taken: `lea rdx, [path]` (0x141EC35B9 cWaterFoamMap, 0x141E6679A cNoiseTex2, 0x141D169A0
/// cSmallWaveDisplacementMapY); in Anno 117 `lea rax` for the foam (0x14260c8d0) and rdx for cNoiseTex2 (0x1425634e0).
/// The call or the next instruction behind it belongs to the pattern, so that another path does not fit.
const FOAM_1800: (u64, &str) = (0x1_41EC_35B9, "48 8d 15 ?? ?? ?? ?? 48 8d 4d e0 e8");
const NOISE_1800: (u64, &str) = (0x1_41E6_679A, "48 8d 15 ?? ?? ?? ?? 48 8d 4d 00 e8");
const WAVES_1800: (u64, &str) = (0x1_41D1_69A0, "48 8d 15 ?? ?? ?? ?? 48 8d 4d 27 e8");
const FOAM_117: (u64, &str) = (0x1_4260_C9A1, "48 8d 05 ?? ?? ?? ?? 48 89 45 c7");
const NOISE_117: (u64, &str) = (0x1_4256_3700, "48 8d 15 ?? ?? ?? ?? 48 8d 4d 2f e8");
/// 0x141daa5b0: clock += milliseconds / divisor * rate.
const CLOCK_1800: (u64, &str) = (0x1_41DA_A5DA, "f3 0f 5e 05 ?? ?? ?? ?? f3 0f 59 05");
/// 0x141d157b0 describes the pictures of the slopes: or eax, <sizes>.
const SIZES_1800: (u64, &str) = (0x1_41D1_623A, "83 c8 ?? 89 44 24 40");
const MILLISECONDS: f64 = 1000.0; // in a second: what the clock counts in

impl Waters {
    pub fn read(game: &Game) -> Self {
        let mut own = Self { is_117: game.which == Which::Anno117, ..Self::default() };
        match Program::open(&game.exe()) {
            Ok(program) => {
                let path = |at| path(&program, at).and_then(|name| game.pick(&name));
                match game.which {
                    Which::Anno1800 => {
                        (own.foam, own.noise) = (path(FOAM_1800), path(NOISE_1800));
                        own.waves = path(WAVES_1800).zip(clock(&program));
                        if own.waves.is_none() {
                            own.missing.push("the small waves of the water");
                        }
                    }
                    Which::Anno117 => (own.foam, own.noise) = (path(FOAM_117), path(NOISE_117)),
                }
            }
            Err(_) => own.missing.push("the exe, for the water"),
        }
        if own.foam.is_none() {
            own.missing.push("the foam of the water");
        }
        if own.noise.is_none() {
            own.missing.push("the noise of the water");
        }
        let mut text = game.bytes(SHADER).unwrap_or_default();
        if game.which == Which::Anno117 {
            text.push(b'\n');
            text.extend(game.bytes(STRENGTH_117).unwrap_or_default());
        }
        own.numbers(&String::from_utf8_lossy(&text), game.which);
        own
    }

    fn numbers(&mut self, text: &str, which: Which) {
        let own = words(text);
        let one = |pattern: &str| find(&own, pattern).map(|own| own[0]);
        match which {
            Which::Anno1800 => {
                self.wave_height = one("float3 ( gradientSmall . x , # , gradientSmall . y )");
            }
            Which::Anno117 => {
                let strength = one("define MODEL_WATER_WAVE_NORMAL_STRENGTH #");
                self.wave_height = strength.filter(|&own| own > 0.0).map(|own| 1.0 / own);
                // The shader has a number in the place of the material's cBaseReflectivity.
                self.reflectivity = one("fresnel0 = #");
                if self.reflectivity.is_none() {
                    self.missing.push("how much the water mirrors");
                }
            }
        }
        if self.wave_height.is_none() {
            self.missing.push("how high the small waves of the water are");
        }
    }
}

fn path(program: &Program, (address, code): (u64, &str)) -> Option<String> {
    let (at, code) = program.located(address, code)?;
    let at = place(at, &code, 7, 7)?;
    program.wide_text(at).map(|own| own.to_lowercase())
}

fn clock(program: &Program) -> Option<WaveClock> {
    let [divisor, rate] =
        loads(program, CLOCK_1800.0, &format!("{} ?? ?? ?? ??", CLOCK_1800.1), [8, 16])?;
    let (_, code) = program.located(SIZES_1800.0, SIZES_1800.1)?;
    let sizes = u32::from(code[2]);
    (divisor > 0.0 && sizes > 0).then_some(WaveClock { rate: MILLISECONDS / divisor * rate, sizes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_game_has_its_numbers_in_its_shader() {
        let mut own = Waters::default();
        own.numbers("normalize(float3(gradientSmall.x, 64, gradientSmall.y)).xzy", Which::Anno1800);
        assert_eq!((own.wave_height, own.reflectivity), (Some(64.0), None));
        let text = "#define MODEL_WATER_WAVE_NORMAL_STRENGTH 0.5f\n fresnel0\t = 0.04; // MATERIAL_CONSTANT(x)";
        own.numbers(text, Which::Anno117);
        assert_eq!((own.wave_height, own.reflectivity), (Some(2.0), Some(0.04)));
        assert!(own.missing.is_empty());
        own.numbers("", Which::Anno117);
        assert_eq!((own.wave_height, own.missing.len()), (None, 2));
    }
}
