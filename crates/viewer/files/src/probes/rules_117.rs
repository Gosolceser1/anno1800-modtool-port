//! Anno 117's numbers for the soft darkening around buildings: the twin of app/probe_rules_117.py.
//!
//! PROVEN (Anno117.exe; the functions by their addresses in the older build that was analysed): the manager's
//! constructor 0x14ad44b50 sets the strengths and 0x142563a80 hands them to the shaders with the fading distance. A cell
//! of the volume starts with the ground's own occlusion in its lowest layer (0x142451080), gets every grid added, which
//! are kept in signed bytes (0x142450c80, 0x1424513c0), and is stored in signed bytes again (0x142451cb0). 0x14ad46dd0
//! leaves out objects by a flag and by their height. The Lighting setting (0x14a079c20) switches the darkening on at its
//! best level, and off when rays are traced instead; the bounced light stays off at every level.
use super::{LookUp, ProbeRules, sum};
use crate::game::{Game, Which};
use crate::occlusion;
use crate::operands::{float, pointed, written};
use crate::program::Program;

const STRENGTH: &str = "be????????0335????????89b34c010000c78350010000????????";
const GROUND: &str = "c5fa103d????????c441782943b8c57a1005????????c44178294ba8c44178295398\
                      c44178295b88c57a101d????????c4417829ab68ffffffc57a102d????????";

fn four(own: [u8; 16]) -> [f64; 4] {
    std::array::from_fn(|at| float(std::array::from_fn(|byte| own[4 * at + byte])))
}

/// Two loads of four numbers, one after the other.
fn fours(program: &Program, address: u64, code: &str) -> Option<[[f64; 4]; 2]> {
    let (at, code) = program.located(address, code)?;
    Some([four(pointed(program, at, &code, 8, 8)?), four(pointed(program, at, &code, 16, 16)?)])
}

pub(super) fn read(game: &Game, look: LookUp) -> Result<ProbeRules, String> {
    let program = Program::open(&game.exe()).map_err(|_| "Anno117.exe")?;
    let missing = |name: &str| format!("the probes of Anno 117: {name}");
    // The strength is split in two numbers that the constructor adds.
    let strength = || {
        let (at, code) = program.located(0x1_4AEB_769E, STRENGTH)?;
        let first = u32::from_le_bytes(code.get(1..5)?.try_into().ok()?);
        let second = u32::from_le_bytes(pointed(&program, at, &code, 11, 11)?);
        let maximum = float(code.get(23..27)?.try_into().ok()?);
        Some((float(first.wrapping_add(second).to_le_bytes()), maximum))
    };
    let (strength, maximum) = strength().ok_or_else(|| missing("strength"))?;
    let fade =
        written(&program, 0x1_4256_5524, "c78760020000????????c78764020000????????", [6, 16]);
    let fade = fade.ok_or_else(|| missing("fade"))?.map(float);
    let byte = |at, code, own: usize| Some(program.located(at, code)?.1[own]);
    let layers = byte(0x1_4245_2D8B, "41ffc44183fc??0f8c????????4c8d9c24", 6)
        .ok_or_else(|| missing("layers"))?;
    let skip = "f7433c????????0f85????????c4c17a1086d8000000c5fa595354";
    let [skip] = written(&program, 0x1_4AEC_20DD, skip, [3]).ok_or_else(|| missing("flag"))?;
    let quality = || {
        let (at, end) = if occlusion::lighting(game.which) > 2 {
            (0x1_4A1E_7CC1, "c781")
        } else {
            (0x1_4A1E_7D71, "c681ed")
        };
        let code = program.located(at, &format!("66c781ec010000????c681ee010000??{end}"))?.1;
        Some((code[7], code[15] != 0))
    };
    let (is_on, reflections) = quality().ok_or_else(|| missing("quality"))?;
    if byte(0x1_4A1E_7D81, "c681ed010000??83796c", 6) != Some(0) {
        return Err(missing("bounced light off"));
    }
    let ground = || {
        let (at, code) = program.located(0x1_4245_2271, GROUND)?;
        let one = |end| Some(float(pointed(&program, at, &code, end, end)?));
        Some(sum::ground(one(8)?, one(22)?, one(65)?))
    };
    let ground = ground().ok_or_else(|| missing("ground"))?;
    let [kept, step] = fours(&program, 0x1_4245_1E6E, "c57a6f05????????c5fa6f3d????????")
        .ok_or_else(|| missing("grids"))?;
    let [steps, ranges] = fours(&program, 0x1_4245_2EAB, "c5fa6f25????????c5fa6f2d????????")
        .ok_or_else(|| missing("packing"))?;
    if kept != ranges || (1.0 / step[0]).round() != steps[0] {
        return Err(missing("grids and volume alike"));
    }
    let height = "c5fa595354c5fa100d????????c5f82fca";
    let least = || {
        let (at, code) = program.located(0x1_4AEC_20F3, height)?;
        Some(float(pointed(&program, at, &code, 13, 13)?))
    };
    Ok(ProbeRules {
        which: Which::Anno117,
        strength: if is_on != 0 { strength } else { 0.0 },
        maximum,
        reflections,
        bounce: 0.0,
        fade,
        layers: layers.into(),
        ranges,
        steps: steps[0],
        rounds_grids: true,
        ground,
        skip_flag: u32::from_le_bytes(skip),
        least_height: least().ok_or_else(|| missing("height"))?,
        look,
    })
}
