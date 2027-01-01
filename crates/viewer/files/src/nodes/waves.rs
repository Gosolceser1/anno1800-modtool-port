//! The small waves that the wind draws on a surface, for Blender: the lines of the shipped pixel shaders that turn its
//! normal, as steps (`Finished`). All numbers and formulas in them are those of the source.
//!
//! Both games: `ApplyWindRipplesPS` (functions_environment.fxh) for what has WIND_RIPPLES_ENABLED, and cloth.fx, whose
//! places in the picture come out of its vertex shader.
use super::source::{block, function, preprocessed};
use super::wind::Moves;
use super::work::{Shader, Thing};
use super::{Input, NotFound};
use crate::game::{Game, Which};
use crate::json::Json;
use crate::layers::{RippleKind, Ripples};
use crate::material::Material;
use crate::shaders::code_of;

const CLOTH: &str = "cloth.fx";
const AIR: &str = "functions_environment.fxh";
const FUNCTIONS: [&str; 2] = ["GetWindRippleCoords", "ApplyWindRipplesPS"];
const CALL_1800: &str = "{ ApplyWindRipplesPS(NormalWS, PositionWS); }";
const CALL_117: &str =
    "{ ApplyWindRipplesPS(NormalWS, PositionWS, cAccumulatedWind, cWindStrength); }";

/// In cloth.fx: where the two pictures lie, and how the normal is turned by them.
const PLACES: [&str; 2] = ["output.RippleCoord.xy =", "output.RippleCoord.zw ="];
const TAKEN: [&str; 2] = ["input.RippleCoord.xy", "input.RippleCoord.zw"];
const PICTURES: &str = "float4 rippleSample1";
const TURNS: &str = "normalWS.xy += rippleNormal.xy";

const NUMBERS: [&str; 6] = [
    "cWindRippleTiling",
    "cWindRippleSpeed",
    "cWindRippleNormalIntensity",
    "cRippleTiling",
    "cRippleSpeed",
    "cRippleNormalIntensity",
];
const BY_WIND: &str = "waves";
const ON_CLOTH: &str = "clothWaves";
const OUTPUT: &str = "NormalWS";

/// From *begins*, which is there once, to the end of its line of code, without either.
fn after<'a>(code: &'a str, begins: &str) -> Result<&'a str, NotFound> {
    let missing = || NotFound(format!("{begins} once in {CLOTH}"));
    let mut found = code.match_indices(begins);
    let (at, _) = found.next().filter(|_| found.next().is_none()).ok_or_else(missing)?;
    let own = &code[at + begins.len()..];
    own.find(';').map(|ends| own[..ends].trim()).ok_or_else(missing)
}

/// What cloth.fx does with its waves, in one piece.
fn on_cloth(code: &str) -> Result<String, NotFound> {
    let [first, second] = [after(code, PLACES[0])?, after(code, PLACES[1])?];
    let begins = code.find(PICTURES).ok_or_else(|| NotFound(format!("{PICTURES} in {CLOTH}")))?;
    let pictures = block(code, begins, begins).ok_or_else(|| NotFound(PICTURES.into()))?;
    let pictures = pictures.trim_end_matches('}');
    let pictures = pictures.replace(TAKEN[0], "FirstCoord").replace(TAKEN[1], "SecondCoord");
    let much = after(code, TURNS)?;
    Ok(format!(
        "{{ float3 worldPosNoTranslation = PositionWS - CenterWS; float3 rippleNormal;
        float2 FirstCoord = {first}; float2 SecondCoord = {second};
        {pictures}
        NormalWS.xy += rippleNormal.xy {much}; NormalWS = normalize(NormalWS); }}"
    ))
}

