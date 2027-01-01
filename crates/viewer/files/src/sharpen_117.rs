//! How Anno 117 sharpens its picture when nothing makes it larger: AMD CAS on the light of the scene
//! (posteffect_fsr.fx csAmdOldCasSharpenOnly). The twin of app/sharpen_117.py.
use crate::color_table_117::white_point;
use crate::game::{Game, Which};
use crate::operands::{float, written};
use crate::program::Program;
use crate::shadow::{find, words};

const EDGES: &str = "data/shaders/fx/smaa.fx";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sharpen {
    /// The weight of the neighbours at full strength; less than 0.
    pub peak: f64,
    /// How bright a light of 1 is, in nits.
    pub white_point: f64,
    /// How much brightness must change to be an edge, which is not sharpened.
    pub edge: f64,
}

/// Err: what was not found.
pub fn read(game: &Game) -> Result<Sharpen, String> {
    if game.which != Which::Anno117 {
        return Err("Anno 1800 does not sharpen".into());
    }
    let program = Program::open(&game.exe())?;
    let peak = written(&program, 0x1_4265_5017, "c74748????????89574cc5fa114f5044895754", [3]);
    let edges = words(&String::from_utf8_lossy(&game.bytes(EDGES)?));
    Ok(Sharpen {
        peak: peak.map(|[raw]| float(raw)).ok_or("the strength of the sharpening in the exe")?,
        white_point: white_point(game).ok_or("the white point in the shaders")?,
        edge: find(&edges, "define PARAM_THRESHOLD #").ok_or(EDGES)?[0],
    })
}
