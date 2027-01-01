//! What the shimmering air of Anno 117 (cMirage) takes from the game beside its shader: how large the picture of its
//! strength is, the noise that pushes the scene up and down, and from how steep a view on it is left out.
//!
//! The engine loads the noise beside those of the wind (0x1425634e0). For each picture CPostEffectManager (0x1425b62f0)
//! leaves the effect out when the way of the camera goes up or down by more than a number, and at night (byte +0x3C85
//! of the clock). How strong it is says the province: `Regions::shimmer`. No option of the game switches it.
//! docs/anno117/engine/rendering/ANNO117-EFFECT-BINDING.md, 6.1a. Anno 1800 ships no such effect.
use crate::game::{Game, Which};
use crate::operands::{loads, place};
use crate::program::Program;
use crate::shader_text::ShaderText;

pub const EFFECT: &str = "data/shaders/fx/posteffect_mirage.fx";
const SEQUENCE: &str = "data/base/config/engine/posteffects/mirage.pfx";
/// Of the whole picture, each way; the shader has the same line.
const SHARE: &str = "INTENSITY_RT_SIZE";
/// Where the path of the noise is taken, and how far into that code its distance ends.
const NOISE: (u64, &str, usize) = (0x1_4256_38DD, "41b82c000000488d15????????488d4d2fe8", 13);

const HEADER: usize = 128;
const HAS_BRIGHTNESS: u32 = 0x2_0000;
const HAS_DEPTH: u32 = 0x20_0000;
const MOST_LEVELS: u32 = 12; // 2048 dots each way

/// A picture with depth, one byte a dot.
#[derive(Clone, Debug, PartialEq)]
pub struct Volume {
    /// Across, down and deep.
    pub size: [usize; 3],
    /// Every size that the file has, the largest first.
    pub levels: Vec<Vec<u8>>,
}

impl Volume {
    /// None: damaged, or no .dds of brightness alone with depth.
    fn read(file: &[u8]) -> Option<Self> {
        let number = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
        let has_form = file.starts_with(b"DDS ")
            && number(80)? & HAS_BRIGHTNESS != 0
            && number(88)? == 8
            && number(112)? & HAS_DEPTH != 0;
        let size = [number(16)?, number(12)?, number(24)?];
        let count = number(28)?.max(1);
        if !has_form
            || count > MOST_LEVELS
            || size.iter().any(|&own| own == 0 || own >= 1 << MOST_LEVELS)
        {
            return None;
        }
        let mut at = HEADER;
        let mut level = |number: u32| {
            let dots: usize = size.iter().map(|&own| (own >> number).max(1) as usize).product();
            let own = file.get(at..at.checked_add(dots)?)?.to_vec();
            at += dots;
            Some(own)
        };
        let levels = (0..count).map(&mut level).collect::<Option<_>>()?;
        Some(Self { size: size.map(|own| own as usize), levels })
    }
}

#[derive(Clone, Debug)]
pub struct Shimmer {
    /// How large the picture of its strength is, of the whole picture's width and height.
    pub share: f64,
    /// How far the camera may look up or down: the height of its way, which is 1 long.
    pub steepest: f64,
    pub noise: Volume,
}

/// Err: what was NOT FOUND.
pub fn read(game: &Game) -> Result<Shimmer, String> {
    if game.which != Which::Anno117 {
        return Err("Anno 1800 has no such effect".into());
    }
    let program = Program::open(&game.exe())?;
    let steepest = loads(&program, 0x1_425B_656B, "c5f82f05????????7717", [8]);
    let [steepest] = steepest.ok_or("from how steep a view on it is left out, in the exe")?;
    let (address, code, end) = NOISE;
    let (at, code) = program.located(address, code).ok_or("the path of its noise in the exe")?;
    let path = place(at, &code, end, end)
        .and_then(|own| program.wide_text(own))
        .ok_or("the path of its noise")?;
    let noise = Volume::read(&game.bytes(&game.pick(&path).ok_or_else(|| path.clone())?)?);
    let share = ShaderText::read(game, SEQUENCE)?.define(SHARE)?;
    let share = share.split_whitespace().last().and_then(|own| own.parse().ok());
    Ok(Shimmer {
        share: share
            .filter(|own| (0.01..=1.0).contains(own))
            .ok_or_else(|| format!("{SHARE} in {SEQUENCE}"))?,
        steepest,
        noise: noise.ok_or_else(|| format!("the form of {path}"))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(size: [u32; 3], levels: u32, bytes: usize) -> Vec<u8> {
        let mut own = vec![0; HEADER];
        own[..4].copy_from_slice(b"DDS ");
        let [across, down, deep] = size;
        let form = [(80, HAS_BRIGHTNESS), (88, 8), (112, HAS_DEPTH)];
        for (at, value) in
            [(12, down), (16, across), (24, deep), (28, levels)].into_iter().chain(form)
        {
            own[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        own.extend((0..bytes).map(|own| own as u8));
        own
    }

    #[test]
    fn every_size_of_a_picture_with_depth_is_read() {
        let own = Volume::read(&file([4, 2, 2], 3, 16 + 2 + 1)).unwrap();
        assert_eq!(own.size, [4, 2, 2]);
        assert_eq!(own.levels.iter().map(Vec::len).collect::<Vec<_>>(), [16, 2, 1]);
        assert_eq!(own.levels[1..], [vec![16, 17], vec![18]]);
        assert_eq!(Volume::read(&file([4, 2, 2], 3, 18)), None); // the last is cut off
        let mut flat = file([4, 2, 1], 1, 8);
        flat[112..116].fill(0);
        assert_eq!(Volume::read(&flat), None);
    }

    /// ANNO_117: the folder of the game.
    #[test]
    #[ignore = "reads the installed game"]
    fn the_game_has_it_all() {
        let game = Game::open(std::env::var("ANNO_117").unwrap().as_ref()).unwrap();
        let own = read(&game).unwrap();
        println!("share {}, steepest {}, noise {:?}", own.share, own.steepest, own.noise.size);
        assert_eq!((own.share, own.noise.size, own.noise.levels.len()), (0.125, [64; 3], 7));
        assert!((own.steepest - 0.55).abs() < 1e-6);
        let regions = crate::regions::Regions::open(&game).unwrap().0;
        let strengths = ["Roman", "Celtic", "Egyptian"].map(|region| regions.shimmer(region));
        println!("the provinces: {strengths:?}");
        assert_eq!(strengths, [0.0, 0.0, 1.0]);
    }
}
