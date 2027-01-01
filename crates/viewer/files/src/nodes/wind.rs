//! How the wind moves corners, for Blender: the functions of the shipped shaders that the vertex shaders call, as steps
//! (`Finished`), of which Blender makes nodes. All numbers and formulas in them are those of the source.
//!
//! Anno 1800: `ComputeWind` (functions.fxh), `ComputeFieldWind` (functions_prop.fxh), called as prop_plant.fx does, and
//! `ApplyWindRipplesVS` (functions_environment.fxh). Anno 117: `ComputeWind` (functions_wind.fxh),
//! `ComputeRiverMovement` (functions_vegetation.fxh) and its own `ApplyWindRipplesVS`.
//!
//! OURS: Anno 117 lets the wind of its plants fade with the distance from the camera (`GetWindDistanceFactor`). A file has
//! no camera of the game, so there it blows wholly everywhere.
use super::source::{function, preprocessed};
use super::work::{Shader, Thing};
use super::{Finished, Input, NotFound};
use crate::game::{Game, Which};
use crate::json::Json;
use crate::layers::{RippleKind, Ripples};
use crate::material::Material;
use crate::plants::Sway;
use crate::shader_text::ShaderText;
use crate::shaders::code_of;

/// Of each file what is needed of it.
type Parts = [(&'static str, &'static [&'static str])];

const OF_1800: &Parts = &[
    ("functions.fxh", &["AbsPow", "LinearStep", "SmoothStep", "Rand", "ComputeWind"]),
    ("functions_prop.fxh", &["ComputeFieldWind"]),
    ("functions_environment.fxh", &["GetWindRippleCoords", "ApplyWindRipplesVS"]),
];
const OF_117: &Parts = &[
    ("functions.fxh", &["AbsPow", "LinearStep", "SmoothStep"]),
    (
        "functions_wind.fxh",
        &[
            "Oscillate",
            "WindGustStrength",
            "GlobalWindSpeedTree",
            "BranchWind",
            "LeafRippleSpeedTree",
            "ComputeWind",
        ],
    ),
    ("functions_vegetation.fxh", &["ComputeRiverMovement"]),
    ("functions_environment.fxh", &["GetWindRippleCoords", "ApplyWindRipplesVS"]),
];
/// The struct that holds the numbers of a plant of Anno 117 (`Sway::Plant`). The program makes it from the fields of the
/// materials; no shipped file writes it out.
const PLANT: &str = "ModelPlantStruct";
const OF_PLANT: [&str; 7] = [
    "cGlobalWindHeightExponent",
    "cGlobalWindMoveDistance",
    "cGlobalWindFrequency",
    "cGlobalWindDirectionalAdherence",
    "cBranchWindMoveDistance",
    "cLeafRipplesFrequency",
    "cLeafRipplesMoveDistance",
];

const RIPPLES: &str = "ripples";

/// What calls the text of Anno 1800, as prop_plant.fx and, for grass, prop_terrain_object.fxh do. *Leaf* and *Alpha*:
/// red and alpha of the corner.
const CALLS_1800: [(&str, &str); 4] = [
    (
        "plant",
        "{ ComputeWind(PositionWS, PositionOS, CenterWS, NormalWS, leaf * ScaleY * Leaf,
             trunk * ScaleY); }",
    ),
    (
        "grass",
        "{ ComputeWind(PositionWS, PositionOS, CenterWS,
             float3(cWindDirection.x, 0.0, cWindDirection.y), leaf * ScaleY * PositionOS.y,
             trunk * ScaleY); }",
    ),
    ("field", "{ float boost; ComputeFieldWind(PositionWS, ScaleY, boost, PositionOS); }"),
    (RIPPLES, "{ ApplyWindRipplesVS(PositionWS, PositionOS, NormalWS); }"),
];
const CALLS_117: [(&str, &str); 3] = [
    (
        "plant",
        "{ float boost; float3 stands = PositionWS;
           ComputeWind(cPlant, cTimer.x, cWindDirection, cWindStrength, cAccumulatedWind,
             PositionWS, PositionOS * ScaleY, CenterWS, Leaf, cWindColorBoost, boost);
           PositionWS = lerp(PositionWS, stands, saturate(cStays)); }",
    ),
    ("river", "{ ComputeRiverMovement(PositionWS, PositionOS, cWorld, cTimer.x); }"),
    (
        RIPPLES,
        "{ ApplyWindRipplesVS(PositionWS, PositionOS, NormalWS, cAccumulatedWind, cWindDirection,
             cWindStrength); }",
    ),
];
/// Ours: see the head.
const EVERYWHERE: &str = "float GetWindDistanceFactor(float3 positionWS) { return 1.0; }
float3x3 GetNormaldMatrix(float4x3 own) { return own; }";

