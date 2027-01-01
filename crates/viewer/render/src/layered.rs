//! What lies in or over the surface of a material, for the scene shader: layers of ground, relief,
//! soft edges, a second set of textures, rooms behind windows and the ripples that the wind draws.
//! The twin of _bind_splat, _bind_alpha_fade, _bind_window_room, _bind_wind_ripple and the rest of GLMeshRenderer._set_material.
use anno_files::layers::{EdgeWay, Layers, RippleKind, Rooms};
use anno_files::material::Material as Read;
use anno_files::surface_rules::SurfaceRules;

use crate::scene::{Kind, Material, Value};
use crate::usual;

fn on(name: &str) -> (String, Value) {
    (name.into(), Value::Ints(1, vec![1]))
}

fn yes(name: &str, is_so: bool) -> (String, Value) {
    (name.into(), Value::Ints(1, vec![is_so.into()]))
}

fn floats(name: &str, own: &[f64]) -> (String, Value) {
    (name.into(), Value::Floats(own.len() as u8, own.iter().map(|&own| own as f32).collect()))
}

/// Bring the layers of *read* into the material *own*. *put* gives the texture of a shipped file.
/// *nothing* is one of zeros.
/// They are not in the table of materials, so the shaders of all models stay the same texts.
pub fn add(
    own: &mut Material,
    read: &Read,
    rules: &SurfaceRules,
    rooms: Option<&Rooms>,
    nothing: u32,
    mut put: impl FnMut(&str) -> Option<u32>,
) {
    let layers: &Layers = &read.layers;
    own.scroll = layers.scroll.unwrap_or(0.0);
    if own.kind == Kind::Water {
        return; // its shader has other names for these places
    }
    // Anno 117 calculates with a height map that is not there: its zeros are the lowest places.
    let is_flat = read.zeros.height && layers.needs_height();
    if is_flat {
        own.apart_textures.extend(usual::unit("u_height_fade").zip(Some(nothing)));
    }
    let mut bind = |unit: &str, name: &Option<String>| {
        let found = usual::unit(unit).zip(name.as_deref().and_then(&mut put));
        found.map(|found| own.apart_textures.push(found)).is_some()
    };
    // SEPARATE_AO_TEXTURE: a map of its own for the light that reaches the corners (InitPbr).
    let has_shade = read.occlusion.is_some() && bind("u_ao_map", &read.occlusion);
    let has_height = is_flat || (layers.needs_height() && bind("u_height_fade", &layers.height));
    let mut told = Vec::new();
    if has_shade {
        told.push(("u_has_ao".to_owned(), Value::Ints(1, vec![1])));
    }
    if let Some((relief, rules)) = layers.relief.zip(rules.relief).filter(|_| has_height) {
        told.extend([
            on("u_has_parallax"),
            floats("u_parallax_samples", &rules.samples),
            floats("u_parallax_fade", &rules.fade),
            floats("u_parallax_scale", &[relief.scale]),
            yes("u_parallax_self_shadow", relief.has_own_shadow),
            yes("u_parallax_wrap", rules.wraps),
        ]);
        if read.effect.ends_with("decal_pbr.fx") {
            let rows = read.surface.mapping.map_or([1.0, 0.0, 0.0, 1.0], |own| {
                let [a, b, c, d, ..] = own.matrix();
                [a, b, c, d]
            });
            told.push(on("u_uv_direction_on"));
            told.push(floats("u_uv_direction", &rows));
            told.push(floats("u_decal_aspect", &[relief.aspect]));
        }
    }
    if let Some(fade) = &layers.fade
        && bind("u_alpha_fade", &Some(fade.alpha.clone()))
    {
        let heights = fade.heights.filter(|_| has_height);
        let way = 1 + i32::from(heights.is_some());
        told.push(("u_has_alpha_fade".into(), Value::Ints(1, vec![way])));
        told.push(floats("u_fade_range", &heights.unwrap_or_default()));
    }
    if let Some(tiling) = layers.world_tiling {
        // A decal takes the steps of its textures from its own places (DecalShading), all others do not.
        let is_decal = read.effect.ends_with("/decal_pbr.fx");
        // A switch has to be whole: only those go out again behind the material (`Renderer::draw`).
        let ways = vec![1 + i32::from(tiling.is_diagonal), is_decal.into()];
        told.push(("u_world_tiled".into(), Value::Ints(2, ways)));
        told.push(floats("u_world_scale", &[tiling.scale]));
    }
    if let Some((edge, (half, is_diagonal))) = layers.edge.and_then(|own| Some((own, own.stands?)))
    {
        let (way, numbers) = match edge.way {
            EdgeWay::Soft { border, fade } => (1, [border, fade, 0.0]),
            EdgeWay::Border { fade, heights } => match heights.filter(|_| has_height) {
                Some([threshold, falloff]) => (3, [fade, threshold, falloff]),
                None => (2, [fade, 0.0, 0.0]),
            },
        };
        told.push(("u_edge".into(), Value::Ints(1, vec![way])));
        told.push(floats("u_edge_numbers", &numbers));
        let is_diagonal = f64::from(u8::from(is_diagonal));
        told.push(floats("u_edge_stands", &[half[0], half[1], is_diagonal]));
        // Back to the places of the square before they were turned and tiled.
        let mapping =
            read.surface.mapping.map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |own| own.matrix());
        let [a, b, c, d, u, v] = mapping;
        let whole = a * d - b * c;
        told.push(floats("u_edge_rows", &[d / whole, -b / whole, -c / whole, a / whole]));
        told.push(floats("u_edge_shift", &[u, v]));
    }
    if let Some(second) = &layers.second
        && bind("u_second_diffuse", &second.diffuse)
    {
        told.push(on("u_material_blend"));
        told.push(floats("u_material_blend_modifier", &[second.modifier]));
        told.push(yes("u_material_blend_height", has_height));
        told.push(yes("u_material_blend_normal", bind("u_second_normal", &second.normal)));
    }
    if let Some((room, rooms)) = layers.room.zip(rooms)
        && bind("u_window_mask", &read.night_glow)
        && bind("u_window_wall", &Some(rooms.wall.clone()))
    {
        let [x, y] = room.offset;
        told.push(on("u_window_room"));
        told.push(floats("u_window_placing", &[room.distance, room.scale, x, y]));
        let numbers = [rooms.mip, rooms.boost, rooms.darkest, rooms.top_down];
        told.push(floats("u_window_numbers", &numbers));
    }
    let mut has_splat = false;
    if let Some(splat) = &layers.splat
        && bind("u_splat_map", &Some(splat.map.clone()))
    {
        let units = [
            ["u_splat_r", "u_splat_n_r"],
            ["u_splat_g", "u_splat_n_g"],
            ["u_splat_b", "u_splat_n_b"],
            ["u_splat_a", "u_splat_n_a"],
        ];
        let (mut there, mut bumps, mut tiling) = ([0.0; 4], [0.0; 4], [1.0; 4]);
        for (at, (layer, [colors, normals])) in splat.layers.iter().zip(units).enumerate() {
            let Some(layer) = layer else { continue };
            if bind(colors, &Some(layer.diffuse.clone())) {
                there[at] = 1.0;
                tiling[at] = layer.tiling;
                bumps[at] = f64::from(u8::from(bind(normals, &layer.normal)));
            }
        }
        has_splat = true;
        told.extend([
            on("u_has_splat"),
            floats("u_splat_enabled", &there),
            floats("u_splat_normal_enabled", &bumps),
            floats("u_splat_tiling", &tiling),
            yes("u_splat_world", splat.is_tiled_in_world),
            yes("u_splat_mix", splat.mixes_albedo),
            yes("u_splat_mix_normal", splat.mixes_normal),
        ]);
    }
    if let Some(ripples) = &layers.ripples {
        // Cloth that names no picture samples zeros, in both games (app/null_texture_117.py and
        // null_texture_1800.py have the addresses).
        let is_cloth = matches!(ripples.kind, RippleKind::Cloth { .. });
        let without = ((is_cloth && ripples.texture.is_none()) || read.zeros.ripples)
            .then(|| own.apart_textures.extend(usual::unit("u_wind_ripple").zip(Some(nothing))));
        if without.is_some() || bind_ripples(own, ripples.texture.as_deref().and_then(&mut put)) {
            told.push(floats("u_ripple_tiling", &[ripples.tiling]));
            told.push(floats("u_ripple_speed", &[ripples.speed]));
            told.push(floats("u_ripple_normal_intensity", &[ripples.normal_intensity]));
            let (kind, by_color) = match ripples.kind {
                RippleKind::Cloth { scroll } => {
                    told.push(floats("u_ripple_scroll", &scroll));
                    (2, false)
                }
                RippleKind::Model { mesh_intensity, by_color } => {
                    told.push(floats("u_ripple_mesh_intensity", &[mesh_intensity]));
                    (1, by_color)
                }
            };
            told.push(("u_ripple_on".into(), Value::Ints(1, vec![kind])));
            told.push(yes("u_ripple_vertex_color", by_color));
        }
    }
    own.has_splat = has_splat;
    own.apart.extend(told);
}

fn bind_ripples(own: &mut Material, texture: Option<u32>) -> bool {
    let found = usual::unit("u_wind_ripple").zip(texture);
    own.apart_textures.extend(found);
    found.is_some()
}

/// Whether the shader asks for the colours of the corners: the first is the mask of leaves, the
/// fourth how much of the second textures is there and how dark a corner of a plant is.
pub fn asks_for_colors(own: &Read) -> bool {
    let surface = &own.surface;
    own.layers.second.is_some() || surface.plant_shade.is_some() || surface.has_camera_alpha
}
