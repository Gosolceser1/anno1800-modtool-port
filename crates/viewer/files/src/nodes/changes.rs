//! A picture that changes over time, for Blender: the pixel shader of model_frame_cycle.fx as steps (`Finished`). In
//! Anno 1800 the next one comes in at the end of the one before (FRAME_BLEND_MODE says how), in Anno 117 each passes into
//! the next all the time (functions_flipbook.fxh), and its red can be a place in a row of colours.
use super::source::{block, function, preprocessed};
use super::work::{Shader, Thing};
use super::{Finished, Input, NotFound};
use crate::cycles::{Change, Cycle};
use crate::game::{Game, Which};
use crate::json::Json;
use crate::shaders::code_of;

const EFFECT: &str = "fx/model_frame_cycle.fx";
const FLIPBOOK: &str = "include/functions_flipbook.fxh";
const BASICS: &str = "include/functions.fxh";

/// The words of the shader that are said otherwise here: a rest is `fmod`, and a buffer is its number.
const PUTS_1800: [(&str, &str); 3] = [
    (
        "uint(cTimer.z / cFrameDuration) % uint(cNumFrames)",
        "fmod(uint(Seconds / cFrameDuration), cNumFrames)",
    ),
    ("cTimer.z", "Seconds"),
    ("input.TexCoord", "TexCoord.xy"),
];
const PUTS_FLIPBOOK: [(&str, &str); 6] = [
    ("uint(frameFlt) % numFrames", "fmod(uint(frameFlt), cNumFrames)"),
    ("nextFrame >= numFrames", "nextFrame > cNumFrames - 1.0"),
    ("cTimer.z", "Seconds"),
    ("floor(", "uint("),
    ("inputTexCoord", "tiledTexCoord"),
    (
        "frameDuration = max(0.0001, frameDuration);",
        "float frameDuration = max(0.0001, cFrameDuration);",
    ),
];
const PUTS_117: [(&str, &str); 2] = [
    ("if (MATERIAL_CONSTANT(FrameCycle, cEnableEmissiveRamp))", "if (cEnableEmissiveRamp > 0.0)"),
    ("if (MATERIAL_CONSTANT(FrameCycle, cEnableDiffuseRamp))", "if (cEnableDiffuseRamp > 0.0)"),
];

fn put(mut text: String, all: &[(&str, &str)]) -> Result<String, NotFound> {
    for (own, other) in all {
        if !text.contains(own) {
            return Err(NotFound(format!("{own} in {EFFECT}")));
        }
        text = text.replace(own, other);
    }
    Ok(text)
}

/// The number of FRAME_BLEND_MODE. Anno 117 has one way only.
fn way(own: &Cycle) -> u8 {
    match own.change {
        Change::AtTheEnd { way, .. } => way,
        Change::Always => 0,
    }
}

/// The numbers of one material.
pub fn numbers(own: &Cycle) -> Json {
    let film = &own.film;
    let part = match own.change {
        Change::AtTheEnd { part, .. } => part,
        Change::Always => 0.0,
    };
    let three = |[x, y]: [f64; 2]| Json::from_iter([x, y, 0.0]);
    let is_on = |own: bool| Json::from(f64::from(u8::from(own)));
    let all = [
        ("cNumFrames", film.frames.into()),
        ("cFrameDuration", film.frame_duration.into()),
        ("cBlendDuration", (part * film.frame_duration).into()),
        ("numSubImages", three([film.columns, film.rows])),
        ("uvTiling", three(film.tiling)),
        ("cEnableDiffuseRamp", is_on(own.colors.is_some())),
        ("cEnableEmissiveRamp", is_on(own.glow.is_some())),
        ("cEmissiveIntensity", own.glow.as_ref().map_or(0.0, |own| own.1).into()),
    ];
    Json::Object(all.map(|(name, own)| (name.to_owned(), own)).into())
}

/// The steps for the ways that are asked for, by their number.
pub fn read(game: &Game, all: &[&Cycle]) -> Result<Json, NotFound> {
    let mut ways: Vec<u8> = all.iter().map(|own| way(own)).collect();
    ways.sort_unstable();
    ways.dedup();
    let one = |own: u8| {
        let steps = match game.which {
            Which::Anno1800 => at_the_end(game, own)?,
            Which::Anno117 => always(game)?,
        };
        Ok((own.to_string(), Json::Object(steps.json().into())))
    };
    Ok(Json::Object(ways.into_iter().map(one).collect::<Result<_, NotFound>>()?))
}

pub fn name(own: &Cycle) -> String {
    way(own).to_string()
}

fn code(game: &Game, name: &str, before: &str) -> Result<String, NotFound> {
    let own = game.bytes(&format!("data/shaders/{name}")).map_err(NotFound)?;
    let own = format!("{before}\n{}", code_of(&String::from_utf8_lossy(&own)));
    Ok(preprocessed(&own, &["true", "FLIPBOOK_ENABLED"]))
}

