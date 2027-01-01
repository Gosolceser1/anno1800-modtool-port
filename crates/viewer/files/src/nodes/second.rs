//! How much of its second pictures a surface of Anno 117 shows, for Blender: `GetMaterialBlendFactor` of
//! model_common.fxh as steps (`Finished`). The alpha of the corners says it, and low places of a map of heights go first.
use super::source::{function, preprocessed};
use super::work::{Shader, Thing};
use super::{Finished, Input, NotFound};
use crate::game::{Game, Which};
use crate::json::Json;
use crate::shaders::code_of;

const MODEL: &str = "model_common.fxh";
const NAME: &str = "GetMaterialBlendFactor";
pub const SHARE: &str = "Share";

/// Without a map of heights, and with one.
pub fn read(game: &Game) -> Result<[Finished; 2], NotFound> {
    if game.which != Which::Anno117 {
        return Err(NotFound("second pictures: Anno 117 has them".into()));
    }
    let one = |switches: &[&str]| {
        let code = |name: &str| {
            let own = game.bytes(&format!("data/shaders/include/{name}")).map_err(NotFound)?;
            Ok(preprocessed(&code_of(&String::from_utf8_lossy(&own)), switches))
        };
        let functions =
            [function(&code("functions.fxh")?, "BlendSplat")?, function(&code(MODEL)?, NAME)?];
        // The picture is known by its name.
        let mut functions = functions.join("\n");
        if let Some(from) = functions.find("const uint heightMapIndex") {
            let to = functions[from..].find(';').ok_or_else(|| NotFound(NAME.into()))?;
            functions.replace_range(from..=from + to, "");
        }
        let mut shader = Shader::new(&functions, Vec::new())?;
        shader.knows("heightMapIndex", Thing::Named("cHeightMap".into()));
        for (what, name, size) in [
            ("setting", "cMaterialBlendModifier", 1),
            ("place", "VertexAlpha", 1),
            ("place", "TexCoord", 3),
        ] {
            let own = shader.program.step(what, vec![Input::Name(name.into())]);
            shader.knows(name, Thing::unknown(size, own));
        }
        let body = format!(
            "{{ float share = {NAME}(VertexAlpha, TexCoord.xy, TexCoord.xy, TexCoord.xy); }}"
        );
        let found = shader.run(&body, Vec::new())?;
        let own = found.iter().find(|own| own.0 == "share").and_then(|own| own.1.input());
        let own = own.ok_or_else(|| NotFound(NAME.into()))?;
        Ok(shader.program.finished(vec![(SHARE, own)]))
    };
    Ok([one(&["true"])?, one(&["true", "HEIGHT_MAP_ENABLED"])?])
}

/// As the scripts of Blender read it.
pub fn told(own: &[Finished; 2]) -> Json {
    let steps = |own: &Finished| Json::Object(own.json().into());
    Json::Object(vec![("plain".into(), steps(&own[0])), ("byHeight".into(), steps(&own[1]))])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the games"]
    fn the_shipped_second_pictures_give_the_steps() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            match read(&game) {
                Err(own) => assert!(game.which == Which::Anno1800, "{own}"),
                Ok(all) => {
                    all.iter().for_each(|own| println!("SECOND {:?} {:?}", own.steps, own.outputs))
                }
            }
        }
    }
}
