//! The clouds of Anno 1800 that drift through the light of its sun: functions_shadow.fxh reads one picture twice, each
//! time in another size and with a way of its own. The twin of app/cloud_shadow_1800.py.
//!
//! PROVEN: `<CloudShadowParams>` is scale, speed, density and intensity (cCloudShadows). `<InvertCloudShadows>` comes to
//! the shader the other way round: 0x141e9e596 makes cInvertCloudShadows 0 when the document says 1. Documents with 0
//! (Old World) have dark patches, those with 1 (New World) bright ones. Each frame 0x141e9e5c6 to 0x141e9e6b6 add
//! seconds * speed * the wind (its strength +28, x +2c, z +30) * four numbers of the exe to cCloudShadowsDeltas, each
//! kept within one picture. There x of the wind goes into the first and third, z into the second and fourth; Python had
//! the numbers of the second and third the wrong way round. The picture is that of the water's caustics (0x141ec353e).
//!
//! Bit 18 of +310, with which 0x141e9e592 leaves the clouds out, is set only while the game makes the flat pictures of
//! its distant objects (0x141c614d7 to 0x141c61c71).
use crate::daylight::Document;
use crate::game::{Game, Which};
use crate::operands::{loads, place};
use crate::program::Program;
use crate::shadow::{find, words};

const SOURCE: &str = "data/shaders/include/functions_shadow.fxh";
const LOCAL: &str = "data/config/engine/ambientsettings/local/";
/// From the load of cInvertCloudShadows to the last of the four products.
const FRAME: &str = "f30f1005????????0f280d????????488b88604d0000440f298c24c0010000450f57c98b413cf34c0f2ac88b8210030000\
    48c1e812f3440f5e0d????????a801751380b9740800000074030f57c00f108978080000f30f1183d80100000f118bb80100004883ba88030000\
    000f85ff000000f3440f59897c080000488b05????????0f29b424f00100000f29bc24e0010000440f298424d0010000f3440f594828410f28f9\
    f3440f594830f30f59782c410f28f1f3440f590d????????f30f5935????????440f28c7f3440f5905????????f30f593d????????";
/// Where it takes the path of the picture.
const PICTURE: &str = "4c39a988000000756d488d15????????488d4de0e8";

/// The clouds of one light, as the shader takes them.
#[derive(Clone, Debug, PartialEq)]
pub struct Clouds {
    /// The path of the picture (cCloudTex).
    pub picture: String,
    /// Pictures a metre of its two reads, and how much each counts.
    pub scales: [f64; 4],
    /// Share of the blend, cInvertCloudShadows, exponent, and how much brighter bright patches are.
    pub form: [f64; 4],
    /// Pictures a second for each strength of wind along x, z, x and z.
    drift: [f64; 4],
}

impl Clouds {
    /// Those of the light document *name*. Err: what was NOT FOUND; then there are none.
    pub fn read(game: &Game, name: &str) -> Result<Self, String> {
        if game.which != Which::Anno1800 {
            return Err("a document of Anno 1800".into());
        }
        let path = format!("{LOCAL}{}.xml", name.to_lowercase());
        let own = Document::read(game, &path).map_err(|own| own.join(", "))?;
        let is_turned = own.number("invertcloudshadows").ok_or("InvertCloudShadows")? != 0.0;
        let says =
            own.numbers("cloudshadowparams", ["x", "y", "z", "w"]).ok_or("CloudShadowParams")?;
        let source = String::from_utf8_lossy(&game.bytes(SOURCE)?).into_owned();
        let shader = Shader::read(&source).ok_or("the clouds of functions_shadow.fxh")?;
        let program = Program::open(&game.exe())?;
        let [lit, first, second, third, fourth] =
            of_frame(&program).ok_or("the drift of the clouds in the exe")?;
        let picture = picture(&program).ok_or("the picture of the clouds in the exe")?;
        // xorps xmm0, xmm0 in the same piece of code.
        let invert = if is_turned { 0.0 } else { lit };
        Ok(shader.clouds(picture, says, invert, [first, second, third, fourth]))
    }

