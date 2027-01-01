//! Where Anno117.exe has the numbers of its shade in corners: the twin of app/ambient_occlusion_117.py. The level of
//! Lighting gives the counts, and from its third on a larger radius (0x14a1e7bf0).
use crate::game::{Game, Which};
use crate::occlusion::{Counts, Dice, InCode, Occlusion, lighting, turns, view_distance};
use crate::operands::{float, loads, pointed, written};
use crate::program::Program;

const SETTINGS: &str = "data/base/config/engine/enginesettings/default.xml";

/// The settings [+0x19c .. +0x1c4]. The store at +0x1ac is 64 bits wide: it clears +0x1b0, the near depth, too.
const STORES: &str = "c7879c010000????????c787a0010000????????c787a4010000????????c787a8010000????????\
                      48c787ac010000????????c787b4010000????????c787b8010000????????c787bc010000????????\
                      c787c0010000????????c787c4010000????????";
const QUALITY: &str = "c68198010000??4183e8010f84????????c78148010000????????c781c8010000????????\
                       c781cc010000????????c781d0010000????????c7819c010000????????c681d8010000??\
                       c681fc010000??4183f80174??c78140010000????????66c78144010000????c781d4010000????????";
/// Behind it the size of the third level; then the second level, and what the lowest writes.
const THIRD: &str = "c78140010000????????c781d4010000????????";
const SECOND: &str = "c6814301000001c78148010000????????c781c8010000????????c781cc010000????????\
                      c781d0010000????????c781d4010000????????c681d8010000??eb18c681";
const LOWEST: &str = "c7814801000001000000c68198010000??c681fc";
const NEAREST: &str = "c781a4010000db0f493fc781a8010000????????c781ac010000????????";
const SEED: &str = "b9????????c5782948b8c5782950a8e8????????488b35????????488d9d24010000c57b100d????????\
                    c57a1015????????bf????????";
const RAND: &str = "694828????????81c1????????894828c1e9??81e1????????";
const FACTORS: &str = "c57a1005????????c5fa1035????????488b15????????c5fa102d????????c57a100d????????c5fa1025????????";

/// Err: what was not found.
pub(crate) fn read(game: &Game) -> Result<Occlusion, String> {
    let program = &Program::open(&game.exe())?;
    let farthest = view_distance(game, SETTINGS, None)?;
    let missing = |what: &str| format!("{what} of the shade in corners in the exe");
    let settings = written(program, 0x1_422A_7FA4, STORES, [6, 16, 26, 36, 47, 57, 67, 77, 87, 97]);
    let settings = settings.ok_or_else(|| missing("the settings"))?.map(float);
    let [
        usual,
        bias,
        power,
        sharpness,
        near_sharpness,
        far_depth,
        small_scale,
        large_scale,
        foreground,
        background,
    ] = settings;
    let quality = counts(program).ok_or_else(|| missing("the quality"))?;
    let [nearest] = written(program, 0x1_4AE9_6955, NEAREST, [16])
        .ok_or_else(|| missing("the nearest distance"))?;
    let dice = dice(program).ok_or_else(|| missing("the table of turns"))?;
    Ok(Occlusion {
        is_on: quality.is_on,
        radius: quality.radius.unwrap_or(usual),
        bias,
        power,
        sharpness,
        near_sharpness,
        near_depth: 0.0,
        far_depth,
        small_scale,
        large_scale,
        foreground,
        background,
        nearest: float(nearest),
        farthest,
        code: in_code(program).ok_or_else(|| missing("the formula"))?,
        directions: quality.directions,
        steps: quality.steps,
        kernel: quality.kernel,
        is_adaptive: quality.is_adaptive,
        shrink: quality.shrink,
        turns: turns(&dice, quality.directions),
    })
}

