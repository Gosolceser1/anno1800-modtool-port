//! The wall of a room behind the windows of Anno 117, for Blender: `ApplyWindowInterior` of functions_pbr.fxh as steps
//! (`Finished`). The picture of the windows says where it is seen, and its blurred copy where light falls in.
use super::source::{block, function, preprocessed};
use super::work::{Shader, Thing};
use super::{Finished, Input, NotFound};
use crate::game::{Game, Which};
use crate::json::Json;
use crate::layers::Room;
use crate::material::Material;
use crate::shaders::code_of;

const PBR: &str = "functions_pbr.fxh";
const SWITCHES: [&str; 4] =
    ["true", "WINDOW_INTERIOR_ENABLED", "NIGHT_GLOW_ENABLED", "WINDOW_MASK_DARKENING_ENABLED"];
/// The function itself hears of its places by a struct and of the camera by a buffer.
const PUTS: [(&str, &str); 8] = [
    ("GetModelTangentBitangentWS(tangentWS, bitangentWS, input);", ""),
    ("float3 tangentWS;", "float3 tangentWS = TangentWS;"),
    ("float3 bitangentWS;", "float3 bitangentWS = BitangentWS;"),
    ("cCameraBuffer[CAMERA_JITTERED].CamPosition.xyz", "cCamPosition"),
    ("input.PositionWS.xyz", "PositionWS"),
    ("input.PositionWS", "PositionWS"),
    ("input.Normal", "NormalWS"),
    ("gbuffer.", "g"),
];
/// What the G-buffer has before: the colour, and the parts of the two kinds of light that are left.
const BEFORE: &str =
    "float3 gAlbedo = Albedo; float gSelfShadow = 1.0; float gGlow = 1.0; float gUserData = 1.0;";
/// The new colour, the part of the light by day that is left, and that of the light by night.
const OUTPUTS: [(&str, &str); 3] =
    [("Albedo", "gAlbedo"), ("Glow", "gGlow"), ("NightGlow", "gUserData")];

/// What a material says of the room, and the picture of its windows. None: it has none.
pub fn of(own: &Material) -> Option<(Room, &str)> {
    own.layers.room.zip(own.night_glow.as_deref())
}

pub fn numbers(own: &Room) -> Json {
    Json::Object(vec![
        ("cWindowInteriorDistance".into(), own.distance.into()),
        ("cWindowInteriorScale".into(), own.scale.into()),
        ("cWindowInteriorOffset".into(), Json::from_iter([own.offset[0], own.offset[1], 0.0])),
    ])
}

/// The steps. Err: also in Anno 1800, which has no such rooms.
pub fn read(game: &Game) -> Result<Finished, NotFound> {
    if game.which != Which::Anno117 {
        return Err(NotFound("rooms behind windows: Anno 117 has them".into()));
    }
    let code = |name: &str| {
        let own = game.bytes(&format!("data/shaders/include/{name}")).map_err(NotFound)?;
        Ok(preprocessed(&code_of(&String::from_utf8_lossy(&own)), &SWITCHES))
    };
    let basics = code("functions.fxh")?;
    let mut functions = function(&basics, "Max3")?;
    functions.push('\n');
    functions += &function(&basics, "Pow2")?;
    let own = function(&code(PBR)?, "ApplyWindowInterior")?;
    let missing = |what: &str| NotFound(format!("{what} in ApplyWindowInterior of {PBR}"));
    let inside = own.find('{').ok_or_else(|| missing("{"))? + 1;
    let mut body = block(&own, inside, inside).ok_or_else(|| missing("}"))?.to_owned();
    body.truncate(body.rfind('}').ok_or_else(|| missing("}"))?);
    for (what, other) in PUTS {
        if !body.contains(what) {
            return Err(missing(what));
        }
        body = body.replace(what, other);
    }
    let mut shader = Shader::new(&functions, Vec::new())?;
    for (what, name, size) in [
        ("setting", "cWindowInteriorDistance", 1),
        ("setting", "cWindowInteriorScale", 1),
        ("setting", "cWindowInteriorOffset", 2),
        ("place", "Albedo", 3),
        ("place", "PositionWS", 3),
        ("place", "cCamPosition", 3),
        ("place", "TangentWS", 3),
        ("place", "BitangentWS", 3),
        ("place", "NormalWS", 3),
    ] {
        let own = shader.program.step(what, vec![Input::Name(name.into())]);
        shader.knows(name, Thing::unknown(size, own));
    }
    shader.knows("dx", Thing::number(0.0));
    shader.knows("dy", Thing::number(0.0));
    shader.knows("windowMaskIdx", Thing::Named("cNightGlowMap".into()));
    let at = shader.program.step("place", vec![Input::Name("TexCoord".into())]);
    let input = vec![("TexCoord".into(), Thing::unknown(3, at))];
    let scope = vec![("input".into(), Thing::fields(input))];
    // What says which picture it is: known by its name.
    let line =
        body.find("const uint").and_then(|from| Some((from, from + body[from..].find(';')?)));
    let (from, to) = line.ok_or_else(|| missing("windowMaskIdx"))?;
    body.replace_range(from..=to, "");
    let found = shader.run(&format!("{{ {BEFORE} {body} }}"), scope)?;
    let one = |(name, own): (&'static str, &str)| {
        let own = found.iter().rev().find(|found| found.0 == own).and_then(|own| own.1.input());
        Ok((name, own.ok_or_else(|| missing(name))?))
    };
    let outputs = OUTPUTS.into_iter().map(one).collect::<Result<Vec<_>, NotFound>>()?;
    Ok(shader.program.finished(outputs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the games"]
    fn the_shipped_rooms_give_the_steps() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            match read(&game) {
                Err(own) => assert!(game.which == Which::Anno1800, "{own}"),
                Ok(own) => println!("ROOMS {} {:?} {:?}", own.steps.len(), own.steps, own.outputs),
            }
        }
    }
}