    /// cCloudShadowsDeltas when the wind has blown that *way* (`Wind::blown`).
    pub fn moved(&self, [x, z]: [f64; 2]) -> [f64; 4] {
        let each = [x, z, x, z];
        std::array::from_fn(|at| (each[at] * self.drift[at]).fract())
    }
}

/// What the wind is multiplied with for each of the four, behind cInvertCloudShadows of a document with 0.
fn of_frame(program: &Program) -> Option<[f64; 5]> {
    // The products stand in the order 4, 2, 1, 3.
    let [lit, fourth, second, first, third] =
        loads(program, 0x1_41E9_E554, FRAME, [8, 189, 197, 210, 218])?;
    Some([lit, first, second, third, fourth])
}

fn picture(program: &Program) -> Option<String> {
    let (at, code) = program.located(0x1_41EC_3535, PICTURE)?;
    program.wide_text(place(at, &code, 16, 16)?)
}

/// The numbers of the shader.
struct Shader {
    /// Size and weight of each read.
    reads: [[f64; 2]; 2],
    density: f64,
    power: f64,
    brighter: f64,
}

impl Shader {
    fn read(source: &str) -> Option<Self> {
        let own = words(source);
        let read = |which: &str| {
            let wanted = format!(
                "cCloudTex , cLinearWrapSampler , positionWS . xz * # * cCloudShadows . x - cCloudShadowsDeltas . {which} , \
                 # ) . a * #"
            );
            find(&own, &wanted).map(|own| [own[0], own[2]])
        };
        let value = "return saturate ( AbsPow ( invert - saturate ( lerp ( 1.0 , cloudShadowNoise , # * cCloudShadows . z ) \
                     ) , ( # + cInvertCloudShadows ) * cCloudShadows . w ) )";
        let more = "( 1.0 - cInvertCloudShadows ) * ( # + cCloudShadows . w )";
        let value = find(&own, value)?;
        Some(Self {
            reads: [read("xy")?, read("zw")?],
            density: value[0],
            power: value[1],
            brighter: find(&own, more)?[0],
        })
    }

    fn clouds(&self, picture: String, says: [f64; 4], invert: f64, drift: [f64; 4]) -> Clouds {
        let [scale, speed, density, intensity] = says;
        let [[first, weight], [second, other]] = self.reads;
        Clouds {
            picture,
            scales: [first * scale, second * scale, weight, other],
            form: [
                self.density * density,
                invert,
                (self.power + invert) * intensity,
                (1.0 - invert) * (self.brighter + intensity),
            ],
            drift: drift.map(|own| own * speed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_and_the_document_make_the_clouds() {
        let source = "a = S(cCloudTex, cLinearWrapSampler, positionWS.xz * 0.1  * cCloudShadows.x - cCloudShadowsDeltas.xy, 0).a * 0.4;
            a += S(cCloudTex, cLinearWrapSampler, positionWS.xz * 0.2 * cCloudShadows.x - cCloudShadowsDeltas.zw, 0).a * 0.6;
            return saturate(AbsPow(invert - saturate(lerp(1.0, cloudShadowNoise, 3.0 * cCloudShadows.z)), (4.0 + cInvertCloudShadows) * cCloudShadows.w));
            return 1.0 + C(n, cInvertCloudShadows) * (1.0 - cInvertCloudShadows) * (5.0 + cCloudShadows.w);";
        let shader = Shader::read(source).unwrap();
        let own = shader.clouds("p".into(), [2.0, 3.0, 0.5, 0.25], 1.0, [0.5, 0.25, 0.125, 1.0]);
        assert_eq!((own.scales, own.form), ([0.2, 0.4, 0.4, 0.6], [1.5, 1.0, 1.25, 0.0]));
        assert_eq!(own.moved([1.0, 0.5]), [0.5, 0.375, 0.375, 0.5]);
        assert_eq!(shader.clouds("p".into(), [1.0; 4], 0.0, [0.0; 4]).form, [3.0, 0.0, 4.0, 6.0]);
    }
}
