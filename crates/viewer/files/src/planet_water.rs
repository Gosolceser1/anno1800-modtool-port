//! The sea of Anno 1800's world map: what its material says, and the numbers that its shader has in its own text.
//!
//! data/shaders/fx/model_planet_water.fx, `psDefault`. The map is ANNO1800-MATERIALS-SHADERS-MAP.md, 6c.
use std::collections::BTreeMap;

use crate::layers::Shipped;
use crate::operands::place;
use crate::program::Program;
use crate::shaders::defined;
use crate::shadow::{find, words};
use crate::templates::Fields;

pub(crate) const EFFECT: &str = "model_planet_water.fx";

/// Places in the shader; each `#` is a number, and has its name in the list before.
const WRITTEN: [(&[&str], &str); 32] = [
    (&["GROUND"], "groundAlbedo=float4(#,"),
    (&["AMBIENT"], "ambientColor=cLgtAmbient*#;"),
    (&["SPEED_A", "SPEED_PART"], "speedA=#*cWaveSpeed/#*cWaveTotalScale;"),
    (&["SPEED_B"], "speedB=#*cWaveSpeed/"),
    (&["SPEED_C"], "speedC=#*cWaveSpeed/"),
    (&["BACKWARDS"], "INVERSE_FLOW_SCALE=#;"),
    (&["SPREAD"], "SHADER_AA_OFFSET_LENGTH=#;"),
    (&["STEEP"], "waveGrad*=cWaveTotalHeight*#;"),
    (&["SHADE", "SHADE_LEAST"], "shadow=shadow*#+#;"),
    (&["FRESNEL", "FRESNEL_POWER"], "ComputeFresnel(input.PositionWS,normalWS[0],#,#)"),
    (&["CLOUD_TIME"], "uv.x+=cCloudSpeed*cTimer.x*#;"),
    (&["CLOUD_BEND"], "uv+=normalTS[j].xz*#;"),
    (&["CLOUD_BRIGHTNESS"], "CLOUD_REFLECT_VISIBILITY=#;"),
    (&["CLOUD_MASK_POWER"], "cloudMask=pow(cloudMask,#);"),
    (&["CLOUD_GLOSS", "CLOUD_GLOSS_LEAST"], "gloss*=cloudMask*#+#;"),
    (&["SHARP_LEAST", "SHARP_MOST", "SHARP_POWER"], "SPEC_EXPONENT=lerp(#,#,pow(gloss,#));"),
    (&["SUN_LEAST", "SUN_MOST", "SUN_POWER"], "SPEC_INTENSITY=lerp(#,#,pow(gloss,#));"),
    (&["TINT_R", "TINT_G", "TINT_B"], "OUTER_SPEC_TINT=float3(#,#,#);"),
    (&["SUN_PART"], "fresnel*SPEC_INTENSITY*#;"),
    (&["INNER"], "lerp(normalWS[j],input.NormalWS,#)"),
    (&["HALO_SHARP"], "LARGE_SPEC_EXPONENT=#;"),
    (&["HALO"], "LARGE_SPEC_INTENSITY=#;"),
    (&["HALO_R", "HALO_G", "HALO_B"], "LARGE_SPEC_COLOR=float3(#,#,#);"),
    (&["AIR"], "ATMOSPHERE_BRIGHTNESS=#;"),
    (&["FOAM_TILES"], "uv=cFoamTiling*#;"),
    (&["FOAM_NOISE"], "input.TexCoord*uv*#+cTimer.x*cFoamDistortSpeed"),
    (&["FOAM_BRIGHTNESS"], "FOAM_BRIGHTNESS=#;"),
    (&["FOAM_POWER"], "pow(foamSample.r,#)"),
    (&["NIGHT"], "saturate(cDayNight.x+#)"),
    (&["DEEPEST"], "depthPS=min(#,LOADDEPTH("),
    (&["SHALLOW"], "input.PositionWS.xyz)*#*cShallowFade"),
    (&["SHALLOW_POWER"], "pow(diff,#)"),
];

/// What the shader says itself. Without one of its numbers there is none of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    pub numbers: BTreeMap<&'static str, f64>,
    /// Where in a pixel the waves are looked up (`shaderAAOffsets` of defines.fxh).
    pub samples: Vec<[f64; 2]>,
    /// cNoiseTex, which wobbles the foam: not the material names it but the program.
    pub noise: String,
}

