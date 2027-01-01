//! What the scene shader's settings are when a material or a picture says nothing about them.
//! All others are 0 then.
use std::collections::BTreeMap;

use crate::scene::{Material, THIN, Value};
use crate::versions::GLOW_IN_NORMAL;

/// The texture unit of each picture, as in app/gl_viewer.py. Every one has a place, also when
/// nothing is in it: two kinds of pictures in one unit, and the card draws nothing.
#[rustfmt::skip]
const UNITS: [(&str, u32); 63] = [
    ("u_tex", 0), ("u_shadow_map", 1), ("u_normal_map", 2), ("u_mr_map", 3), ("u_ao_map", 4),
    ("u_dye_map", 5), ("u_glow_map", 6), ("u_bone_tex", crate::bones::UNIT),
    ("u_splat_map", 8), ("u_splat_r", 9), ("u_splat_g", 10), ("u_splat_b", 11), ("u_splat_a", 12),
    ("u_stone_diffuse", 8), ("u_stone_normal", 9), ("u_stone_spec", 10), ("u_stone_ice", 11),
    ("u_water_mirror", 8), ("u_alpha_fade", 13), ("u_height_fade", 14), ("u_cutout_mask", 15),
    ("u_water_flow_map", 16), ("u_water_foam_tex", 17), ("u_water_depth", 18),
    ("u_water_noise_tex", 19), ("u_water_waves", 20), ("u_env_diffuse", 21),
    ("u_env_specular", 22), ("u_brdf_map", 23), ("u_night_glow_map", 24),
    ("u_splat_n_r", 25), ("u_splat_n_g", 26), ("u_splat_n_b", 27), ("u_splat_n_a", 28),
    ("u_second_diffuse", 29), ("u_second_normal", 30), ("u_wind_ripple", 31), ("u_ssao", 32),
    ("u_wind_noise", 33), ("u_wind_gust", 34), ("u_piece_moves", 35), ("u_probe", 36),
    ("u_logo_map", 37), ("u_wall_mirror", 46),
    ("u_sss", 38), ("u_cloud_map", 39), ("u_window_wall", 40), ("u_window_mask", 41),
    ("u_piece_position", 42), ("u_piece_rotation", 43), ("u_places", 44),
    ("u_lamp_atlas", 47), ("u_stone_sun_map", 45), ("u_skin_light", 59),
    ("u_burnt_rows", 50), ("u_burnt_cells", 51), ("u_burnt_noise", 52), ("u_burnt_inside", 53),
    ("u_fall_pieces", 54), ("u_fall_rows", 55), ("u_fall_small", 56), ("u_fall_many", 57), ("u_fall_cube", 58),
];

/// The texture unit that the shader reads the picture *name* from.
pub fn unit(name: &str) -> Option<u32> {
    UNITS.iter().find(|own| own.0 == name).map(|own| own.1)
}

/// Whether a shader with that *source* reads what is in the *unit*.
pub fn reads(source: &str, unit: u32) -> bool {
    UNITS.iter().any(|own| own.1 == unit && names(source, own.0))
}

/// Whether *source* has the setting *name*, or one that begins like it.
pub fn names(source: &str, name: &str) -> bool {
    source.contains(&format!(" {name}"))
}

/// The numbers that are not 0. None of them is a game's: where a material needs one of those
/// (how much glass reflects, the ripples of cloth, where a decal fades), it has to bring it.
#[rustfmt::skip]
const NUMBERS: [(&str, &[f32]); 12] = [
    ("u_factor", &[1.0, 1.0, 1.0, 1.0]),
    ("u_alpha_cutoff", &[0.5]),
    ("u_flat", &[-1.0]),                    // lit, not of one colour
    ("u_color_detail", &[1.0]),
    ("u_gloss_factor", &[1.0]),
    ("u_parallax_scale", &[1.0]),
    ("u_decal_aspect", &[1.0]),
    ("u_plant_ao_intensity", &[1.0]),
    ("u_dye2", &[1.0, 1.0, 1.0]),
    ("u_uv_normal", &[1.0, 0.0, 0.0, 1.0]), // the normal map lies as the colours do
    ("u_uv_direction", &[1.0, 0.0, 0.0, 1.0]),
    ("u_env_max_lod", &[8.0]),
];
const COUNTS: [(&str, i32); 3] =
    [("u_dye_channels", 1), ("u_env_reflection", 1), ("u_shadow_samples", 1)];

