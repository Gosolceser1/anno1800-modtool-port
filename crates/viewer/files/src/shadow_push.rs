//! How far an effect pushes grazing faces along the light when it casts a shadow, so that they do not shade themselves.
//! Each effect hands a number of its own to a function of both games' shaders. Anno 1800: models 0.05
//! (model_footer.fxh:113, :145), plants 0.10 (prop_plant.fx:794, :802), all other props 0.0 (prop_terrain.fx:708).
//! Anno 117: models 0.05 (model_base.fxh:779); it has no shaders for props. cloth.fx of both games calls the function
//! that pushes nothing (1800 :756, 117 :825).
use std::collections::{BTreeSet, HashMap};

use crate::shaders::included;
use crate::shadow::words;

/// The functions that push. In each the sixth thing handed over says how far.
const PUSHES: [&str; 3] = [
    "vsObj2ShadowNormalOffsetBias",
    "vsObj2ShadowNormalOffsetBiasEx",
    "CalculatePropShadowCullClipDistances",
];
const HOW_FAR: usize = 5;
const PLAIN: &str = "vsObj2Shadow";

/// What each effect says; one is left out that casts no shadow by any of these functions.
pub(crate) fn of_all(codes: &HashMap<String, String>) -> HashMap<String, f64> {
    let short = |path: &str| path.rsplit('/').next().unwrap_or(path).to_owned();
    let said: HashMap<String, (Option<f64>, Vec<String>)> = codes
        .iter()
        .map(|(path, code)| {
            (short(path), (push(code), included(code).map(str::to_owned).collect()))
        })
        .collect();
    let effects = codes.keys().filter(|path| path.ends_with(".fx"));
    effects.filter_map(|path| Some((path.clone(), nearest(&short(path), &said)?))).collect()
}

/// What the source itself says, else the nearest of those that it includes.
fn nearest(first: &str, said: &HashMap<String, (Option<f64>, Vec<String>)>) -> Option<f64> {
    let (mut seen, mut now) = (BTreeSet::from([first]), vec![first]);
    while !now.is_empty() {
        let all: Vec<_> = now.iter().filter_map(|name| said.get(*name)).collect();
        if let Some(own) = all.iter().find_map(|own| own.0) {
            return Some(own);
        }
        let next = all.iter().flat_map(|own| &own.1).map(String::as_str);
        now = next.filter(|&name| seen.insert(name)).collect();
    }
    None
}

/// The number that a source hands over; 0 where it only calls the function that pushes nothing.
fn push(code: &str) -> Option<f64> {
    let words = words(code);
    let calls = |name: &str| {
        let own = words.windows(2).enumerate();
        own.filter(|(_, own)| own[0] == name && own[1] == "(")
            .map(|own| own.0 + 2)
            .collect::<Vec<_>>()
    };
    let far = PUSHES.iter().flat_map(|name| calls(name)).find_map(|at| {
        let given = given(&words[at..]);
        match given.get(HOW_FAR)? {
            [own] => own.trim_end_matches(['f', 'F']).parse().ok(),
            _ => None, // where the function is written, or where it is handed on
        }
    });
    // Where it is written its first word is a type: `in float4 positionWS`.
    let is_plain = calls(PLAIN).iter().any(|&at| words.get(at).is_some_and(|own| own != "in"));
    far.or(is_plain.then_some(0.0))
}

/// The words of each thing that a call hands over, up to the bracket that ends it.
fn given(words: &[String]) -> Vec<&[String]> {
    let (mut deep, mut from, mut found) = (0_usize, 0, Vec::new());
    for (at, word) in words.iter().enumerate() {
        match word.as_str() {
            "(" => deep += 1,
            ")" if deep == 0 => {
                found.push(&words[from..at]);
                break;
            }
            ")" => deep -= 1,
            "," if deep == 0 => {
                found.push(&words[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    #[test]
    fn a_call_says_how_far_and_the_function_itself_does_not() {
        assert_eq!(
            push("vsObj2ShadowNormalOffsetBias(float4(p, 1), a, b, 0.0, n, 0.10);"),
            Some(0.1)
        );
        assert_eq!(
            push("CalculatePropShadowCullClipDistances(a, b, c, d, float3(0, 0, 0), 0.0f);"),
            Some(0.0)
        );
        assert_eq!(
            push("void vsObj2ShadowNormalOffsetBias(in float4 a, b, c, d, e, in float s) {}"),
            None
        );
        assert_eq!(
            push("vsObj2ShadowNormalOffsetBiasEx(a, b, c, d, n, normalOffsetScale, e);"),
            None
        );
        assert_eq!(push("vsObj2Shadow(positionWS, a, b);"), Some(0.0));
        assert_eq!(push("void vsObj2Shadow(in float4 a) {}"), None);
    }

    #[test]
    fn the_nearest_source_counts() {
        let codes = [
            (
                "fx/own.fx",
                "#include \"../include/far.fxh\"\nvsObj2ShadowNormalOffsetBias(a, b, c, d, e, 0.2);",
            ),
            ("fx/asks.fx", "#include \"../include/between.fxh\""),
            ("fx/none.fx", ""),
            // As model_cutout.fx of Anno 117: it takes in a file that pushes and calls the plain function itself.
            ("fx/plain.fx", "#include \"../include/far.fxh\"\nvsObj2Shadow(a, b, c);"),
            ("include/between.fxh", "#include \"far.fxh\"\n#include \"between.fxh\""),
            ("include/far.fxh", "vsObj2ShadowNormalOffsetBias(a, b, c, d, e, 0.3);"),
        ];
        let found = of_all(&codes.map(|(path, code)| (path.to_owned(), code.to_owned())).into());
        assert_eq!(
            found,
            HashMap::from([
                ("fx/own.fx".to_owned(), 0.2),
                ("fx/asks.fx".to_owned(), 0.3),
                ("fx/plain.fx".to_owned(), 0.0)
            ])
        );
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn each_game_says_it_for_its_own_effects() {
        for (name, wanted) in [
            (
                "Anno 1800",
                "model_pbr 0.05 model_water 0.05 model_glass 0.05 model_decal 0.05 model_lowpoly 0.05 prop_plant 0.1 \
                 prop_grass 0 prop_pebble 0 prop_terrain 0 prop_simple_pbr 0 prop_decal_detail 0 cloth 0 \
                 model_cutout 0 model_volume_cutout 0",
            ),
            (
                "Anno 117 - Pax Romana",
                "model_pbr 0.05 model_skin 0.05 model_hair 0.05 model_plant 0.05 model_tree 0.05 model_grass 0.05 \
                 model_glass 0.05 model_water 0.05 model_lowpoly 0.05 cloth 0 \
                 model_cutout 0 model_volume_cutout 0",
            ),
        ] {
            let folder = format!("C:/Program Files (x86)/Steam/steamapps/common/{name}");
            let game = Game::open(folder.as_ref()).unwrap();
            let own: Vec<&str> = wanted.split_whitespace().collect();
            for one in own.chunks(2) {
                let found = game.shaders().shadow_push(&format!("data/shaders/fx/{}.fx", one[0]));
                assert_eq!(found, one[1].parse().ok(), "{name}: {}", one[0]);
            }
        }
    }
}
