//! Anno 1800's bloom, the light around what is very bright: the numbers of default.pfx and posteffect_aa_bloom.fx. The
//! twin of app/bloom_1800.py.
//!
//! PostEffect_RunFrame 0x141ee6030 gives PostBlur to the shader as it is written, BloomBias and BloomBrightness raised
//! to a power. Its cUseEyeAdaptation needs a field that the constructor sets to 0 (0x141e8416e), so it is not used.
use crate::daylight::Document;
use crate::game::{Game, Which};
use crate::operands::loads;
use crate::program::Program;
use crate::shadow::{find, words};

const LOCAL: &str = "data/config/engine/ambientsettings/local/";
const EFFECT: &str = "data/shaders/fx/posteffect_aa_bloom.fx";
const STEPS: &str = "data/config/engine/posteffects/post/default.pfx";
const BLURS: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Bloom {
    pub bias: f64,
    pub brightness: f64,
    pub post_blur: f64,
    /// The brightest light that it takes.
    pub limit: f64,
    /// Texels between the samples of the blur, on one side.
    pub steps: Vec<f64>,
    /// Of the middle sample, then one for each step.
    pub weights: Vec<f64>,
    /// Along x and y, and the scale, of each blur in its order.
    pub passes: [[f64; 3]; BLURS],
    pub pictures: Pictures,
    /// Of the scene, the first blur and the second.
    pub factors: [f64; 3],
}

/// The pictures that the blurs work with (default.pfx).
#[derive(Clone, Debug, PartialEq)]
pub struct Pictures {
    /// Their width and height as shares of the view.
    pub shares: Vec<[f64; 2]>,
    /// Which one each blur reads and which it writes.
    pub order: [[usize; 2]; BLURS],
}

impl Pictures {
    fn read(text: &str) -> Option<Self> {
        let words = words(text);
        let made = all(&words, "rendertarget bright# = new ( # , #");
        let shares: Vec<[f64; 2]> = made.iter().map(|own| [own[1], own[2]]).collect();
        let is_known = |own: &[f64; 2]| own.iter().all(|&own| (own as usize) < shares.len());
        let order: Vec<[f64; 2]> = all(&words, "setTexture ( 0 , bright# ) ; bright# = shade")
            .into_iter()
            .filter_map(|own| own.try_into().ok())
            .collect();
        let in_a_row = made.iter().enumerate().all(|(at, own)| own[0] as usize == at);
        let fits = in_a_row && order.iter().all(is_known);
        let order: [[f64; 2]; BLURS] = order.try_into().ok().filter(|_| fits)?;
        Some(Self { order: order.map(|own| own.map(|own| own as usize)), shares })
    }
}

/// What the shader has for every light.
#[derive(Debug, PartialEq)]
struct Shader {
    limit: f64,
    steps: Vec<f64>,
    weights: Vec<f64>,
    passes: [[f64; 3]; BLURS],
    bloom: [f64; 3],
    blur: [f64; 3],
}

/// The numbers of each place where *pattern* fits.
fn all(words: &[String], pattern: &str) -> Vec<Vec<f64>> {
    words.windows(pattern.split(' ').count()).filter_map(|own| find(own, pattern)).collect()
}

impl Shader {
    fn read(text: &str) -> Option<Self> {
        let words = words(text);
        let factors =
            |name: &str| find(&words, &format!("{name} = float3 ( # , # , # )"))?.try_into().ok();
        let steps = all(&words, "offsets [ # ] = dir * ( texelSize * # * scale");
        let weights = all(&words, "weights [ # ] = #");
        let passes: Vec<[f64; 3]> = all(&words, "psBlur ( float2 ( # , # ) , # )")
            .into_iter()
            .filter_map(|own| own.try_into().ok())
            .collect();
        // Both sides of the blur are written out, each with its own weight.
        let sides = weights.get(1..)?.as_chunks::<2>().0.iter();
        if steps.is_empty()
            || weights.len() != 1 + 2 * steps.len()
            || sides.clone().any(|two| two[0][1] != two[1][1])
        {
            return None;
        }
        Some(Self {
            limit: find(&words, "MAX_BRIGHTNESS = #")?[0],
            steps: steps.iter().map(|own| own[1]).collect(),
            weights: std::iter::once(weights[0][1]).chain(sides.map(|two| two[0][1])).collect(),
            passes: passes.try_into().ok()?,
            bloom: factors("bloomFactors")?,
            blur: factors("blurFactors")?,
        })
    }
}