/// What stands in model_common.fxh before the share of its place that a plant keeps where nothing burns.
const STAYS: &str = "lerp(currWindPos, currPositionWS, saturate(wildfireIntensity +";

/// The numbers of each material (`of_material`, `of_ripples`), as the steps ask for them.
const NUMBERS: [&str; 8] = [
    "trunk",
    "leaf",
    "cWindRippleTiling",
    "cWindRippleSpeed",
    "cWindRippleMeshIntensity",
    "cMoveFrequency",
    "cMoveAmount",
    BRIGHTER,
];

/// How much of a gust is seen in the colour of a plant or field.
const BRIGHTER: &str = "cWindColorBoost";
/// The outputs of the steps, and what they are called in the calls: where the corner goes, and what the game multiplies the
/// colour by there (`albedo *= input.ColorBoost`, prop_plant.fx; `psBase.Albedo *= input.ColorBoost`, model_common.fxh).
const OUTPUTS: [(&str, &str); 2] = [("PositionWS", "PositionWS"), ("ColorBoost", "boost")];

/// One way of moving: what it is called in a material of the file, and its steps.
pub struct Moves {
    pub name: &'static str,
    pub(super) finished: Finished,
}

/// What of a game the calls are worked through with.
struct Source {
    functions: String,
    /// Of `TeaRand`: what is added, the four keys, how far the bits go up and down.
    tea: Vec<f64>,
    /// A whole turn, TWOPI of defines.fxh of Anno 117.
    turn: f64,
    /// How much of its place a plant of Anno 117 keeps where nothing burns (model_common.fxh).
    stays: f64,
}

impl Moves {
    /// Whether it reads the picture of that name.
    pub fn asks(&self, picture: &str) -> bool {
        let is_it = |own: &Input| matches!(own, Input::Name(own) if own == picture);
        self.finished.steps.iter().any(|own| own.1.iter().any(is_it))
    }
}

