//! Anno 1800: the sky that a surface mirrors is as if painted on the walls of a box around its model (GetCubemapDirection
//! in functions_pbr_lighting.fxh:104, called by GetAmbientLighting:50): so a flat pane mirrors another part of the sky at
//! each of its places. Only the mirrored light is bent; the soft light (EnvIrradiance) is not. The middle is the place of
//! the model (model_common.fxh:200, decal_pbr.fx:148) and cEnvironmentBoundingBox.xyz, w half a side. The effects declare
//! the box and its default (model_materials.fxh:245), those with DISABLE_LOCAL_ENVIRONMENT_BBOX have none.
//!
//! Anno 117 has IntersectCubeMap (functions.fxh:790), but nothing calls it: there is no box.
use crate::game::Which;
use crate::quality;
use crate::shadow::{find, words};
use crate::templates::Fields;

/// Above which level of Shader the rays are bent (`#if ... && (SHADER_QUALITY > 0)`). *code*: functions_pbr_lighting.fxh.
/// None: it does not bend them.
pub(crate) fn above(code: &str) -> Option<f64> {
    let words = words(code);
    find(&words, "reflectWS = IntersectCubeMap ( reflectWS , aabbMin , aabbMax , aabbCenter )")?;
    find(&words, "defined ( USE_LOCAL_ENVIRONMENT_BOX ) & & ( SHADER_QUALITY > # )")?
        .first()
        .copied()
}

/// The box of a material: its middle beside the place of the model, and half a side.
pub(crate) fn of(fields: &Fields, above: Option<f64>) -> Option<[f64; 4]> {
    let above = above?;
    let is_bent = quality::level(Which::Anno1800, "Shader").is_none_or(|own| own as f64 > above);
    if !is_bent || !fields.is_on("cuselocalenvironmentbox") {
        return None;
    }
    let side = |side| fields.number(&format!("cenvironmentboundingbox.{side}"));
    Some([side("x")?, side("y")?, side("z")?, side("w")?]).filter(|own| own[3] > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfg::Node;
    use crate::game::Game;

    const CODE: &str = "#if defined(LOCAL) && defined(USE_LOCAL_ENVIRONMENT_BOX) && (SHADER_QUALITY > 0)\n\
                        // IntersectCubeMap() wants it so\n\
                        reflectWS = IntersectCubeMap(reflectWS, aabbMin, aabbMax, aabbCenter);\n#endif";

    #[test]
    fn the_source_says_from_which_level_on() {
        assert_eq!(above(CODE), Some(0.0));
        assert_eq!(above(&CODE.replace("> 0", "> 1")), Some(1.0));
        assert_eq!(above("float3 IntersectCubeMap(float3 reflectVec) {}"), None);
    }

    #[test]
    #[ignore = "needs the installed games: ANNO_1800, ANNO_117"]
    fn only_the_models_of_anno_1800_have_one() {
        let open = |name| Game::open(std::env::var_os(name).unwrap().as_ref()).unwrap();
        let of_effect = |game: &Game, effect: &str, text: &str| {
            let (node, shaders) = (Node::read(text), game.shaders());
            let path = format!("data/shaders/fx/{effect}.fx");
            of(&shaders.templates.fields(&node, &path), shaders.sky_box_above)
        };
        let game = open("ANNO_1800");
        let usual = of_effect(&game, "model_pbr", "").unwrap();
        println!("the usual box: {usual:?}");
        assert!(usual[..3] == [0.0; 3] && usual[3] > 0.0);
        for effect in ["decal_pbr", "model_glass", "model_water"] {
            assert_eq!(of_effect(&game, effect, ""), Some(usual), "{effect}");
        }
        for effect in ["model_decal", "model_icon", "model_vertex_anim", "cloth", "prop_simple_pbr"]
        {
            assert_eq!(of_effect(&game, effect, ""), None, "{effect}");
        }
        let own = "<cEnvironmentBoundingBox.y>1.5</cEnvironmentBoundingBox.y><cEnvironmentBoundingBox.w>9</cEnvironmentBoundingBox.w>";
        assert_eq!(of_effect(&game, "model_pbr", own), Some([0.0, 1.5, 0.0, 9.0]));
        let off = "<cUseLocalEnvironmentBox>0</cUseLocalEnvironmentBox>";
        assert_eq!(of_effect(&game, "model_pbr", off), None);
        let game = open("ANNO_117");
        assert_eq!(game.shaders().sky_box_above, None);
        assert_eq!(of_effect(&game, "model_pbr", own), None);
    }
}
