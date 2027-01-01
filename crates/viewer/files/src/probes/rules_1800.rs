//! Anno 1800's numbers for the darkening and the bounced light around buildings: the twin of app/probe_rules_1800.py.
//!
//! PROVEN (Anno1800.exe): the manager's constructor 0x141e873e0 sets the strengths, 0x141e678a0 hands them to the
//! shaders with the fading distance. A cell of the volume starts with the ground's own occlusion in its lowest layer
//! (0x141ef67f0), gets every object's grid added (0x141ef6ae0) and is stored in signed bytes (0x141ef74e0). 0x141e88e10
//! leaves out objects by a flag and by their height. The menu's Lighting setting (0x14f8db900) switches the darkening on
//! from its second-best level and the bounced light at the best.
use super::{LookUp, ProbeRules, sum};
use crate::game::{Game, Which};
use crate::occlusion;
use crate::operands::{float, loads, pointed, written};
use crate::program::Program;

fn four(own: [u8; 16]) -> [f64; 4] {
    std::array::from_fn(|at| float(std::array::from_fn(|byte| own[4 * at + byte])))
}

pub(super) fn read(game: &Game, look: LookUp) -> Result<ProbeRules, String> {
    let program = Program::open(&game.exe()).map_err(|_| "Anno1800.exe")?;
    let missing = |name: &str| format!("the probes of Anno 1800: {name}");
    let strength = "c78734010000????????c78738010000????????48c7873c010000????????";
    let strength = written(&program, 0x1_41E8_7492, strength, [6, 16, 27])
        .ok_or_else(|| missing("strength"))?;
    let [strength, maximum, bounce] = strength.map(float);
    let fade =
        written(&program, 0x1_41E6_7E8D, "c787a0020000????????c787a4020000????????", [6, 16]);
    let fade = fade.ok_or_else(|| missing("fade"))?.map(float);
    let layers =
        program.located(0x1_41EF_7471, "4183fc??0f8c").ok_or_else(|| missing("layers"))?.1[3];
    let [skip] = written(&program, 0x1_41E8_8FED, "f74038????????0f85", [3])
        .ok_or_else(|| missing("flag"))?;
    let at = match occlusion::lighting(game.which) {
        0 | 1 => 0x1_4F8D_BA32,
        2 => 0x1_4F8D_B9C1,
        _ => 0x1_4F8D_B9A9,
    };
    let quality = || {
        let (at, code) = program.located(at, "668b0d????????6681f1????66898f94010000")?;
        let own: [u8; 2] = pointed(&program, at, &code, 7, 7)?;
        Some([own[0] ^ code[10], own[1] ^ code[11]])
    };
    let [is_on, bounces] = quality().ok_or_else(|| missing("quality"))?.map(|own| own != 0);
    let one = |name, at, code, end| {
        Ok::<_, String>(loads(&program, at, code, [end]).ok_or_else(|| missing(name))?[0])
    };
    let three = one("ground", 0x1_41EF_6896, "f3440f100d????????", 9)?;
    let share = one("ground's share", 0x1_41EF_68A9, "f3440f101d????????", 9)?;
    let whole = one("ground's one", 0x1_41EF_68C7, "f3440f1035????????", 9)?;
    let packing = || {
        let (at, code) = program.located(0x1_41EF_76A4, "0f2815????????0f281d????????")?;
        Some([
            four(pointed(&program, at, &code, 7, 7)?),
            four(pointed(&program, at, &code, 14, 14)?),
        ])
    };
    let [ranges, steps] = packing().ok_or_else(|| missing("packing"))?;
    Ok(ProbeRules {
        which: Which::Anno1800,
        strength: if is_on { strength } else { 0.0 },
        maximum,
        reflections: is_on,
        bounce: if bounces { bounce } else { 0.0 },
        fade,
        layers: layers.into(),
        ranges,
        steps: steps[0],
        rounds_grids: false,
        ground: sum::ground(three, share, whole),
        skip_flag: u32::from_le_bytes(skip),
        least_height: one("height", 0x1_41E8_9008, "f30f1005????????0f2fc1", 8)?,
        look,
    })
}
