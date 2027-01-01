//! The rocks of Anno 1800 for Blender: prop_terrain.fx, up to the point where the game lights the surface, as steps for
//! each setting of its two switches. The twin of app/terrain_stone_nodes.py.
//!
//! Left out, by name: cUseTerrainGrit, USE_TERRAIN_TINT and cAdaptToTerrainNormal, which need the island that a rock
//! stands on, and GetArcticTerrainSubSurfaceScattering, light that shines through ice: it belongs to the lighting of the
//! game and measures the ice in its shadow map.
use std::collections::BTreeSet;

use super::source::{default, fields, function, preprocessed};
use super::work::{Shader, Thing};
use super::{Finished, Input, NotFound};
use crate::game::{Game, Which};
use crate::ground::Stone;
use crate::json::Json;
use crate::shaders::code_of;

const EFFECT: &str = "data/shaders/fx/prop_terrain.fx";
const TERRAIN: &str = "data/shaders/include/functions_terrain.fxh";
const BASICS: &str = "data/shaders/include/functions.fxh";
const OF_BASICS: [&str; 4] = ["ToFloat3", "AbsPow", "GammaToLinear", "LinearStep"];
const OF_TERRAIN: [&str; 4] = [
    "GetTriPlanarWeights",
    "TransformTriPlanarNormalMapsToWS",
    "GetArcticTerrainGloss",
    "AddArcticTerrainIceEffect",
];
const SAMPLES: &str = "TerrainTexSamples";
/// Here the shader has the surface, and goes on to light it.
const END: &str = "DitheredClip(";

/// The bits of a variant, with the switch of each.
const STONE: usize = 1;
const FROST: usize = 2;
const SWITCHES: [(usize, &str); 2] =
    [(STONE, "ENABLE_TERRAIN_MATERIAL"), (FROST, "ENABLE_ARCTIC_SHADING")];
const VARIANTS: [usize; 3] = [STONE, FROST, STONE | FROST];
/// The settings that a variant reads. A material in a GLB has them in this order.
const NUMBERS: [(&str, usize); 4] = [
    ("cTerrainTexRepetition", STONE),
    ("cSubSurfaceTiling", FROST),
    ("cSubSurfaceDistortion", FROST),
    ("cSubSurfaceDepth", FROST),
];
/// Where a material in a GLB says the number of a texture.
const TEXTURES: [(&str, &str); 5] = [
    ("cPropTerrainDiffuseTex", "diffuseTexture"),
    ("cPropTerrainNormalTex", "normalTexture"),
    ("cPropArcticSpecTex", "specTexture"),
    ("cPropTerrainArcticSpecTex", "specTexture"),
    ("cSubSurfaceTex", "iceTexture"),
];

/// The steps for one setting of the switches.
pub struct Rock {
    switches: Vec<&'static str>,
    settings: Vec<&'static str>,
    textures: BTreeSet<String>,
    /// What the effect gives a material that leaves a setting or a texture out.
    defaults: Vec<(String, String)>,
    finished: Finished,
}

fn on(variant: usize) -> Vec<&'static str> {
    SWITCHES.iter().filter(|own| own.0 & variant != 0).map(|own| own.1).collect()
}

fn rock([effect, terrain, basics]: [&str; 3], variant: usize) -> Result<Rock, NotFound> {
    let switches = on(variant);
    let (whole, effect) = (effect, preprocessed(effect, &switches));
    let (terrain, basics) = (preprocessed(terrain, &[]), preprocessed(basics, &[]));
    let mut functions = Vec::new();
    for (code, names) in [(&basics, OF_BASICS), (&terrain, OF_TERRAIN)] {
        for name in names {
            functions.push(function(code, name)?);
        }
    }
    let mut structs = Vec::new();
    if variant & STONE != 0 {
        functions.push(function(&effect, "SampleTerrainTextures")?);
        structs.push((SAMPLES.to_string(), fields(&effect, SAMPLES)?));
    }
    let mut shader = Shader::new(&functions.join("\n"), structs)?;
    shader.knows("simpleShader", Thing::number(0.0));
    let settings: Vec<&str> =
        NUMBERS.iter().filter(|own| own.1 & variant != 0).map(|own| own.0).collect();
    let unknown = |shader: &mut Shader, what, size, name: &str| {
        Thing::unknown(size, shader.program.step(what, vec![Input::Name(name.into())]))
    };
    for name in &settings {
        let own = unknown(&mut shader, "setting", 1, name);
        shader.knows(name, own);
    }
    let camera = unknown(&mut shader, "place", 3, "cCamPosition");
    shader.knows("cCamPosition", camera);
    let places =
        [("PositionWS", 3), ("NormalWS", 3), ("TangentWS", 3), ("BitangentWS", 3), ("TexCoord", 2)];
    let places =
        places.map(|(name, size)| (name.to_string(), unknown(&mut shader, "place", size, name)));
    let body = function(&effect, "psProp")?;
    let begins = body.find('{').unwrap_or(0);
    let ends = body.find(END).ok_or_else(|| NotFound(format!("{END} in psProp")))?;
    let input = vec![("input".to_string(), Thing::fields(places.into()))];
    let found = shader.run(&format!("{}}}", &body[begins..ends]), input)?;
    let mut outputs = Vec::new();
    for name in ["albedo", "normalWS", "gloss"] {
        let own = found.iter().find(|own| own.0 == name).and_then(|own| own.1.input());
        outputs.push((name, own.ok_or_else(|| NotFound(format!("{name} in psProp")))?));
    }
    let finished = shader.program.finished(outputs);
    let picture = |(operation, inputs): &(&str, Vec<Input>)| match inputs.first() {
        Some(Input::Name(name)) if operation.starts_with("texture") => Some(name.clone()),
        _ => None,
    };
    let textures: BTreeSet<String> = finished.steps.iter().filter_map(picture).collect();
    let names = settings.iter().map(|own| own.to_string()).chain(textures.iter().cloned());
    let defaults = names.filter_map(|name| default(whole, &name).map(|own| (name, own))).collect();
    Ok(Rock { switches, settings, textures, defaults, finished })
}