fn worked(functions: &str, name: &'static str, call: &str) -> Result<Moves, NotFound> {
    let mut shader = Shader::new(functions, Vec::new())?;
    for name in NUMBERS {
        let own = shader.program.step("setting", vec![Input::Name(name.into())]);
        shader.knows(name, Thing::unknown(1, own));
    }
    for (name, size) in [("cAccumulatedWind", 2), ("cWindStrength", 1)] {
        let own = shader.program.step("place", vec![Input::Name(name.into())]);
        shader.knows(name, Thing::unknown(size, own));
    }
    let seconds = shader.program.step("place", vec![Input::Name("cTimer".into())]);
    shader.knows("cTimer", Thing::fields(vec![("x".into(), Thing::unknown(1, seconds))]));
    let places = ["PositionWS", "CenterWS", OUTPUT].map(|name| {
        let own = shader.program.step("place", vec![Input::Name(name.into())]);
        (name.to_string(), Thing::unknown(3, own))
    });
    let found = shader.run(call, places.into());
    let found = found.map_err(|own| NotFound(format!("{} in {name}", own.0)))?;
    let own = found.iter().find(|own| own.0 == OUTPUT).and_then(|own| own.1.input());
    let own = own.ok_or_else(|| NotFound(format!("the normal of {name}")))?;
    Ok(Moves { name, finished: shader.program.finished(vec![(OUTPUT, own)]) })
}

/// Both kinds of waves of that game.
pub fn read(game: &Game) -> Result<Vec<Moves>, NotFound> {
    let code = |name: &str| {
        let own = game.bytes(&format!("data/shaders/{name}")).map_err(NotFound)?;
        let own = code_of(&String::from_utf8_lossy(&own));
        Ok(preprocessed(&own, &["true", "RIPPLES_ENABLED", "NORMAL_ENABLED"]))
    };
    let air = code(&format!("include/{AIR}"))?;
    let functions = FUNCTIONS.map(|name| function(&air, name));
    let functions: Vec<String> = functions.into_iter().collect::<Result<_, _>>()?;
    let call = if game.which == Which::Anno1800 { CALL_1800 } else { CALL_117 };
    Ok(vec![
        worked(&functions.join("\n"), BY_WIND, call)?,
        worked("", ON_CLOTH, &on_cloth(&code(&format!("fx/{CLOTH}"))?)?)?,
    ])
}

/// What such a material says: the kind of its waves and its numbers; with them its picture. None: it has none.
pub fn of(own: &Material) -> Option<(Vec<(String, Json)>, &str)> {
    let own = own.layers.ripples.as_ref().filter(|own| own.normal_intensity != 0.0)?;
    let Ripples { tiling, speed, normal_intensity, .. } = *own;
    let (name, from, by_color) = match own.kind {
        RippleKind::Model { by_color, .. } => (BY_WIND, 0, by_color),
        RippleKind::Cloth { .. } => (ON_CLOTH, 3, false),
    };
    let numbers = NUMBERS[from..].iter().zip([tiling, speed, normal_intensity]);
    let numbers = numbers.map(|(name, own)| ((*name).to_string(), own.into())).collect();
    let said = vec![
        ("draws".into(), name.into()),
        ("numbers".into(), Json::Object(numbers)),
        ("alpha".into(), by_color.into()),
    ];
    Some((said, own.texture.as_deref()?))
}

/// The name of the steps for that material.
pub fn draws(own: &Material) -> Option<&'static str> {
    let ripples = own.layers.ripples.as_ref()?;
    of(own)?;
    Some(if matches!(ripples.kind, RippleKind::Cloth { .. }) { ON_CLOTH } else { BY_WIND })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_of_a_cloth_come_together() {
        let code = "output.RippleCoord.xy = a.xz * 2; output.RippleCoord.zw = a.xz * 3;
            { float4 rippleSample1 = T(input.RippleCoord.xy); rippleNormal = b; }
            normalWS.xy += rippleNormal.xy * c;";
        let own = on_cloth(code).unwrap();
        assert!(own.contains("float2 SecondCoord = a.xz * 3;") && own.contains("T(FirstCoord)"));
        assert!(own.contains("NormalWS.xy += rippleNormal.xy * c;"));
        assert!(on_cloth(&code.replace("zw", "xy")).is_err());
    }

    #[test]
    #[ignore = "needs the games"]
    fn the_shipped_waves_give_the_steps() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            for own in read(&game).unwrap() {
                println!("{:?} {}: {:?}", game.which, own.name, own.finished.steps);
            }
        }
    }
}
