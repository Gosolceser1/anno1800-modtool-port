//! Streams: water, sparks, molten metal and tall flames, each particle one long ribbon back along the way it came
//! (LineType 1). Each game has the numbers in its own shader and exe; the twin of `rules` in app/particle_lines.py,
//! where the proof is.
//! What trails (LineType 2) need beside that: trail_rules.rs.
use crate::game::{Game, Which};
use crate::operands::{loads, place, pointed};
use crate::program::Program;
use crate::shadow::{find, words};

/// LineType of a stream.
pub const MARCHING: i64 = 1;
const NAME: &[u8; 28] = b"PARTICLE_LINE_SEGMENT_COUNT\0";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamRules {
    pub pieces: u32,
    /// How long a piece is, as a share of the material's LineLength.
    pub step: f64,
    /// The share of a line in which it fades in.
    pub brightest: f64,
    /// How far the normal turns to the side.
    pub bend: f64,
}

impl StreamRules {
    /// None: NOT FOUND, and no stream is drawn.
    pub fn read(game: &Game) -> Option<Self> {
        let functions = match game.which {
            Which::Anno1800 => "data/shaders/include/functions_particle.fxh",
            Which::Anno117 => "data/shaders/fx/particle_bindless.fx",
        };
        let text = String::from_utf8_lossy(&game.bytes(functions).ok()?).into_owned();
        let [brightest, bend] = in_shader(&text)?;
        let program = Program::open(&game.exe()).ok()?;
        let (pieces, step) = match game.which {
            Which::Anno1800 => (pieces_1800(&program)?, step_1800(&program)?),
            Which::Anno117 => (pieces_117(&program)?, step_117(&program)?),
        };
        (pieces > 1 && step > 0.0).then_some(Self { pieces, step, brightest, bend })
    }
}

fn in_shader(text: &str) -> Option<[f64; 2]> {
    let own = words(text);
    let brightest = find(&own, "HIGHEST_INTENSITY_AT = #")?[0];
    let bend = find(
        &own,
        "normalVS = normalize ( lerp ( float3 ( 0 , 0 , - 1 ) , positionOffsetVSNorm , # )",
    )?[0];
    Some([brightest, bend])
}

/// The value of the define and its name go to the shader together.
fn pieces_1800(program: &Program) -> Option<u32> {
    let (start, code) = program.located(0x1_41D9_708A, "4c8d0d????????4c8d05????????483b5310")?;
    let name: [u8; NAME.len()] = pointed(program, start, &code, 14, 14)?;
    let value: [u8; 4] = program.exactly(place(start, &code, 7, 7)?)?;
    (&name == NAME).then(|| u32::from_le_bytes(value))
}

fn step_1800(program: &Program) -> Option<f64> {
    let code = "807b5801896b5c7515f30f1087c8000000f30f5905????????f30f11435c";
    loads(program, 0x1_4F9C_76CA, code, [25]).map(|own| own[0])
}

/// A ribbon is drawn with two corners at each end of a piece and six indices for each.
fn pieces_117(program: &Program) -> Option<u32> {
    let (_, code) = program.located(0x1_425A_48B7, "b004b10641b0??41b1??")?;
    let (corners, indices) = (u32::from(*code.get(6)?), u32::from(*code.get(9)?));
    let pieces = (corners / 2).checked_sub(1)?;
    (indices == 6 * pieces).then_some(pieces)
}

fn step_117(program: &Program) -> Option<f64> {
    let code = "80bbd4000000014489a3d80000007518c5fa108700020000c5fa5905????????c5fa1183d8000000";
    loads(program, 0x1_4263_2FFE, code, [32]).map(|own| own[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_says_two_numbers() {
        let text = "const float HIGHEST_INTENSITY_AT\t= 0.3;\nfloat3 normalVS = normalize(lerp(float3(0,0,-1), \
                    positionOffsetVSNorm, 0.7));";
        assert_eq!(in_shader(text), Some([0.3, 0.7]));
        assert_eq!(in_shader("HIGHEST_INTENSITY_AT = 0.3;"), None);
    }
}