/// 0x14a1e7bf0. +0x1d4 divides the size of the shade, rounded up (0x1425f5561): 1 at the best level, 2 at the two below
/// it. What is smaller is made full again at the end ("SSAO Upsample", 0x1423d70bc).
fn counts(program: &Program) -> Option<Counts> {
    let whole = u32::from_le_bytes;
    let [on, directions, steps, kernel, radius, adaptive, shrink] =
        written(program, 0x1_4A1E_7C4D, QUALITY, [6, 33, 43, 53, 63, 73, 112])?;
    let level = lighting(Which::Anno117);
    let mut own = Counts {
        is_on: on[0] != 0,
        directions: whole(directions),
        steps: whole(steps),
        kernel: whole(kernel),
        is_adaptive: adaptive[0] != 0,
        shrink: whole(shrink),
        radius: Some(float(radius)),
    };
    if level == 2 {
        own.shrink = whole(written(program, 0x1_4A1E_7CE0, THIRD, [16])?[0]);
    }
    if level < 2 {
        let [directions, steps, kernel, shrink, adaptive] =
            written(program, 0x1_4A1E_7D00, SECOND, [23, 33, 43, 53, 63])?;
        let [directions, steps, kernel, shrink] = [directions, steps, kernel, shrink].map(whole);
        own = Counts {
            directions,
            steps,
            kernel,
            shrink,
            is_adaptive: adaptive[0] != 0,
            radius: None,
            ..own
        };
    }
    if level == 0 {
        own.is_on = written(program, 0x1_4A1E_7D49, LOWEST, [16])?[0][0] != 0;
        own.shrink = 1; // nothing is written there, and nothing is drawn
    }
    Some(own)
}

fn dice(program: &Program) -> Option<Dice> {
    let [seed, rows] = written(program, 0x1_423D_7AC6, SEED, [1, 51])?.map(u32::from_le_bytes);
    let [multiplier, increment, shift, mask] =
        written(program, 0x1_55C6_EEB9, RAND, [3, 9, 18, 21])?;
    let (at, code) = program.located(0x1_423D_7AC6, SEED)?;
    Some(Dice {
        seed,
        rows,
        multiplier: u32::from_le_bytes(multiplier),
        increment: u32::from_le_bytes(increment),
        shift: shift[0].into(),
        mask: u32::from_le_bytes(mask),
        range: f64::from_le_bytes(pointed(program, at, &code, 42, 42)?), // movsd: a double
        two_pi: float(pointed(program, at, &code, 50, 50)?),
    })
}

fn in_code(program: &Program) -> Option<InCode> {
    let one = |at, code: &str, end| loads(program, at, code, [end]).map(|[own]| own);
    let [one_, four, minus_one, epsilon, half] =
        loads(program, 0x1_423D_7EC1, FACTORS, [8, 16, 31, 39, 47])?;
    let fifth = one(0x1_423D_7FE0, "c5fa1082c0010000c5fa5989b4000000c5f2590d????????", 24)?;
    let again = one(0x1_423D_810F, "c5f25992b4010000c5ea591d????????", 16)?;
    (fifth == again).then_some(InCode {
        one: one_,
        four,
        minus_one,
        epsilon,
        half,
        minus_two: one(0x1_423D_7F5A, "c5ba5ed8c5e2590d????????c5ea58c2", 12)?,
        radius_scale: one(0x1_423D_7F95, "c5fa10829c010000c5fa590d????????c5b25fd1", 16)?,
        fifth,
        two_fifths: one(0x1_423D_8020, "c5fa1082c4010000c5fa5989b4000000c5f2590d????????", 24)?,
        power_max: one(0x1_423D_805D, "c5fa100d????????c5f2c2c501c4e3514ac100", 8)?,
        near_depth_scale: one(0x1_423D_80DF, "c5f25992b0010000c5ea5905????????", 16)?,
        large_factor: one(0x1_423D_8192, "c5fa100d????????c5f828b42480000000c5d259d2", 8)?,
    })
}