/// The bloom of the document *name* (`daylight_1800::read`). Err: what was not found.
pub fn read(game: &Game, name: &str) -> Result<Bloom, Vec<String>> {
    if game.which != Which::Anno1800 {
        return Err(vec!["a document of Anno 1800".into()]);
    }
    let mut own = Document::read(game, &format!("{LOCAL}{}.xml", name.to_lowercase()))?;
    let [bias, brightness, post_blur] =
        ["bloombias", "bloombrightness", "postblur"].map(|tag| own.need(tag));
    let shader =
        game.bytes(EFFECT).ok().and_then(|text| Shader::read(&String::from_utf8_lossy(&text)));
    let program = Program::open(&game.exe()).map_err(|error| vec![error])?;
    let power = loads(&program, 0x141E_E60C8, "f30f1035????????0f28cef30f1083200c0000", [8]);
    let mut missing = own.missing;
    let pictures =
        game.bytes(STEPS).ok().and_then(|text| Pictures::read(&String::from_utf8_lossy(&text)));
    missing.extend(pictures.is_none().then(|| STEPS.to_owned()));
    missing.extend(shader.is_none().then(|| EFFECT.to_owned()));
    missing.extend(power.is_none().then(|| "the power of the bloom in the exe".to_owned()));
    let (Some(shader), Some(pictures), Some([power]), []) = (shader, pictures, power, &missing[..])
    else {
        return Err(missing);
    };
    Ok(Bloom {
        bias: bias.abs().powf(power),
        brightness: brightness.abs().powf(power),
        post_blur,
        limit: shader.limit,
        steps: shader.steps,
        weights: shader.weights,
        passes: shader.passes,
        pictures,
        factors: std::array::from_fn(|at| {
            shader.bloom[at] + (shader.blur[at] - shader.bloom[at]) * post_blur
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "const float MAX_BRIGHTNESS = 256.0;
        offsets[0] = float2(0.0, 0.0); weights[0] = 1.0;
        offsets[1] = dir * (texelSize *  3.0 * scale + ht); weights[1] = 0.2;
        offsets[2] = dir * (texelSize * -3.0 * scale - ht); weights[2] = 0.2;
        float3 bloomFactors = float3(1, 0.75, 0.25); float3 blurFactors = float3(0, 0.75, 0.25);
        psBlur(float2(1, 0), 1.0) psBlur(float2(0, 1), 1.0) psBlur(float2(1, 0), 2.0f) psBlur(float2(0, 1), 2.0)";

    #[test]
    fn the_numbers_of_the_shader() {
        let own = Shader::read(TEXT).unwrap();
        assert_eq!(
            (own.limit, &own.steps[..], &own.weights[..]),
            (256.0, &[3.0][..], &[1.0, 0.2][..])
        );
        assert_eq!((own.passes[2], own.blur), ([1.0, 0.0, 2.0], [0.0, 0.75, 0.25]));
    }

    #[test]
    fn the_pictures_go_round_as_the_file_says() {
        let text = "rendertarget bright0 = new(0.5, 0.25, RF_X); rendertarget bright1 = new(0.5, 0.5, RF_X);
            setTexture(2, g_ColorInput); bright0 = shade(\"a.fx\", 0); // bright0 = blur(bright1)
            setTexture(0, bright0); bright1 = shade(\"a.fx\", 1); setTexture(0, bright1); bright0 = shade(\"a.fx\", 2);
            setTexture(0, bright0); bright1 = shade(\"a.fx\", 3); setTexture(0, bright1); bright0 = shade(\"a.fx\", 4);
            setTexture(0, bright0); setTexture(1, bright1);";
        let own = Pictures::read(text).unwrap();
        assert_eq!((own.order, own.shares[0]), ([[0, 1], [1, 0], [0, 1], [1, 0]], [0.5, 0.25]));
        assert_eq!(
            Pictures::read(&text.replace("(0, bright1); bright0", "(0, bright2); bright0")),
            None
        );
    }

    #[test]
    fn a_shader_that_reads_differently_is_none() {
        for (is, other) in
            [("weights[2] = 0.2", "weights[2] = 0.3"), ("psBlur(float2(1, 0), 1.0)", "")]
        {
            assert_eq!(Shader::read(&TEXT.replace(is, other)), None);
        }
    }
}