/// The steps for all rocks; none in Anno 117, which has no such effect here.
pub fn rocks(game: &Game) -> Result<Vec<Rock>, NotFound> {
    if game.which != Which::Anno1800 {
        return Ok(Vec::new());
    }
    let read = |name: &str| {
        let own = game.bytes(name).map_err(NotFound)?;
        Ok(code_of(&String::from_utf8_lossy(&own)))
    };
    let codes = [read(EFFECT)?, read(TERRAIN)?, read(BASICS)?];
    VARIANTS.into_iter().map(|own| rock(codes.each_ref().map(String::as_str), own)).collect()
}

impl Rock {
    fn json(&self) -> Json {
        let defaults = self.defaults.iter().map(|(name, own)| (name.clone(), own.as_str().into()));
        let mut own = vec![
            ("switches".into(), Json::from_iter(self.switches.iter().copied())),
            ("settings".into(), Json::from_iter(self.settings.iter().copied())),
            ("textures".into(), Json::from_iter(self.textures.iter().map(String::as_str))),
            ("defaults".into(), Json::Object(defaults.collect())),
        ];
        own.extend(self.finished.json());
        Json::Object(own)
    }

    /// The textures of the effect itself that a rock falls back on. *value*: what its .prp says of a name.
    pub fn default_textures<'a>(&self, value: impl Fn(&str) -> &'a str) -> Vec<&str> {
        let is_mine =
            SWITCHES.iter().all(|own| (value(own.1) == "1") == self.switches.contains(&own.1));
        let missing =
            |own: &&(String, String)| self.textures.contains(&own.0) && value(&own.0).is_empty();
        self.defaults.iter().filter(|_| is_mine).filter(missing).map(|own| own.1.as_str()).collect()
    }
}

/// `ANNO_RDA_ROCK_SHADERS`: the steps, and where a GLB keeps what they need.
pub fn told(rocks: &[Rock]) -> Json {
    let variants = VARIANTS.iter().map(|&own| (own.to_string(), Json::from_iter(on(own))));
    let textures = TEXTURES.iter().map(|&(name, own)| (name.to_string(), own.into()));
    Json::Object(vec![
        ("programs".into(), Json::from_iter(rocks.iter().map(Rock::json))),
        ("variants".into(), Json::Object(variants.collect())),
        ("numbers".into(), Json::from_iter(NUMBERS.map(|own| own.0))),
        ("textures".into(), Json::Object(textures.collect())),
    ])
}

/// What a material in a GLB says of its *stone*, by the names of `told`; *texture* gives the number of one in the file.
/// None: one of them cannot be read.
pub fn of_material(stone: &Stone, mut texture: impl FnMut(&str) -> Option<usize>) -> Option<Json> {
    let (mut variant, mut numbers, mut pictures) = (0, [0.0; 4], Vec::new());
    if let Some((size, diffuse, normal)) = &stone.rock {
        variant |= STONE;
        numbers[0] = *size;
        pictures.extend([("diffuseTexture", diffuse), ("normalTexture", normal)]);
    }
    if let Some(own) = &stone.frost {
        variant |= FROST;
        numbers[1..].copy_from_slice(&[own.tiling, own.distortion, own.depth]);
        pictures.extend([("specTexture", &own.gloss), ("iceTexture", &own.ice)]);
    }
    let mut found =
        vec![("variant".to_string(), variant.into()), ("numbers".into(), Json::from_iter(numbers))];
    for (name, file) in pictures {
        found.push((name.into(), texture(file)?.into()));
    }
    Some(Json::Object(found))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings, textures and usual values are those that the shipped effect declares, and what lights a rock comes out.
    #[test]
    #[ignore = "reads the installed game"]
    fn the_shipped_effect_gives_the_steps() {
        let game =
            Game::open("C:/Program Files (x86)/Steam/steamapps/common/Anno 1800".as_ref()).unwrap();
        let effect = String::from_utf8_lossy(&game.bytes(EFFECT).unwrap()).into_owned();
        let found = rocks(&game).unwrap_or_else(|own| panic!("{own}"));
        let switches: Vec<_> = found.iter().map(|own| own.switches.clone()).collect();
        assert_eq!(switches, VARIANTS.map(on));
        for (rock, variant) in found.iter().zip(VARIANTS) {
            let settings = NUMBERS.iter().filter(|own| own.1 & variant != 0).map(|own| own.0);
            assert_eq!(rock.settings, settings.collect::<Vec<_>>());
            assert!(!rock.textures.is_empty(), "{:?}", rock.switches);
            let known: Vec<&str> = rock.textures.iter().map(String::as_str).collect();
            assert!(known.iter().all(|own| effect.contains(own)), "{known:?}");
            assert!(rock.defaults.iter().all(|own| effect.contains(&own.0)), "{:?}", rock.defaults);
            let outputs: Vec<&str> = rock.finished.outputs.iter().map(|own| own.0).collect();
            assert_eq!(outputs, ["albedo", "normalWS", "gloss"]);
            println!("{:?}: {} steps, {known:?}", rock.switches, rock.finished.steps.len());
        }
        // Each switch adds something of its own.
        let many: Vec<usize> = found.iter().map(|own| own.finished.steps.len()).collect();
        assert!(many[2] > many[0] && many[2] > many[1], "{many:?}");
    }
}