/// What a material can say (`looks`), and how many numbers that is: whole ones, then others.
/// Every material says all of it, so that the shaders of all models are the same texts: the
/// driver builds a text that it does not know for two seconds and more.
const WHOLE: [&str; 22] = [
    "u_burnt",
    "u_has_dirt",
    "u_has_holes",
    "u_has_dye",
    "u_logo",
    "u_dye_channels",
    "u_mode",
    "u_kind",
    "u_has_normal",
    "u_normal_alpha_gloss",
    "u_has_mr",
    "u_has_night_glow",
    "u_night_glow_channel",
    "u_normal_flip",
    "u_env_reflection",
    "u_cam_dep_alpha",
    "u_plant_vertex_ao",
    "u_has_glow",
    GLOW_IN_NORMAL,
    "u_gloss_in_red",
    "u_probe_use",
    "u_shine",
];
const PARTS: [(&str, u8); 28] = [
    (THIN, 2),
    ("u_color_detail", 1),
    ("u_dye", 3),
    ("u_dye2", 3),
    ("u_shade", 3),
    ("u_factor", 4),
    ("u_alpha_cutoff", 1),
    ("u_edge_alpha", 2),
    ("u_soft_alpha", 4),
    ("u_cloth_tears", 4),
    ("u_cloth_rim", 4),
    ("u_cloth_sheen", 2),
    ("u_sheen", 4),
    ("u_sheen_use", 2),
    ("u_sun_spot", 2),
    ("u_leaves_below", 2),
    ("u_metallic", 1),
    ("u_plain_glow", 1),
    ("u_ao_strength", 1),
    ("u_gloss", 1),
    ("u_gloss_factor", 1),
    ("u_zero_gloss_fade", 1),
    ("u_glass_reflectivity", 1),
    ("u_plant_ao_intensity", 1),
    ("u_plant_ao_on_albedo", 1),
    ("u_emissive", 3),
    ("u_uv_normal", 4),
    ("u_sky_box", 4),
];
/// The pictures that a material can have.
const PICTURES: [&str; 6] =
    ["u_dye_map", "u_logo_map", "u_tex", "u_normal_map", "u_mr_map", "u_night_glow_map"];

/// The units of the pictures that a material can have.
pub fn pictures() -> impl Iterator<Item = u32> {
    PICTURES.iter().filter_map(|own| unit(own))
}

/// All that a new program has to be told.
pub fn all() -> impl Iterator<Item = (&'static str, Value)> {
    let units = UNITS.iter().map(|&(name, unit)| (name, Value::Ints(1, vec![unit as i32])));
    let numbers =
        NUMBERS.iter().map(|&(name, own)| (name, Value::Floats(own.len() as u8, own.to_vec())));
    units.chain(numbers).chain(COUNTS.iter().map(|&(name, own)| (name, Value::Ints(1, vec![own]))))
}

/// Let every material say all that one can say: else one would keep what the one drawn before it
/// has set.
pub fn complete(materials: &mut [Material]) {
    let whole = WHOLE.iter().map(|&name| (name, Value::Ints(1, vec![0])));
    let empty = |many: u8| Value::Floats(many, vec![0.0; many.into()]);
    let parts = PARTS.iter().map(|&(name, many)| (name, empty(many)));
    let mut said: BTreeMap<String, Value> =
        whole.chain(parts).map(|(name, own)| (name.to_owned(), own)).collect();
    for (name, value) in materials.iter().flat_map(|own| &own.settings) {
        said.entry(name.clone()).or_insert_with(|| zeros(value));
    }
    for (name, value) in all() {
        if let Some(own) = said.get_mut(name) {
            *own = value;
        }
    }
    for material in materials {
        let mut own = said.clone();
        own.extend(material.settings.drain(..));
        material.settings = own.into_iter().collect();
    }
}

fn zeros(like: &Value) -> Value {
    match like {
        Value::Ints(parts, own) => Value::Ints(*parts, vec![0; own.len()]),
        Value::Floats(parts, own) => Value::Floats(*parts, vec![0.0; own.len()]),
        Value::Uints4(own) => Value::Uints4(vec![0; own.len()]),
        Value::Matrices3(own) => Value::Matrices3(vec![0.0; own.len()]),
        Value::Matrices4(own) => Value::Matrices4(vec![0.0; own.len()]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_material_keeps_what_another_has_set() {
        let number = |name: &str, value| (name.to_owned(), Value::Floats(1, vec![value]));
        let mut own = [Material::default(), Material::default()];
        own[0].settings = vec![number("u_gloss", 0.7), number("u_gloss_factor", 0.4)];
        complete(&mut own);
        let said = |at: usize, name: &str| {
            own[at].settings.iter().find(|own| own.0 == name).map(|own| own.1.clone())
        };
        let is = |value| Some(Value::Floats(1, vec![value]));
        assert_eq!([said(0, "u_gloss"), said(0, "u_gloss_factor")], [is(0.7), is(0.4)]);
        assert_eq!([said(1, "u_gloss"), said(1, "u_gloss_factor")], [is(0.0), is(1.0)]);
    }
}