fn worked(source: &Source, (name, call): (&'static str, &str)) -> Result<Moves, NotFound> {
    let plant = OF_PLANT.map(|name| (name.to_string(), "float".to_string()));
    let structs = vec![(PLANT.to_string(), plant.into())];
    let mut shader = Shader::new(&source.functions, structs)?;
    let unknown = |shader: &mut Shader, what, size, name: &str| {
        Thing::unknown(size, shader.program.step(what, vec![Input::Name(name.into())]))
    };
    for name in NUMBERS {
        let own = unknown(&mut shader, "setting", 1, name);
        shader.knows(name, own);
    }
    let plant = OF_PLANT.map(|name| (name.into(), unknown(&mut shader, "setting", 1, name)));
    let plant = Thing::fields(plant.into());
    shader.knows("cPlant", plant);
    let tea = source.tea.iter().map(|own| (String::new(), Thing::number(*own))).collect();
    shader.knows("TeaRand", Thing::fields(tea));
    shader.knows("TWOPI", Thing::number(source.turn));
    shader.knows("cStays", Thing::number(source.stays));
    let seconds = unknown(&mut shader, "place", 1, "cTimer");
    shader.knows("cTimer", Thing::fields(vec![("x".into(), seconds)]));
    for (name, size) in [("cWindDirection", 2), ("cAccumulatedWind", 2), ("cWindStrength", 1)] {
        let own = unknown(&mut shader, "place", size, name);
        shader.knows(name, own);
    }
    // Only its first row is asked for: where the x of the object goes.
    let along = unknown(&mut shader, "place", 3, "AlongWS");
    let none = Thing::unknown(3, Input::Triple([0.0; 3]));
    shader.knows("cWorld", Thing::rows(&[along, none.clone(), none])?);
    let places = [
        ("PositionWS", 3),
        ("PositionOS", 3),
        ("CenterWS", 3),
        ("NormalWS", 3),
        ("ScaleY", 1),
        ("Leaf", 1),
    ];
    let scope = places
        .map(|(name, size)| (name.to_string(), unknown(&mut shader, "place", size, name)))
        .into();
    let within = |own: NotFound| NotFound(format!("{} in the wind of {name}", own.0));
    let found = shader.run(call, scope).map_err(within)?;
    let outputs = OUTPUTS.iter().filter_map(|(name, called)| {
        let own = found.iter().find(|own| own.0 == *called)?;
        Some((*name, own.1.input()?))
    });
    let outputs: Vec<_> = outputs.collect();
    if outputs.first().is_none_or(|own| own.0 != OUTPUTS[0].0) {
        return Err(NotFound("PositionWS after the wind".into()));
    }
    Ok(Moves { name, finished: shader.program.finished(outputs) })
}

/// The numbers of `TeaRand` of functions.fxh of Anno 117, which Blender works out with whole numbers of 32 bits: the
/// text has to be the one that is known, only its numbers are free.
fn tea(text: &str) -> Option<Vec<f64>> {
    const KNOWN: &str = "uintTeaRand(uintv0,uintv1){constuintdelta=#;constuintk[4]={#,#,#,#};v0+=((v1<<#)+k[0])\
                         ^(v1+delta)^((v1>>#)+k[1]);v1+=((v0<<#)+k[2])^(v0+delta)^((v0>>#)+k[3]);returnv1;}";
    let text: String = text.chars().filter(|own| !own.is_whitespace()).collect();
    let (mut found, mut left) = (Vec::new(), text.as_str());
    for (at, part) in KNOWN.split('#').enumerate() {
        if at > 0 {
            let ends = left.find(|own: char| !own.is_ascii_alphanumeric())?;
            let (own, rest) = left.split_at(ends);
            let number = match own.strip_prefix("0x") {
                Some(own) => u32::from_str_radix(own, 16),
                None => own.parse(),
            };
            found.push(f64::from(number.ok()?));
            left = rest;
        }
        left = left.strip_prefix(part)?;
    }
    // Both lines move the bits equally far.
    (found.len() == 9 && found[5..7] == found[7..]).then(|| found[..7].to_vec())
}

/// All ways of moving of that game.
pub fn read(game: &Game) -> Result<Vec<Moves>, NotFound> {
    let code = |name: &str| {
        let own = game.bytes(&format!("data/shaders/include/{name}")).map_err(NotFound)?;
        Ok(preprocessed(&code_of(&String::from_utf8_lossy(&own)), &["true"]))
    };
    let is_117 = game.which == Which::Anno117;
    let mut functions = String::new();
    for (file, names) in if is_117 { OF_117 } else { OF_1800 } {
        let code = code(file)?;
        for name in *names {
            functions += &function(&code, name)?;
            functions.push('\n');
        }
    }
    let mut source = Source { functions, tea: Vec::new(), turn: 0.0, stays: 0.0 };
    if !is_117 {
        return CALLS_1800.into_iter().map(|call| worked(&source, call)).collect();
    }
    source.functions += EVERYWHERE;
    let text = game.bytes("data/shaders/include/defines.fxh").map_err(NotFound)?;
    let text = code_of(&String::from_utf8_lossy(&text));
    let turn = text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next()? == "#define" && words.next()? == "TWOPI").then_some(())?;
        words.next()?.trim_matches(['(', ')', 'f']).parse().ok()
    });
    source.turn = turn.ok_or_else(|| NotFound("TWOPI in defines.fxh".into()))?;
    let common =
        ShaderText::read(game, "data/shaders/include/model_common.fxh").map_err(NotFound)?;
    let stays = common.between(STAYS, ')').map_err(NotFound)?.trim().parse().ok();
    source.stays = stays.ok_or_else(|| NotFound("how much of its place a plant keeps".into()))?;
    let own = function(&code("functions.fxh")?, "TeaRand")?;
    source.tea = tea(&own).ok_or_else(|| NotFound("TeaRand as it is known".into()))?;
    CALLS_117.into_iter().map(|call| worked(&source, call)).collect()
}

/// By their names, as the scripts of Blender read them.
pub fn told(all: &[Moves]) -> Json {
    let one = |own: &Moves| (own.name.to_string(), Json::Object(own.finished.json().into()));
    Json::Object(all.iter().map(one).collect())
}

/// The name of what moves that material.
pub fn moves(own: &Material) -> Option<&'static str> {
    match &own.sway {
        Some(own) => Some(by_name(own)),
        None => of_ripples(own.layers.ripples.as_ref()?).map(|_| RIPPLES),
    }
}

fn by_name(own: &Sway) -> &'static str {
    match own {
        Sway::Prop { field: Some(_), .. } => "field",
        Sway::Prop { is_grass: true, .. } => "grass",
        Sway::Prop { .. } | Sway::Plant { .. } => "plant",
        Sway::River { .. } => "river",
    }
}