/// What stands in the braces of that function.
fn inside(text: &str, name: &str) -> Result<String, NotFound> {
    let own = function(text, name)?;
    let missing = || NotFound(format!("the body of {name}"));
    let from = own.find('{').ok_or_else(missing)? + 1;
    let body = block(&own, from, from).ok_or_else(missing)?;
    Ok(body.trim_end().trim_end_matches('}').into())
}

/// *text* up to the first *last*, without what is before the first *first*.
fn part(text: &str, first: &str, last: &str) -> Result<String, NotFound> {
    let from = text.find(first).ok_or_else(|| NotFound(format!("{first} in {EFFECT}")))?;
    let to = text[from..].find(last).ok_or_else(|| NotFound(format!("{last} in {EFFECT}")))?;
    Ok(text[from..from + to].into())
}

fn at_the_end(game: &Game, way: u8) -> Result<Finished, NotFound> {
    let effect = code(game, EFFECT, &format!("#define FRAME_BLEND_MODE {way}"))?;
    let basics = code(game, BASICS, "")?;
    let functions = function(&basics, "AbsPow")? + "\n";
    // The picture is read as light already.
    let body = inside(&effect, "psFrameCycle")?;
    let from = body.find("float4 diff").ok_or_else(|| NotFound(format!("diff in {EFFECT}")))?;
    let to = from + body[from..].find(';').ok_or_else(|| NotFound("diff".into()))? + 1;
    let body = put(body[..to].replace("GammaToLinear(", "("), &PUTS_1800)?;
    finished(&functions, &body, "diff", None)
}

fn always(game: &Game) -> Result<Finished, NotFound> {
    let effect = code(game, EFFECT, "")?;
    let linear = function(&code(game, BASICS, "")?, "LinearStep")?;
    let flipbook = put(inside(&code(game, FLIPBOOK, "")?, "CalculateFlipbookUV")?, &PUTS_FLIPBOOK)?;
    let shading = inside(&effect, "GetFrameCycleShading")?;
    let shading =
        put(part(&shading, "const float4 currSample", "const bool alphaBlendEnabled")?, &PUTS_117)?;
    let body = format!(
        "float2 currFrameUV; float2 nextFrameUV; float frameBlend; float2 dx; float2 dy;
        float2 tiledTexCoord = TexCoord.xy * uvTiling; {flipbook}
        float2 currUV = currFrameUV; float2 nextUV = nextFrameUV; float t = frameBlend; {shading}
        float3 glow = emissiveSample.rgb * emissiveSample.a;"
    );
    finished(&linear, &body, "albedo", Some("glow"))
}

fn finished(
    functions: &str,
    body: &str,
    color: &str,
    glow: Option<&str>,
) -> Result<Finished, NotFound> {
    let mut shader = Shader::new(functions, Vec::new())?;
    for (what, name, size) in [
        ("setting", "cNumFrames", 1),
        ("setting", "cFrameDuration", 1),
        ("setting", "cBlendDuration", 1),
        ("setting", "numSubImages", 2),
        ("setting", "uvTiling", 2),
        ("setting", "cEnableDiffuseRamp", 1),
        ("setting", "cEnableEmissiveRamp", 1),
        ("setting", "cEmissiveIntensity", 1),
        ("place", "Seconds", 1),
        ("place", "TexCoord", 3),
    ] {
        let own = shader.program.step(what, vec![Input::Name(name.into())]);
        shader.knows(name, Thing::unknown(size, own));
    }
    let further = glow.map_or(String::new(), |own| format!("float3 Glow = {own};"));
    let body =
        format!("{{ {body} float3 Color = {color}.rgb; float Alpha = {color}.a; {further} }}");
    let found = shader.run(&body, Vec::new())?;
    let one = |name: &'static str| {
        let own = found.iter().rev().find(|own| own.0 == name).and_then(|own| own.1.input());
        Ok((name, own.ok_or_else(|| NotFound(format!("{name} of {EFFECT}")))?))
    };
    let names = ["Color", "Alpha"].into_iter().chain(glow.map(|_| "Glow"));
    let outputs = names.map(one).collect::<Result<Vec<_>, NotFound>>()?;
    Ok(shader.program.finished(outputs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the games"]
    fn the_shipped_changes_give_the_steps() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let ways = if game.which == Which::Anno1800 { 0..4 } else { 0..1 };
            for way in ways {
                let own = match game.which {
                    Which::Anno1800 => at_the_end(&game, way),
                    Which::Anno117 => always(&game),
                };
                let own = own.unwrap_or_else(|own| panic!("{own}"));
                println!("CHANGES {:?} {way}: {:?} {:?}", game.which, own.steps, own.outputs);
            }
        }
    }
}
