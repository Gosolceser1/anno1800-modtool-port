//! Anno 117's bloom, the light around what is very bright, with its lens flare: the numbers of light.fx's techniques.
//! The twin of app/bloom_117.py, where it is told how they were found.
//!
//! The document's BloomThreshold goes to the shader as it is written, or what its structure starts with when it has
//! none; everything else is set once by the constructor of the manager. The document's BloomBias (0x14042e810) and
//! BloomBrightness are not used.
use crate::daylight::Document;
use crate::game::{Game, Which};
use crate::operands::{float, loads, pointed, written};
use crate::program::Program;
use crate::shadow::{find, words};

const FOLDER: &str = "data/base/config/engine/ambientsettings/";
const EFFECT: &str = "data/shaders/fx/light.fx";
/// What the lens has on it; the exe names lensdirt2.png.
pub const LENS_DIRT: &str = "data/base/graphics/engine/lens/lensdirt2_0.dds";
/// What the flags of the manager must have, and must not, for the way it is drawn here. With: dirt, both sorts of
/// flare and their blur. Without: a threshold for each sample, the other norm, no bloom at all.
const WITH: u32 = 0x8 | 0x20 | 0x40 | 0x80;
const WITHOUT: u32 = 0x1 | 0x2 | 0x10;

/// The lens flare: a size of the picture mirrored through its middle, as fading ghosts and a ring.
#[derive(Clone, Debug, PartialEq)]
pub struct Flare {
    pub strength: f64,
    pub ghost_strength: f64,
    pub halo_strength: f64,
    pub dispersal: f64,
    pub halo_size: f64,
    /// How far red and blue drift apart, in pixels.
    pub distortion: f64,
    /// Which size on the way down it mirrors.
    pub level: usize,
    pub ghosts: i32,
    /// How far each sample is off, in pixels, and its weight; the middle one first.
    pub blur: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bloom {
    pub threshold: f64,
    pub strength: f64,
    pub power: f64,
    /// Of the way back up, in pixels.
    pub radius: f64,
    /// The share of the sharper size on the way back up.
    pub weight: f64,
    /// How far the dirt of the lens shows.
    pub dirt: f64,
    /// The sizes end before a side has fewer pixels.
    pub least_size: i32,
    /// Its pictures hold a dot in four bytes (R11G11B10F), all of them and those of the flare: "BloomMips" and
    /// "LensFlare" are made from one description.
    pub is_small: bool,
    /// Of the way down: across, down, weight.
    pub samples: Vec<[f64; 3]>,
    pub flare: Flare,
}

/// The numbers of the constructor; the threshold and the samples are not among them.
fn engine(program: &Program) -> Option<Bloom> {
    // mov dword [rbx + field], number, but two of them are kept in halves: eax = [there]; eax ^= n, and
    // eax = n; eax -= [there].
    let set = |field: &str| format!("c783{field}0000????????");
    let halves = "8b05????????35????????898358060000b8????????2b05????????89835c060000";
    let first = ["4806", "4c06", "5006", "5406"].map(set).concat();
    let last =
        ["6006", "6406", "6806", "6c06", "7006", "7406", "7806", "7c06", "8006", "8406", "8806"];
    let code = [&first, halves, &last.map(set).concat()].concat();
    let (start, bytes) = program.located(0x1_4AE3_BB29, &code)?;
    let at = |place: usize| bytes.get(place..place + 4)?.try_into().ok();
    let whole = |place: usize| at(place).map(u32::from_le_bytes);
    let number = |place: usize| at(place).map(float);
    let there = |end: usize| pointed(program, start, &bytes, end, end).map(u32::from_le_bytes);
    let flags = whole(6)?;
    if flags & WITH != WITH || flags & WITHOUT != 0 {
        return None;
    }
    let own = |field: usize| 74 + 10 * field + 6; // behind the halves
    let [exponent] =
        loads(program, 0x1_4258_0EDD, "c5fa103d????????6666660f1f8400000000008bc3c5f857", [8])?;
    Some(Bloom {
        threshold: 0.0,
        strength: number(16)?,
        power: number(26)?,
        radius: number(36)?,
        weight: f32::from_bits(there(46)? ^ whole(47)?).into(),
        dirt: f32::from_bits(whole(58)?.wrapping_sub(there(68)?)).into(),
        least_size: whole(own(0))? as i32,
        is_small: format(program)? == "R11G11B10F",
        samples: Vec::new(),
        flare: Flare {
            strength: number(own(1))?,
            level: whole(own(2))? as usize,
            blur: curve(whole(own(3))? as usize, number(own(4))?, exponent),
            ghost_strength: number(own(5))?,
            halo_strength: number(own(6))?,
            ghosts: whole(own(7))? as i32,
            dispersal: number(own(8))?,
            halo_size: number(own(9))?,
            distortion: number(own(10))?,
        },
    })
}

/// The name of the format of its pictures: its number in their description, then its row in the table of names.
fn format(program: &Program) -> Option<String> {
    const NAMES: u64 = 0x1_4556_E9E0;
    let [own] = written(program, 0x1_4258_2BCB, "66c745a2????c645a102c645a40b", [4])?;
    // The number stands in the second byte: a store of two goes to an odd place.
    let row = NAMES + 8 * u64::from(own[1]);
    program.text(u64::from_le_bytes(program.exactly(row)?))
}

/// 0x14257fd40: a bell curve of *count* samples on each side, two neighbours joined to one between them.
fn curve(count: usize, width: f64, exponent: f64) -> Vec<[f64; 2]> {
    let curve: Vec<f64> =
        (0..=count).map(|at| (exponent * (at as f64 / width).powi(2)).exp()).collect();
    let total = curve[0] + 2.0 * curve[1..].iter().sum::<f64>();
    let pairs = (1..count).step_by(2).map(|at| {
        let [near, far] = [curve[at] / total, curve[at + 1] / total];
        [(at as f64 * near + (at + 1) as f64 * far) / (near + far), near + far]
    });
    std::iter::once([0.0, curve[0] / total]).chain(pairs).collect()
}

/// The samples of csBloomDownscale.
fn samples(text: &str) -> Option<Vec<[f64; 3]>> {
    let words = words(text);
    let place = |own: &[&str]| words.windows(own.len()).position(|some| some.iter().eq(own));
    let begin = place(&["CONST_ARRAY_BEGIN", "(", "bloomOffsets"])?;
    let count = find(&words[begin..], "bloomOffsets , float2 , # )")?[0];
    let table = &words[begin..];
    let table = &table[..table.iter().position(|word| word == "CONST_ARRAY_END")?];
    let way_down = &words[place(&["void", "csBloomDownscale"])?..];
    let own = find(way_down, "( i < # ) ? # : ( i < # ) ? # : #")?;
    let weight = |at: usize| match at as f64 {
        at if at < own[0] => own[1],
        at if at < own[2] => own[3],
        _ => own[4],
    };
    let starts =
        table.windows(2).enumerate().filter(|(_, two)| two[0] == "float2" && two[1] == "(");
    let found: Option<Vec<[f64; 3]>> = starts
        .enumerate()
        .map(|(number, (at, _))| {
            let end = table[at..].iter().position(|word| word == ")")? + at;
            let (across, down) =
                table[at + 2..end].concat().split_once(',').map(|(x, y)| (x.parse(), y.parse()))?;
            Some([across.ok()?, down.ok()?, weight(number)])
        })
        .collect();
    found.filter(|own| own.len() as f64 == count)
}

/// The bloom of the document *name* (`daylight_117::read`). Err: what was not found.
pub fn read(game: &Game, name: &str) -> Result<Bloom, Vec<String>> {
    if game.which != Which::Anno117 {
        return Err(vec!["a document of Anno 117".into()]);
    }
    let own = Document::read(game, &format!("{FOLDER}{}.xml", name.to_lowercase()))?;
    let program = Program::open(&game.exe()).map_err(|error| vec![error])?;
    let usual = || {
        let code = "c78324040000????????c78328040000????????";
        written(&program, 0x1_4A3B_E180, code, [6]).map(|[raw]| float(raw))
    };
    let threshold = own.number("bloomthreshold").or_else(usual);
    let samples = game.bytes(EFFECT).ok().and_then(|text| samples(&String::from_utf8_lossy(&text)));
    let engine = engine(&program);
    match (threshold, samples, engine) {
        (Some(threshold), Some(samples), Some(engine)) => {
            Ok(Bloom { threshold, samples, ..engine })
        }
        (threshold, samples, engine) => Err([
            (threshold.is_none(), "the usual threshold of the bloom in the exe"),
            (samples.is_none(), EFFECT),
            (engine.is_none(), "the numbers of the bloom in the exe"),
        ]
        .iter()
        .filter(|own| own.0)
        .map(|own| own.1.to_owned())
        .collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_is_whole_and_its_samples_lie_between_two() {
        let own = curve(6, 2.5, -0.5);
        let whole = own[0][1] + 2.0 * own[1..].iter().map(|one| one[1]).sum::<f64>();
        assert!(own.len() == 4 && (whole - 1.0).abs() < 1e-12);
        assert!((1..4).all(|at| (own[at][0] - (2 * at) as f64 + 0.5).abs() < 0.5));
    }

    #[test]
    #[ignore = "reads the installed game"]
    fn its_pictures_are_small() {
        let folder = "C:/Program Files (x86)/Steam/steamapps/common/Anno 117 - Pax Romana";
        let game = Game::open(std::path::Path::new(folder)).unwrap();
        let program = Program::open(&game.exe()).unwrap();
        assert_eq!(format(&program).as_deref(), Some("R11G11B10F"));
    }

    #[test]
    fn the_samples_of_the_shader() {
        let text = "CONST_ARRAY_BEGIN(bloomOffsets, float2, 3)\n// weight: 1\nfloat2(-2, 0.5),
            float2(2,  -2), float2(0, 0),
            CONST_ARRAY_END; void csBloomDownscale() { w = (i < 1) ? 0.5 : (i < 2) ? 0.25 : 0.125; }";
        assert_eq!(
            samples(text),
            Some(vec![[-2.0, 0.5, 0.5], [2.0, -2.0, 0.25], [0.0, 0.0, 0.125]])
        );
        assert_eq!(samples(&text.replace(", 3)", ", 4)")), None);
    }
}