/// Where the program takes the path of cNoiseTex (0x141e66650), and how far into that code its distance ends.
const NOISE: (u64, &str, usize) = (0x1_41E6_672B, "488d15???????? 488d4de0 e8", 7);

impl Written {
    /// Of the program and of the sources of the effect and of defines.fxh, both without their remarks.
    /// Err: what is NOT FOUND.
    pub(crate) fn read(program: &Program, effect: &str, defines: &str) -> Result<Self, String> {
        let said = words(effect);
        let mut numbers = BTreeMap::new();
        for (names, place) in WRITTEN {
            let found = find(&said, &words(place).join(" ")).ok_or(place)?;
            numbers.extend(names.iter().copied().zip(found));
        }
        let count = defined(effect, "SHADER_AA_SAMPLES").ok_or("SHADER_AA_SAMPLES")?;
        let (address, code, end) = NOISE;
        let noise = program
            .located(address, code)
            .and_then(|(at, code)| program.wide_text(place(at, &code, end, end)?))
            .ok_or("the path of cNoiseTex")?;
        let samples = samples(&words(defines), count).ok_or("shaderAAOffsets")?;
        Ok(Self { numbers, samples, noise })
    }
}

/// The *count* places of `CONST_ARRAY_BEGIN(shaderAAOffsets, float2, count) float2(x, y), ... CONST_ARRAY_END`.
fn samples(defines: &[String], count: &str) -> Option<Vec<[f64; 2]>> {
    let start = ["shaderAAOffsets", ",", "float2", ",", count, ")"];
    let at = defines.windows(start.len()).position(|own| own.iter().eq(start.iter()))?;
    let own = &defines[at + start.len()..];
    let own = own[..own.iter().position(|word| word == "CONST_ARRAY_END")?].concat();
    let own: Vec<[f64; 2]> = own
        .split("float2(")
        .skip(1)
        .map(|own| {
            let (x, y) = own.split_once(')')?.0.split_once(',')?;
            Some([x.parse().ok()?, y.parse().ok()?])
        })
        .collect::<Option<_>>()?;
    (own.len() == count.parse().ok()?).then_some(own)
}

/// The numbers of the material, by their names in the shader.
const NUMBERS: [&str; 22] = [
    "cGlossinessFactor",
    "cOpacity",
    "cShallowFade",
    "cCloudTexScale",
    "cCloudSpeed",
    "cCloudReflectParallax",
    "cSunSpecAzimuthAngle",
    "cSunSpecPolarAngle",
    "cFoamTiling",
    "cFoamDistortIntensity",
    "cFoamDistortSpeed",
    "cWaveAngle",
    "cWaveStretch",
    "cWaveSpeed",
    "cWaveTotalScale",
    "cWaveScaleA",
    "cWaveScaleB",
    "cWaveScaleC",
    "cWaveTotalHeight",
    "cWaveHeightA",
    "cWaveHeightB",
    "cWaveHeightC",
];

/// model_planet_water.fx of one material.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanetWater {
    pub written: Written,
    pub numbers: BTreeMap<&'static str, f64>,
    /// As the shader gets it, like the two of the air: the program raises each `color` (0x141eca7e0, type 8).
    pub diffuse: [f64; 3],
    /// The sky that is mirrored, at the horizon and above. None: it is not.
    pub air: Option<[[f64; 3]; 2]>,
    /// MANUAL_SUN_SPEC_ENABLED: the sun is mirrored from the two angles of the material.
    pub has_own_sun: bool,
    /// Each is None where its switch is off or the picture is not there.
    pub ground: Option<String>,
    pub normal: Option<String>,
    pub clouds: Option<String>,
    pub foam: Option<[String; 2]>,
    pub waves: Option<String>,
}

impl PlanetWater {
    /// All that it draws beside those of every material; the noise only wobbles the foam.
    pub fn pictures(&self) -> impl Iterator<Item = &String> {
        let noise = self.foam.iter().map(|_| &self.written.noise);
        self.clouds.iter().chain(&self.waves).chain(self.foam.iter().flatten()).chain(noise)
    }