fn numbered<const N: usize>(moves: &str, numbers: [(&str, f64); N]) -> Vec<(String, Json)> {
    let numbers = numbers.map(|(name, own)| (name.to_string(), own.into()));
    vec![("moves".into(), moves.into()), ("numbers".into(), Json::Object(numbers.into()))]
}

/// Their names in the file: the two pictures of the wind that belong to no material.
pub const PICTURES: [&str; 2] = ["cNoiseTex2", "cWindTex"];

/// Which of them moves something that sways like that, with its numbers. *leaf*: whether the red of a corner says how
/// much it is a leaf; otherwise all is.
pub fn of_material(sway: &Sway) -> Json {
    let (mut own, leaf) = match *sway {
        Sway::Prop { trunk, leaf, field, .. } => {
            let brighter = field.unwrap_or(0.0);
            let numbers = [("trunk", trunk), ("leaf", leaf), (BRIGHTER, brighter)];
            (numbered(by_name(sway), numbers), true)
        }
        Sway::Plant {
            height_exponent,
            distance,
            frequency,
            adherence,
            branch_distance,
            ripple_frequency,
            ripple_distance,
            color_boost,
            has_leaf_mask,
        } => {
            let numbers = [
                height_exponent,
                distance,
                frequency,
                adherence,
                branch_distance,
                ripple_frequency,
                ripple_distance,
            ];
            let numbers = std::array::from_fn::<_, 8, _>(|at| {
                let own = OF_PLANT.get(at).zip(numbers.get(at));
                own.map_or((BRIGHTER, color_boost), |(name, own)| (*name, *own))
            });
            (numbered(by_name(sway), numbers), has_leaf_mask)
        }
        Sway::River { frequency, amount } => (
            numbered(by_name(sway), [("cMoveFrequency", frequency), ("cMoveAmount", amount)]),
            false,
        ),
    };
    own.push(("leaf".into(), leaf.into()));
    Json::Object(own)
}

/// The same of a mesh that ripples (WIND_RIPPLES_ENABLED), and the name of its picture; *by_color*: the alpha of a corner
/// says how strong its wind is. None: only its surface does.
pub fn of_ripples(own: &Ripples) -> Option<(Json, &str)> {
    let RippleKind::Model { mesh_intensity, by_color } = own.kind else { return None };
    let picture = own.texture.as_deref().filter(|_| mesh_intensity != 0.0)?;
    let numbers = [
        ("cWindRippleTiling", own.tiling),
        ("cWindRippleSpeed", own.speed),
        ("cWindRippleMeshIntensity", mesh_intensity),
    ];
    let mut found = numbered(RIPPLES, numbers);
    found.push(("alpha".into(), by_color.into()));
    Some((Json::Object(found), picture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_known_way_of_drawing_is_taken() {
        let own = "uint TeaRand(uint v0, uint v1)\n{ const uint delta = 0x9e; const uint k[4] = { 1, 2, 3, 0xF };
                   v0 += ((v1 << 4) + k[0]) ^ (v1 + delta) ^ ((v1 >> 5) + k[1]);
                   v1 += ((v0 << 4) + k[2]) ^ (v0 + delta) ^ ((v0 >> 5) + k[3]); return v1; }";
        assert_eq!(tea(own), Some(vec![158.0, 1.0, 2.0, 3.0, 15.0, 4.0, 5.0]));
        assert_eq!(tea(&own.replace("(v0 << 4)", "(v0 << 3)")), None);
        assert_eq!(tea(&own.replace("+ delta", "- delta")), None);
    }

    /// Each comes out of the shipped text, and asks only for what Blender can give it.
    #[test]
    #[ignore = "needs the games"]
    fn the_shipped_wind_gives_the_steps() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let all = read(&game).unwrap_or_else(|own| panic!("{own}"));
            let names: Vec<&str> = all.iter().map(|own| own.name).collect();
            let wanted: &[&str] = if game.which == Which::Anno1800 {
                &["plant", "grass", "field", "ripples"]
            } else {
                &["plant", "river", "ripples"]
            };
            assert_eq!(names, wanted);
            for own in &all {
                let asks = |(name, inputs): &(&str, Vec<Input>)| match &inputs[0] {
                    Input::Name(own) => Some(format!("{name} {own}")),
                    _ => None,
                };
                let asks: Vec<String> = own.finished.steps.iter().filter_map(asks).collect();
                println!("{}: {} steps, {asks:?}", own.name, own.finished.steps.len());
                let does: std::collections::BTreeSet<_> =
                    own.finished.steps.iter().map(|own| own.0).collect();
                println!("  {does:?}");
            }
        }
    }
}
