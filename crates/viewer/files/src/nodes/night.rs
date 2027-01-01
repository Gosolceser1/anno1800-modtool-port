//! How windows shine by night, for Blender: the lines of the shipped pixel shaders as steps (`Finished`), of which Blender
//! makes nodes. All numbers and formulas in them are those of the source.
//!
//! Anno 1800: the lines behind NIGHT_GLOW_ENABLED in model_common.fxh. Anno 117: the same place there, and
//! `ApplyNightGlow` of gbuffer.fxh, which its deferred light calls; what goes through the G-buffer has only so many
//! steps on the way.
//!
//! CLOSE: only what the night adds. What glows by day too keeps its colour there; the games tint it with the windows.
use super::source::{block, function, preprocessed};
use super::work::{Shader, Thing};
use super::{Finished, Input, NotFound};
use crate::game::{Game, Which};
use crate::json::Json;
use crate::material::Material;
use crate::shaders::code_of;
use crate::shadow::{find, words};

const MODEL: &str = "model_common.fxh";
const STORE: &str = "gbuffer.fxh";
const SWITCHES: [&str; 3] = ["NIGHT_GLOW_ENABLED", "GLOW_ENABLED", "true"];
/// The first line in the braces that are asked for.
const BEGINS: &str = "float3 nightGlowSample";

/// What a file has in place of the numbers that a game gives each of its models: `WindowGroup` is 1 for that of the three
/// colours of the picture that is lit, `WindowColor` the colour of light with or without electricity.
type Instead = [(&'static str, &'static str)];

const IN_1800: &Instead = &[
    ("uint nightGlowchannel0 = input.NightGlow.y;", ""),
    ("nightGlowSample[nightGlowchannel0]", "dot(nightGlowSample, WindowGroup)"),
    ("uint isElectrified = input.NightGlow.x;", ""),
    ("glowColors[isElectrified]", "WindowColor"),
    ("input.TexCoord.xy", "TexCoord.xy"),
];
const IN_117: &Instead = &[
    ("uint nightGlowchannel0 = (uint)(fmod((float)GetRandomValue(instanceData), 3) + 0.5);", ""),
    ("nightGlowSample[nightGlowchannel0]", "dot(nightGlowSample, WindowGroup)"),
    ("input.TexCoord.xy", "TexCoord.xy"),
];

/// Around them: what stands before and after in the same shaders (model_common.fxh, functions_lighting_base.fxh:
/// `Glow.rgb * Glow.a * cGlowBrightness`).
const BEFORE_1800: &str =
    "{ PSBase psBase; psBase.Glow = float4(Diffuse, 0.0); float glowFactor = 0.0;";
const AFTER_1800: &str =
    "float3 Night = psBase.Glow.rgb * cEmissiveColor * (glowFactor * cGlowBrightness); }";
const BEFORE_117: &str = "{ PSBase psBase; float3 emissiveColor = cEmissiveColor;";
const AFTER_117: &str = "float steps = saturate(psBase.NightGlowMask) * cSteps;
    float4 own = float4(Diffuse, 0.0);
    ApplyNightGlow(own, (steps - frac(steps)) / cSteps);
    float3 Night = own.rgb * (own.a * cGlowBrightness); }";

const OUTPUT: &str = "Night";

/// *text* with each of *instead* in its place, which has to be there once.
fn put(mut text: String, instead: &Instead) -> Result<String, NotFound> {
    for (own, other) in instead {
        if text.matches(own).count() != 1 {
            return Err(NotFound(format!("{own} once in {MODEL}")));
        }
        text = text.replace(own, other);
    }
    Ok(text)
}

/// The steps from the picture of the lit windows to the light that they add.
pub struct Night {
    finished: Finished,
}