    /// None: the shaders have no default for a value that the file does not say. And where the waves are laid out by the
    /// second places of the corners: no shipped sea says so, and the scene does not have them.
    pub(crate) fn of(
        fields: &Fields,
        written: &Written,
        linear: impl Fn([f64; 3]) -> [f64; 3],
        shipped: Shipped,
    ) -> Option<Self> {
        if fields.is_on("wave_texture_uses_2nd_uvs") {
            return None;
        }
        let numbers = NUMBERS
            .into_iter()
            .map(|name| Some((name, fields.number(&name.to_lowercase())?)))
            .collect::<Option<_>>()?;
        let color = |name: &str| fields.color(name).map(&linear);
        let mut picture =
            |switch: &str, name: &str| fields.is_on(switch).then(|| shipped(name)).flatten();
        let foam = picture("foam_enabled", "cfoammasktex");
        Some(Self {
            written: written.clone(),
            numbers,
            diffuse: color("cdiffusecolor")?,
            air: match fields.is_on("atmosphere_reflection_enabled") {
                true => Some([color("chorizoncolor")?, color("czenithcolor")?]),
                false => None,
            },
            has_own_sun: fields.is_on("manual_sun_spec_enabled"),
            ground: picture("diffuse_enabled", "cdiffusetex"),
            normal: picture("planet_water_normal_enabled", "cnormaltex"),
            clouds: picture("clouds_enabled", "cplanetcloudtex"),
            foam: foam
                .zip(picture("foam_enabled", "cfoamtiletex"))
                .map(|(mask, tile)| [mask, tile]),
            waves: picture("wave_noise_tex_enabled", "cwavenoisetex"),
        })
    }
}

/// For tests, here and of those who draw it: a sea with every number and picture, and none of the game's.
impl PlanetWater {
    pub fn tried() -> Self {
        let names = WRITTEN.iter().flat_map(|own| own.0);
        let numbers = names.map(|&name| (name, 1.0)).collect();
        let written = Written { numbers, samples: vec![[0.0; 2]; 8], noise: "noise".into() };
        let all = Some(String::from("picture"));
        Self {
            written,
            numbers: NUMBERS.into_iter().map(|name| (name, 1.0)).collect(),
            diffuse: [1.0; 3],
            air: Some([[1.0; 3]; 2]),
            has_own_sun: true,
            ground: all.clone(),
            normal: all.clone(),
            clouds: all.clone(),
            foam: all.clone().zip(all.clone()).map(|(mask, tile)| [mask, tile]),
            waves: all,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Game, Which};
    use crate::shaders::Shaders;

    #[test]
    fn the_samples_are_those_of_their_count() {
        let defines = "CONST_ARRAY_BEGIN(shaderAAOffsets,float2,1)float2(0.5,0.5)CONST_ARRAY_END;\
            CONST_ARRAY_BEGIN(shaderAAOffsets,float2,2)float2(0.1,-0.2),float2(-0.3,0.4)CONST_ARRAY_END;";
        assert_eq!(samples(&words(defines), "2"), Some(vec![[0.1, -0.2], [-0.3, 0.4]]));
        assert_eq!(samples(&words(defines), "4"), None);
    }

    /// Each number once, and the one sea that Anno 1800 has, with all its pictures. ANNO_GAMES: the folders.
    #[test]
    #[ignore = "needs the installed game"]
    fn the_sea_of_the_world_map_is_whole() {
        let games = std::env::var("ANNO_GAMES").unwrap();
        let mut games = games.split(';').map(|own| Game::open(own.as_ref()).unwrap());
        let game = games.find(|own| own.which == Which::Anno1800).unwrap();
        let text = game.bytes("data/shaders/fx/model_planet_water.fx").unwrap();
        let said = words(&String::from_utf8_lossy(&text));
        for (_, place) in WRITTEN {
            let place = words(place).join(" ");
            let fits = (0..said.len()).filter_map(|at| {
                let end = said.len().min(at + place.split(' ').count());
                find(&said[at..end], &place)
            });
            let mut fits: Vec<_> = fits.collect();
            fits.dedup();
            assert_eq!(fits.len(), 1, "{place}: {fits:?}");
            println!("{place}: {:?}", fits[0]);
        }
        let shaders = Shaders::read(&game);
        assert_eq!(shaders.not_found, Vec::<String>::new());
        let written = shaders.planet.unwrap();
        println!("{written:?}");
        assert!(game.shipped(&written.noise).as_ref() == Some(&written.noise), "{}", written.noise);
    }
}