impl Night {
    pub fn read(game: &Game) -> Result<Self, NotFound> {
        let code = |name: &str| {
            let own = game.bytes(&format!("data/shaders/include/{name}")).map_err(NotFound)?;
            Ok(preprocessed(&code_of(&String::from_utf8_lossy(&own)), &SWITCHES))
        };
        let (basics, model) = (code("functions.fxh")?, code(MODEL)?);
        let is_117 = game.which == Which::Anno117;
        let mut functions = String::new();
        let further: &[&str] = if is_117 { &["Pow2"] } else { &["AbsPow"] };
        for name in ["LinearStep", "ColorToGreyScale", "FixBC7GlowArtifacts"].iter().chain(further)
        {
            functions += &function(&basics, name)?;
            functions.push('\n');
        }
        let lines = || {
            let begins = model.find(BEGINS)?;
            block(&model, begins, begins)
        };
        let lines = lines().ok_or_else(|| NotFound(format!("{BEGINS} in {MODEL}")))?;
        let lines = lines.trim_end_matches('}').to_string();
        // A word to the compiler alone.
        functions = functions.replace("STATIC_BRANCH_HINT", "");
        let mut numbers = Vec::new();
        let body = if is_117 {
            let store = game.bytes(&format!("data/shaders/include/{STORE}")).map_err(NotFound)?;
            let store = String::from_utf8_lossy(&store).into_owned();
            // The second version only takes the number out of the G-buffer and calls the first.
            let all = function(&code(STORE)?, "ApplyNightGlow")?;
            let first =
                all.find("nightGlow)").and_then(|own| all[own..].find('{').map(|at| own + at + 1));
            let first = first.and_then(|inside| block(&all, 0, inside));
            functions += first.ok_or_else(|| NotFound(format!("ApplyNightGlow in {STORE}")))?;
            let store = words(&store);
            for (name, pattern) in [
                ("GBUFFER_NIGHT_GLOW_MASK_FACTOR", "GBUFFER_NIGHT_GLOW_MASK_FACTOR #"),
                ("cSteps", "GBUFFER_UDATA_MASK ) / #"),
            ] {
                let own = find(&store, pattern).and_then(|own| own.first().copied());
                numbers.push((name, own.ok_or_else(|| NotFound(format!("{pattern} in {STORE}")))?));
            }
            format!("{BEFORE_117} {{ {} }} {AFTER_117}", put(lines, IN_117)?)
        } else {
            // The two colours stand in the file by themselves: `SurfaceRules::windows`.
            let from = lines.find("const float3 glowColors[2]");
            let whole = from.and_then(|from| Some((from, from + lines[from..].find("}};")? + 3)));
            let (from, to) = whole.ok_or_else(|| NotFound(format!("glowColors in {MODEL}")))?;
            let lines = format!("{}{}", &lines[..from], &lines[to..]);
            format!("{BEFORE_1800} {{ {} }} {AFTER_1800}", put(lines, IN_1800)?)
        };
        let of = |name: &str, kind: &str| (name.to_string(), kind.to_string());
        let base = vec![of("Glow", "float4"), of("NightGlowMask", "float")];
        let mut shader = Shader::new(&functions, vec![("PSBase".into(), base)])?;
        for (name, own) in numbers {
            shader.knows(name, Thing::number(own));
        }
        for (what, name, size) in [
            ("setting", "cEmissiveColor", 3),
            ("setting", "cGlowBrightness", 1),
            ("setting", "cNightGlowBrightness", 1),
            ("place", "Diffuse", 3),
            ("place", "WindowGroup", 3),
            ("place", "WindowColor", 3),
            ("place", "TexCoord", 3),
        ] {
            let own = shader.program.step(what, vec![Input::Name(name.into())]);
            shader.knows(name, Thing::unknown(size, own));
        }
        // The line before the first one of Anno 117.
        shader.knows("nightGlowMapIndex", Thing::Named("cNightGlowMap".into()));
        let day = shader.program.step("place", vec![Input::Name("DayNight".into())]);
        shader.knows("cDayNight", Thing::fields(vec![("x".into(), Thing::unknown(1, day))]));
        let found = shader.run(&body, Vec::new());
        let found = found.map_err(|own| NotFound(format!("{} in the light by night", own.0)))?;
        let own = found.iter().find(|own| own.0 == OUTPUT).and_then(|own| own.1.input());
        let own = own.ok_or_else(|| NotFound("the light by night".into()))?;
        Ok(Self { finished: shader.program.finished(vec![(OUTPUT, own)]) })
    }

    /// As the scripts of Blender read it.
    pub fn told(&self) -> Json {
        Json::Object(self.finished.json().into())
    }
}

/// The picture of the windows of that material, and how its light is coloured. None: nothing of it shines by night.
pub fn of(own: &Material) -> Option<(&str, [f64; 3])> {
    own.night_glow.as_deref().zip(own.surface.emissive)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_put_in_place_has_to_be_there_once() {
        let own = |text: &str| put(text.into(), &[("a[b]", "c")]);
        assert_eq!(own("x = a[b];"), Ok("x = c;".into()));
        assert!(own("x = a[d];").is_err() && own("a[b] a[b]").is_err());
    }

    #[test]
    #[ignore = "needs the games"]
    fn the_shipped_shaders_give_the_steps() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = Night::read(&game).unwrap().finished;
            println!("{:?}: {} steps {:?}", game.which, own.steps.len(), own.steps);
            let asks = |name: &str| {
                let is_it = |own: &Input| matches!(own, Input::Name(own) if own == name);
                own.steps.iter().any(|own| own.1.iter().any(is_it))
            };
            let is_1800 = game.which == Which::Anno1800;
            assert_eq!(asks("WindowColor"), is_1800);
            assert!(asks("cNightGlowMap") && asks("DayNight") && asks("cNightGlowBrightness"));
        }
    }
}
