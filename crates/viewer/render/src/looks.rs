//! From what a .cfg says of a material to what the scene shader is told: the first part of
//! GLMeshRenderer._set_material and of app/glb_materials.py.
//!
//! Not drawn yet, though anno_files reads them: the separate ambient maps (they lie on second
//! texture places, which the corners do not have yet) and dye (its colours are a matter of the
//! object). What lies in or over a surface is in layered.rs. The places on the textures are not
//! changed here: who makes the corners does that with `Mapping::matrix`.
//!
//! OPEN: gl_viewer leaves a normal map out that is black all over; that is not looked at here.
use std::collections::{BTreeSet, HashMap};

use anno_files::contact_shadow_117;
use anno_files::gbuffer_117::Way;
use anno_files::ground::Stone;
use anno_files::layers::{Rooms, Water};
use anno_files::material::{Alpha as Shown, Dye, Material as Read, Thin};
use anno_files::occlusion::Rule;
use anno_files::shaders::Shaders;
use anno_files::shadow::ShadowRules;
use anno_files::stone_text::{FROST, STONE};
use anno_files::surface::Surface;
use anno_files::surface_rules::SurfaceRules;
use anno_files::torn_cloth;
use anno_files::water::Waters;

use crate::gl::Gl;
use crate::scene::{Alpha, Caster, Corner, Kind, Material, Settings, THIN, Value};
use crate::skin;
use crate::textures::{Textures, ends_at_edge};
use crate::usual;
use crate::versions::GLOW_IN_NORMAL;
use crate::{films, layered, planet};

/// Whether it is seen at all: a cutting one only makes a hole in the ground or the water.
pub fn is_seen(own: &Read) -> bool {
    own.alpha != Shown::Cut
}

/// Whether it lies on something else and is mixed with that by its alpha.
pub fn is_decal(own: &Read) -> bool {
    kind(effect(own)) == Kind::Decal
}

fn effect(own: &Read) -> &str {
    own.effect.rsplit('/').next().unwrap_or("")
}

/// Which shader draws it.
pub fn kind_of(own: &Read) -> Kind {
    kind(effect(own))
}

fn kind(effect: &str) -> Kind {
    match effect {
        "model_water.fx" => Kind::Water,
        "model_glass.fx" => Kind::Glass,
        "decal_pbr.fx"
        | "decal_terrain.fx"
        | "model_decal.fx"
        | "model_street.fx"
        | "model_ocean_decal.fx" => Kind::Decal,
        _ => Kind::Model,
    }
}

/// *diffuse*: the texture on the card of `own.diffuse`; *white*: one for what has none.
/// *plain*: `SurfaceRules::plain`.
fn material(own: &Read, diffuse: Option<u32>, white: u32, plain: Option<f64>) -> Material {
    let effect = effect(own);
    let kind = kind(effect);
    let (alpha, limit) = match own.alpha {
        Shown::Mask(limit) => (Alpha::Mask, Some(limit as f32)),
        Shown::Blend => (Alpha::Blend, None),
        Shown::Opaque | Shown::Cut => (Alpha::Opaque, None),
    };
    let share = plain.filter(|_| own.is_plain).unwrap_or(1.0);
    let [red, green, blue] = match kind {
        Kind::Water => own.color, // what the depth fades into, not a share of a texture
        _ if effect == "decal_terrain.fx" => own.color.map(|part| part.min(1.0)),
        _ => own.color.map(|part| part * share),
    };
    let opacity = match kind {
        // Glass takes the alpha of its texture alone: without one it is clear.
        Kind::Glass => f64::from(u8::from(diffuse.is_some())),
        _ => own.opacity,
    };
    let factor = [red, green, blue, opacity].map(|part| part as f32).to_vec();
    let mode = match alpha {
        Alpha::Opaque => 0,
        Alpha::Mask => 1,
        Alpha::Blend => 2,
    };
    let number = match kind {
        Kind::Model => 0,
        Kind::Water => 1,
        Kind::Glass => 2,
        Kind::Decal => 3,
    };
    let mut settings = vec![
        ("u_factor".to_owned(), Value::Floats(4, factor)),
        ("u_mode".to_owned(), Value::Ints(1, vec![mode])),
        ("u_kind".to_owned(), Value::Ints(1, vec![number])),
    ];
    let thin = match own.thin {
        Thin::Whole => None,
        Thin::Mixed(less) => Some(vec![less as f32, 0.0]),
        Thin::Holes(less) => Some(vec![0.0, less as f32]),
    };
    settings.extend(thin.map(|own| (THIN.to_owned(), Value::Floats(2, own))));
    let caster = Caster::default();
    let usual = limit.unwrap_or(caster.depth_limit);
    let [sun, lamp] = own.casts.limits.map(|own| own as f32);
    let front_only = own.fronts.in_shadow == Some(true);
    let mut caster = Caster {
        casts: own.casts.sun,
        casts_lamps: own.casts.lamps,
        limit: sun,
        lamp_limit: lamp,
        depth_limit: usual,
        front_only,
        ..caster
    };
    let mut limit = limit;
    // Props of Anno 1800 have rules of their own (app/prop_alpha_1800.py).
    if let Some(rules) = &own.alpha_tests {
        let [smooth, hard] = [true, false].map(|is_smooth| rules.tests(usual.into(), is_smooth));
        let floats = |own: &[f64]| {
            Value::Floats(own.len() as u8, own.iter().map(|&own| own as f32).collect())
        };
        caster.casts &= smooth.casts;
        let shadow = limit.map_or(0.0, |_| smooth.shadow as f32);
        (caster.limit, caster.depth_limit) = (shadow, smooth.single as f32);
        limit = limit.map(|_| smooth.limit as f32);
        if let Some(edge) = smooth.edge {
            settings.push(("u_edge_alpha".to_owned(), floats(&edge)));
        }
        if let Some([own, gain]) = smooth.soft {
            let all = [own, gain, smooth.single, hard.limit];
            settings.push(("u_soft_alpha".to_owned(), floats(&all)));
        }
    }
    if let Some(limit) = limit.map(|limit| own.laid_limit.map_or(limit, |own| own as f32)) {
        settings.push(("u_alpha_cutoff".to_owned(), Value::Floats(1, vec![limit])));
    }
    let is_empty = own.layers.water.as_ref().is_some_and(|own| !own.has_diffuse);
    let texture = diffuse.filter(|_| !is_empty);
    Material {
        kind,
        alpha,
        hides_back_faces: own.fronts.in_picture == Some(true),
        turn: own.turn,
        settings,
        caster,
        textures: vec![(usual::unit("u_tex").unwrap_or(0), texture.unwrap_or(white))],
        ..Material::default()
    }
}

/// How far grazing faces of the material *own* are pushed along the light when they cast a shadow
/// (Caster::push): the share that their effect takes.
pub fn push(own: &Read, rules: &ShadowRules) -> f32 {
    (own.shadow_push.unwrap_or(0.0) * rules.slope_scale) as f32
}

/// How the material *own* takes part in the shade in corners, by the *rule* of its game.
pub fn corner(own: &Read, rule: &Rule, shaders: &Shaders) -> Corner {
    let found = rule.corner(own, shaders);
    Corner {
        fills: found.way == Some(Way::Fills),
        blends: found.way == Some(Way::Blends),
        takes: found.takes,
        takes_contact: contact_shadow_117::takes(own, shaders),
        is_ground: own.origin.is_ground,
        limit: found.limit.map(|own| own as f32),
    }
}

/// How both games read their other two maps: the alpha of the normal map is the gloss
/// (model_common.fxh), the red of the metal map the metal and its alpha the light that reaches
/// the corners, at full strength (functions_pbr.fxh, InitPbr).
fn add_maps(own: &mut Material, normal: Option<u32>, metal: Option<u32>) {
    let on = |name: &str| (name.to_owned(), Value::Ints(1, vec![1]));
    let whole = |name: &str| (name.to_owned(), Value::Floats(1, vec![1.0]));
    if normal.is_some() {
        own.settings.extend([on("u_has_normal"), on("u_normal_alpha_gloss")]);
    }
    if metal.is_some() {
        own.settings.extend([on("u_has_mr"), whole("u_metallic"), whole("u_ao_strength")]);
    }
    for (name, texture) in [("u_normal_map", normal), ("u_mr_map", metal)] {
        own.textures.extend(usual::unit(name).zip(texture));
    }
}

/// Gloss, glow, shade of plants and glass. What was not found stays as `usual` has it.
fn add_surface(own: &mut Material, surface: &Surface, has_normal: bool, has_night: bool) {
    let floats = |values: &[f64]| {
        Value::Floats(values.len() as u8, values.iter().map(|&own| own as f32).collect())
    };
    let whole = |value: i32| Value::Ints(1, vec![value]);
    // Without highlights there is no light from the sun on it: CLOSE, a gloss of 0 leaves a rest.
    let gloss = if surface.has_highlights { surface.gloss_factor } else { Some(0.0) };
    let shade = surface.plant_shade.and_then(|own| Some((own.intensity?, own.on_albedo?)));
    // The glow by day is in the blue of the normal map.
    let by_day = has_normal && !surface.dimmed;
    let glow = surface.emissive.filter(|_| by_day);
    let shines = surface.emissive.filter(|_| by_day || has_night);
    let mut say = |name: &str, value: Value| own.settings.push((name.to_owned(), value));
    say("u_gloss", floats(&[surface.bare_gloss]));
    say("u_shine", whole(surface.is_smoothed.into()));
    say("u_normal_flip", whole(if surface.turns_back { 2 } else { 1 }));
    say("u_env_reflection", whole(surface.reflects.into()));
    say("u_cam_dep_alpha", whole(surface.has_camera_alpha.into()));
    say("u_has_dirt", whole(surface.takes_dirt.into()));
    for (name, value) in [
        ("u_gloss_factor", gloss),
        ("u_zero_gloss_fade", surface.zero_gloss_fade),
        ("u_color_detail", surface.detail),
        ("u_glass_reflectivity", surface.glass_reflectivity),
    ] {
        if let Some(value) = value {
            say(name, floats(&[value]));
        }
    }
    if let Some(metal) = surface.plain_metal {
        say("u_metallic", floats(&[metal]));
    }
    let plain_glow = surface.plain_glow.filter(|&own| own > 0.0);
    if let Some(glow) = plain_glow {
        say("u_plain_glow", floats(&[glow]));
        say("u_emissive", floats(&[1.0; 3]));
    }
    if let Some((intensity, on_albedo)) = shade {
        say("u_plant_vertex_ao", whole(1));
        say("u_plant_ao_intensity", floats(&[intensity]));
        say("u_plant_ao_on_albedo", floats(&[on_albedo]));
    }
    if glow.is_some() {
        say("u_has_glow", whole(1));
        say(GLOW_IN_NORMAL, whole(1));
    }
    if let Some(color) = shines.filter(|_| plain_glow.is_none()) {
        say("u_emissive", floats(&color));
    }
    if let Some(mapping) = surface.mapping {
        say("u_uv_normal", floats(&mapping.normals()));
    }
}

/// The settings of model_water.fx, all of them each time: they stand in no table.
/// *gloss*: cGlossinessFactor. *there*: whether the diffuse texture is.
fn water(own: &Water, all: &Waters, gloss: Option<f64>, there: bool) -> Settings {
    let one = |name: &str, value: Option<f64>| {
        (name.to_owned(), Value::Floats(1, vec![value.unwrap_or(0.0) as f32]))
    };
    let many = |name: &str, values: &[f64]| {
        let values = values.iter().map(|&own| own as f32).collect::<Vec<_>>();
        (name.to_owned(), Value::Floats(values.len() as u8, values))
    };
    let on = |name: &str, is_on: bool| (name.to_owned(), Value::Ints(1, vec![is_on.into()]));
    let film = own.film.map_or([0.0; 6], |own| {
        [own.columns, own.rows, own.frames, own.frame_duration, own.tiling[0], own.tiling[1]]
    });
    // Without waves there is still the normal texture of the material.
    let waves = own.small_waves.filter(|_| all.moves && all.wave_height.is_some());
    vec![
        on("u_water_117", all.is_117),
        on("u_water_small_waves", waves.is_some()),
        on("u_water_diffuse", there && own.has_diffuse),
        on("u_water_alpha_is_water", !own.is_solid_by_alpha),
        many("u_water_flipbook", &film[..4]),
        many("u_water_flipbook_tiling", &film[4..]),
        one("u_water_opaque_alpha", own.solid_alpha),
        one("u_water_distortion", own.distortion),
        one("u_water_tex_scale", own.tex_scale),
        one("u_water_flow_speed", own.flow_speed),
        one("u_water_normal_intensity", own.flow_normal_intensity),
        one("u_water_depth_amount", own.depth),
        one("u_water_depth_fade", own.depth_fade),
        one("u_water_reflectivity", all.reflectivity.or(own.base_reflectivity)),
        one("u_water_foam", own.foam),
        one("u_water_gloss_factor", gloss),
        one("u_water_absorption", own.absorption),
        one("u_water_scattering", own.scattering),
        one("u_water_wave_height", all.wave_height),
        one("u_water_small_scale", waves),
    ]
}

/// What all materials of a game share.
#[derive(Clone, Copy)]
pub struct Shared<'a> {
    pub waters: &'a Waters,
    pub rules: &'a SurfaceRules,
    pub rooms: Option<&'a Rooms>,
    /// The renderer has the shader of rocks (`Renderer::stone_text`).
    pub has_stone: bool,
}

/// Whether the game reads the picture in that *unit* without sharpness. A rock has other pictures in some of them.
/// The heights are read so where they only fade a surface, not where they are its relief.
fn is_plain(plainly: &BTreeSet<&str>, unit: u32, is_stone: bool, has_relief: bool) -> bool {
    let is_there = |name: &&&str| usual::unit(name) == Some(unit);
    let of_stone = |name: &&str| name.starts_with("u_stone_");
    let is_rock = is_stone && (8..=11).contains(&unit);
    let own = plainly.iter().filter(|name| of_stone(name) == is_rock).find(is_there);
    own.is_some_and(|name| !has_relief || *name != "u_height_fade")
}

/// Makes the materials of a model: a texture that several of them name is on the card once.
pub struct Looks {
    pub textures: Textures,
    white: u32,
    /// Zeros, of alpha too.
    nothing: u32,
    there: HashMap<String, Option<u32>>,
    /// Whether a picture is read sharply where surfaces are seen from the side: one that any material reads so is.
    sharp: HashMap<u32, bool>,
    /// Files that are not on the card, because they could not be read or are in no known form.
    pub left_out: Vec<String>,
    /// The colour of an owner; None: NOT FOUND, nothing is dyed with it.
    pub owner: Option<[f64; 3]>,
}

impl Looks {
    /// *sharpness*: as for `Textures::new`. None: the card has no room.
    pub fn new(gl: &Gl, sharpness: Option<f32>) -> Option<Self> {
        let mut textures = Textures::new(gl, sharpness);
        // For what has no texture: a sampler without a picture gives black.
        let white = textures.picture(gl, 1, 1, &[255; 4])?;
        let nothing = textures.picture(gl, 1, 1, &[0; 4])?;
        Some(Self {
            textures,
            white,
            nothing,
            there: HashMap::new(),
            sharp: HashMap::new(),
            left_out: Vec::new(),
            owner: None,
        })
    }

    /// The material *own*, with all its maps; *read* gives the
    /// bytes of a shipped file and is asked once for each; None: it cannot.
    pub fn material<B: AsRef<[u8]>>(
        &mut self,
        gl: &Gl,
        own: &Read,
        shared: &Shared,
        mut read: impl FnMut(&str) -> Option<B>,
    ) -> Material {
        let waters = shared.waters;
        let ends = shared.rules.paving_ends && effect(own) == "decal_terrain.fx";
        let [color, normal, metal] =
            [&own.diffuse, &own.normal, &own.metallic].map(|name| match name {
                Some(name) if ends => self.paving(gl, name, &mut read),
                Some(name) => self.texture(gl, name, &mut read),
                None => None,
            });
        let without = if own.zeros.diffuse { self.nothing } else { self.white };
        let [normal, metal] = [(normal, own.zeros.normal), (metal, own.zeros.metallic)]
            .map(|(there, is_zeros)| there.or(is_zeros.then_some(self.nothing)));
        let mut found = material(own, color, without, shared.rules.plain);
        found.mixed_depth = shared.rules.mixed_depth.contains(effect(own));
        if let Some(rule) = shared.rules.torn_cloth.filter(|_| effect(own) == torn_cloth::EFFECT) {
            let rule = rule.map(|own| own as f32).to_vec();
            found.settings.push(("u_cloth_tears".to_owned(), Value::Floats(4, rule)));
            // A limit of 0 (flag_queen_square.cfg) tests nothing, but the damage takes it away too.
            if own.alpha == Shown::Opaque {
                found.settings.push(("u_alpha_cutoff".to_owned(), Value::Floats(1, vec![0.0])));
            }
        }
        if let Some((sheen, [r, g, b, intensity])) = shared.rules.sheen.zip(own.rim) {
            let color = [r, g, b, intensity * sheen.share].map(|own| own as f32).to_vec();
            found.settings.push(("u_cloth_rim".to_owned(), Value::Floats(4, color)));
            let rule = vec![sheen.power as f32, f32::from(u8::from(sheen.spares_metal))];
            found.settings.push(("u_cloth_sheen".to_owned(), Value::Floats(2, rule)));
        }
        if let Some((skin, rules)) = own.skin.zip(shared.rules.skin.as_ref()) {
            let four = |own: [f64; 4]| Value::Floats(4, own.map(|own| own as f32).to_vec());
            found.apart.extend([
                (skin::IS_SKIN.to_owned(), Value::Ints(1, vec![1])),
                ("u_skin_through".to_owned(), four(skin.through)),
                ("u_skin_blur".to_owned(), four(skin.blur)),
                ("u_skin_rule".to_owned(), four(rules.through)),
            ]);
        }
        if let Some(hair) = own.hair {
            let [first, second] = hair.gloss;
            let numbers = [hair.stretch, first, second, hair.mix].map(|own| own as f32).to_vec();
            found.apart.extend([
                ("u_has_hair".to_owned(), Value::Ints(1, vec![1])),
                ("u_hair".to_owned(), Value::Floats(4, numbers)),
                ("u_hair_distance".to_owned(), Value::Floats(1, vec![hair.distance as f32])),
            ]);
        }
        let thins = shared.rules.cloth_thins && effect(own) == torn_cloth::EFFECT;
        if own.leaves_holes || thins {
            let kind = if thins { 2 } else { 1 };
            found.settings.push(("u_has_holes".to_owned(), Value::Ints(1, vec![kind])));
        }
        let pull = shared.rules.pulls.filter(|_| found.kind == Kind::Decal);
        if let Some(pull) = pull.and_then(|pulls| pulls.of(own.turn, &own.effect, own.is_high)) {
            let [least, most] = [pull.least_down, pull.most].map(|own| own.unwrap_or(0.0));
            found.nearer = [pull.metres, least, most].map(|own| own as f32);
        }
        if let Some(own) = own.sky_box {
            let own = own.map(|own| own as f32).to_vec();
            found.settings.push(("u_sky_box".to_owned(), Value::Floats(4, own)));
        }
        if let Some(metres) = own.own_pull {
            found.nearer = [metres as f32, 0.0, 0.0];
        }
        if own.leaves_below != [false; 2] {
            let own = own.leaves_below.map(|own| f32::from(u8::from(own))).to_vec();
            found.settings.push(("u_leaves_below".to_owned(), Value::Floats(2, own)));
        }
        if let Some(rule) = shared.rules.sun_spot.filter(|_| own.has_sun_spot) {
            let rule = rule.map(|own| own as f32).to_vec();
            found.settings.push(("u_sun_spot".to_owned(), Value::Floats(2, rule)));
        }
        add_maps(&mut found, normal, metal);
        // It stands in the unit of the normal map: its effect has none.
        if let Some(name) = own.gloss.as_ref().filter(|_| normal.is_none()) {
            let gloss = if ends {
                self.paving(gl, name, &mut read)
            } else {
                self.texture(gl, name, &mut read)
            };
            if gloss.is_some() {
                found.settings.push(("u_gloss_in_red".to_owned(), Value::Ints(1, vec![1])));
                found.textures.extend(usual::unit("u_normal_map").zip(gloss));
            }
        }
        self.dye(gl, &mut found, own, &mut read);
        let is_dyed = found.settings.iter().any(|(name, _)| name == "u_has_dye");
        if let Some(sheen) = own.sheen.filter(|_| !matches!(found.kind, Kind::Water | Kind::Glass))
        {
            // The shader knows the colour of the object only where something is dyed.
            let shade = own.shade.filter(|_| !is_dyed && !sheen.comes_last).unwrap_or([1.0; 3]);
            let [r, g, b] = std::array::from_fn(|at| sheen.color[at] * shade[at]);
            let color = [r, g, b, sheen.share].map(|own| own as f32).to_vec();
            found.settings.push(("u_sheen".to_owned(), Value::Floats(4, color)));
            let rule = vec![sheen.power as f32, if sheen.comes_last { 2.0 } else { 1.0 }];
            found.settings.push(("u_sheen_use".to_owned(), Value::Floats(2, rule)));
        }
        if let Some(shade) = own.shade.filter(|_| !is_dyed && found.kind != Kind::Water) {
            for (name, value) in &mut found.settings {
                if let Value::Floats(_, factor) = value
                    && name == "u_factor"
                {
                    factor.iter_mut().zip(shade).for_each(|(own, share)| *own *= share as f32);
                }
            }
        }
        let night = own.night_glow.as_ref().filter(|_| own.night_group.is_some());
        let night = night.and_then(|name| self.texture(gl, name, &mut read));
        if let (Some(night), Some(group)) = (night, own.night_group) {
            found.textures.extend(usual::unit("u_night_glow_map").zip(Some(night)));
            let group = i32::from(group);
            for (name, value) in [("u_has_night_glow", 1), ("u_night_glow_channel", group)] {
                found.settings.push((name.into(), Value::Ints(1, vec![value])));
            }
        }
        add_surface(&mut found, &own.surface, normal.is_some(), night.is_some());
        if let Some(stone) = own.stone.as_ref().filter(|_| shared.has_stone) {
            self.wear(&mut found, stone, |own, name| own.texture(gl, name, &mut read));
        }
        let nothing = self.nothing;
        let put = |name: &str| self.texture(gl, name, &mut read);
        layered::add(&mut found, own, shared.rules, shared.rooms, nothing, put);
        if let Some(cycle) = &own.layers.cycle {
            films::add(&mut found, cycle, |name| self.texture(gl, name, &mut read));
        }
        if let Some(sea) = &own.layers.planet {
            let has = [color.is_some(), normal.is_some()];
            planet::add(&mut found, sea, has, |name| self.texture(gl, name, &mut read));
        }
        if let Some(sheet) = &own.layers.clouds {
            planet::add_clouds(&mut found, sheet, |name| self.texture(gl, name, &mut read));
        }
        if let Some(row) =
            own.burnt.filter(|_| found.kind == Kind::Model && !found.has_splat && !found.stone)
        {
            found.is_burnt = true;
            found.settings.push(("u_burnt".to_owned(), Value::Ints(1, vec![row as i32])));
        }
        if let Some(wet) = own.layers.water.as_ref().filter(|_| found.kind == Kind::Water) {
            found.apart = water(wet, waters, own.surface.gloss_factor, color.is_some());
            let [detail, bumps] =
                wet.detail.as_ref().map_or([None, None], |own| own.each_ref().map(Option::as_ref));
            // The shader calls the details by the names of what no water has.
            for (on, unit, names) in [
                ("u_water_flow", ["u_water_flow_map", ""], [wet.flow.as_ref(), None]),
                ("u_water_foam_map", ["u_water_foam_tex", ""], [waters.foam.as_ref(), None]),
                ("u_water_noise_map", ["u_water_noise_tex", ""], [waters.noise.as_ref(), None]),
                ("u_water_detail", ["u_second_normal", "u_window_wall"], [detail, bumps]),
            ] {
                let wanted = unit.iter().filter(|own| !own.is_empty()).count();
                let there: Vec<(u32, u32)> = unit
                    .iter()
                    .zip(names)
                    .filter_map(|(unit, name)| {
                        let texture = match name {
                            Some(name) => self.texture(gl, name, &mut read),
                            None if on == "u_water_flow" && own.zeros.flow => Some(self.nothing),
                            None => None,
                        };
                        Some((usual::unit(unit)?, texture?))
                    })
                    .collect();
                let is_there = i32::from(there.len() == wanted);
                found.apart.push((on.to_owned(), Value::Ints(1, vec![is_there])));
                found.apart_textures.extend(there);
            }
        }
        if !ends && found.kind != Kind::Water {
            let has_relief = own.layers.relief.is_some();
            let plainly = |unit| is_plain(&shared.rules.plainly, unit, found.stone, has_relief);
            for &(unit, texture) in found.textures.iter().chain(&found.apart_textures) {
                self.sharpens(gl, texture, !plainly(unit));
            }
        }
        found
    }

    /// One picture of a material that reads it so.
    fn sharpens(&mut self, gl: &Gl, texture: u32, is_sharp: bool) {
        let before = self.sharp.get(&texture).copied();
        let now = is_sharp || before == Some(true);
        // They come to the card sharp.
        if before.unwrap_or(true) != now {
            self.textures.sharpens(gl, texture, now);
        }
        self.sharp.insert(texture, now);
    }

    /// Let *found* take the colour of its owner or, in Anno 117, those of its clothing
    /// (model_common.fxh, MULTI_DYE_ENABLED). Without its mask or its colour it stays as it is.
    fn dye<B: AsRef<[u8]>>(
        &mut self,
        gl: &Gl,
        found: &mut Material,
        own: &Read,
        read: &mut impl FnMut(&str) -> Option<B>,
    ) {
        if !matches!(found.kind, Kind::Model | Kind::Decal) {
            return;
        }
        let (kind, channels, mask, colors) = match &own.dye {
            Dye::None => return,
            Dye::Owner { mask } => {
                let Some(owner) = self.owner else { return };
                (1, 1, mask, [owner.map(|own| own as f32), [1.0; 3]])
            }
            Dye::Palette { mask, parts, .. } => {
                let Some(worn) = &own.worn else { return };
                (2, i32::from(*parts), mask, worn.of(0))
            }
        };
        let mask = match mask {
            // Only the logo takes the colour.
            None if own.logo.is_some() => Some(self.nothing),
            mask => mask.as_ref().and_then(|name| self.texture(gl, name, read)),
        };
        let Some(mask) = usual::unit("u_dye_map").zip(mask) else { return };
        found.textures.push(mask);
        if let Some(logo) = &own.logo
            && let Some(picture) = self.texture(gl, &logo.picture, read)
        {
            found.textures.extend(usual::unit("u_logo_map").zip(Some(picture)));
            let kind = if logo.is_inverted { 2 } else { 1 };
            found.settings.push(("u_logo".into(), Value::Ints(1, vec![kind])));
        }
        for (name, value) in [("u_has_dye", kind), ("u_dye_channels", channels)] {
            found.settings.push((name.into(), Value::Ints(1, vec![value])));
        }
        let shade = own.shade.map_or([1.0; 3], |own| own.map(|own| own as f32));
        found.settings.push(("u_shade".into(), Value::Floats(3, shade.to_vec())));
        for (name, color) in ["u_dye", "u_dye2"].into_iter().zip(colors) {
            found.settings.push((name.into(), Value::Floats(3, color.to_vec())));
        }
    }

    /// Lay the *stone* of the landscape on a rock. Without one of its textures it keeps its own.
    fn wear(
        &mut self,
        own: &mut Material,
        stone: &Stone,
        mut put: impl FnMut(&mut Self, &str) -> Option<u32>,
    ) {
        let (rock, frost) = (stone.rock.as_ref(), stone.frost.as_ref());
        let names = [
            ("u_stone_diffuse", rock.map(|own| &own.1)),
            ("u_stone_normal", rock.map(|own| &own.2)),
            ("u_stone_spec", frost.map(|own| &own.gloss)),
            ("u_stone_ice", frost.map(|own| &own.ice)),
        ];
        let mut found = Vec::new();
        for (unit, name) in names {
            let Some(name) = name else { continue };
            let Some(own) = usual::unit(unit).zip(put(self, name)) else { return };
            found.push(own);
        }
        let variant = rock.map_or(0, |_| STONE) | frost.map_or(0, |_| FROST);
        let [tiling, distortion, depth] =
            frost.map_or([0.0; 3], |own| [own.tiling, own.distortion, own.depth]);
        let numbers = [rock.map_or(0.0, |own| own.0), tiling, distortion, depth];
        let numbers = numbers.map(|own| own as f32).to_vec();
        own.stone = true;
        own.apart.extend([
            ("u_stone".to_owned(), Value::Ints(1, vec![variant])),
            ("u_stone_numbers".to_owned(), Value::Floats(4, numbers)),
            // The root of a package turns x around.
            ("u_stone_side".to_owned(), Value::Floats(1, vec![-1.0])),
        ]);
        own.apart_textures.extend(found);
    }

    /// The same picture that stops at its edge: on the card a second time if others repeat it.
    fn paving<B: AsRef<[u8]>>(
        &mut self,
        gl: &Gl,
        name: &str,
        read: &mut impl FnMut(&str) -> Option<B>,
    ) -> Option<u32> {
        let key = format!("{name} to its edge");
        if let Some(&found) = self.there.get(&key) {
            return found;
        }
        let found = read(name).and_then(|bytes| self.textures.shipped(gl, bytes.as_ref()));
        match found {
            Some(texture) => ends_at_edge(gl, texture),
            None => self.left_out.push(name.to_owned()),
        }
        self.there.insert(key, found);
        found
    }

    fn texture<B: AsRef<[u8]>>(
        &mut self,
        gl: &Gl,
        name: &str,
        read: &mut impl FnMut(&str) -> Option<B>,
    ) -> Option<u32> {
        if let Some(&found) = self.there.get(name) {
            return found;
        }
        let found = read(name).and_then(|bytes| self.textures.shipped(gl, bytes.as_ref()));
        if found.is_none() {
            self.left_out.push(name.to_owned());
        }
        self.there.insert(name.to_owned(), found);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anno_files::sides::Fronts;
    use anno_files::surface::PlantShade;

    #[test]
    fn some_pictures_are_read_without_sharpness() {
        let all = BTreeSet::from(["u_mr_map", "u_stone_ice", "u_height_fade", "u_splat_a"]);
        let is = |name, stone, relief| is_plain(&all, usual::unit(name).unwrap(), stone, relief);
        assert!(is("u_mr_map", false, false) && is("u_mr_map", true, true));
        assert!(!is("u_tex", false, false) && !is("u_splat_g", false, false));
        // The ice of a rock lies in the place of another picture.
        assert!(is("u_stone_ice", true, false) && !is("u_stone_ice", false, false));
        // Heights that make a relief are read sharply.
        assert!(is("u_height_fade", false, false) && !is("u_height_fade", false, true));
    }

    /// With a grey of half as bright, where the texture is turned off.
    fn material(own: &Read, diffuse: Option<u32>, white: u32) -> Material {
        super::material(own, diffuse, white, Some(0.5))
    }

    /// Else a model with it has shaders of its own, which the driver has to build first.
    #[test]
    fn the_table_knows_all_that_a_material_says() {
        let mut none = [Material::default()];
        usual::complete(&mut none);
        let surface = Surface {
            emissive: Some([1.0; 3]),
            gloss_factor: Some(1.0),
            zero_gloss_fade: Some(1.0),
            glass_reflectivity: Some(1.0),
            plant_shade: Some(PlantShade { intensity: Some(1.0), on_albedo: Some(1.0) }),
            has_highlights: true,
            ..Surface::default()
        };
        let mut own = [material(&Read { alpha: Shown::Mask(0.5), ..read("") }, None, 1)];
        add_maps(&mut own[0], Some(2), Some(3));
        add_surface(&mut own[0], &surface, true, true);
        usual::complete(&mut own);
        let names = |own: &[Material]| -> Vec<String> {
            own[0].settings.iter().map(|own| own.0.clone()).collect()
        };
        assert_eq!(names(&own), names(&none));
        assert!(own[0].textures.iter().all(|own| usual::pictures().any(|unit| unit == own.0)));
    }

    #[test]
    fn water_says_all_and_shows_no_waves_that_are_not_there() {
        let mut waters = Waters { wave_height: Some(64.0), ..Waters::default() };
        let own =
            Water { small_waves: Some(0.2), base_reflectivity: Some(0.1), ..Water::default() };
        let one = |waters: &Waters, name: &str| {
            let found = water(&own, waters, None, false);
            found.into_iter().find(|own| own.0 == name).map(|own| own.1)
        };
        assert_eq!(one(&waters, "u_water_small_waves"), Some(Value::Ints(1, vec![0])));
        assert_eq!(one(&waters, "u_water_reflectivity"), Some(Value::Floats(1, vec![0.1])));
        waters.moves = true;
        assert_eq!(one(&waters, "u_water_small_waves"), Some(Value::Ints(1, vec![1])));
        assert_eq!(one(&waters, "u_water_small_scale"), Some(Value::Floats(1, vec![0.2])));
        let count = water(&Water::default(), &waters, None, false).len();
        assert_eq!(count, water(&own, &waters, None, false).len());
    }

    fn read(effect: &str) -> Read {
        Read {
            effect: format!("data/shaders/fx/{effect}"),
            color: [0.5, 1.0, 2.0],
            opacity: 1.0,
            ..Read::default()
        }
    }

    fn factor(own: &Material) -> &[f32] {
        match &own.settings[0].1 {
            Value::Floats(4, own) => own,
            other => panic!("{other:?}"),
        }
    }

    fn said(own: &Material, name: &str) -> i32 {
        match own.settings.iter().find(|one| one.0 == name) {
            Some((_, Value::Ints(1, own))) => own[0],
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_wall_hides_its_back() {
        let fronts = Fronts { in_picture: Some(true), in_shadow: Some(true) };
        let own = material(&Read { fronts, ..read("model_pbr.fx") }, Some(7), 1);
        assert!(own.hides_back_faces && !own.blends());
        assert_eq!(factor(&own), [0.5, 1.0, 2.0, 1.0]);
        assert_eq!(own.textures, [(0, 7)]);
        // Of what does not say which sides it draws nothing is hidden.
        let of = |fronts| material(&Read { fronts, ..read("model_pbr.fx") }, None, 1);
        assert!(!of(Fronts::default()).hides_back_faces);
        let own = of(Fronts { in_picture: Some(false), in_shadow: Some(true) });
        assert!(!own.hides_back_faces && own.caster.front_only);
    }

    #[test]
    fn a_plain_one_counts_half_and_holes_have_the_same_limit_in_the_shadow() {
        let own = Read { is_plain: true, alpha: Shown::Mask(0.25), ..read("model_pbr.fx") };
        let own = material(&own, None, 1);
        assert_eq!((factor(&own), own.caster.depth_limit), (&[0.25, 0.5, 1.0, 1.0][..], 0.25));
        assert_eq!(own.textures, [(0, 1)]);
        assert_eq!(said(&own, "u_mode"), 1);
    }

    #[test]
    fn the_colour_of_a_swaying_plant_is_what_the_file_reader_says() {
        let grass = (1.0, 1.0, true, None);
        let (trunk, leaf, is_grass, field) = grass;
        let sway = Some(anno_files::plants::Sway::Prop { trunk, leaf, is_grass, field });
        // `Shaders::traits` has made the colour of grass 1 already.
        let grass = Read { sway, color: [1.0; 3], is_plain: true, ..read("prop_grass.fx") };
        assert_eq!(factor(&material(&grass, Some(7), 1)), [0.5, 0.5, 0.5, 1.0]);
    }

    #[test]
    fn glass_without_a_texture_is_clear() {
        // That it is mixed says its shader source (`Shaders::is_always_mixed`).
        let glass = Read { alpha: Shown::Blend, ..read("model_glass.fx") };
        assert_eq!(factor(&material(&glass, None, 1))[3], 0.0);
        assert_eq!(factor(&material(&glass, Some(2), 1))[3], 1.0);
        assert_eq!(material(&read("decal_terrain.fx"), None, 1).kind, Kind::Decal);
        assert_eq!(factor(&material(&read("decal_terrain.fx"), None, 1))[2], 1.0);
        let own = material(&glass, None, 1);
        assert_eq!((said(&own, "u_kind"), said(&own, "u_mode")), (2, 2));
    }

    #[test]
    fn maps_say_what_is_in_them() {
        let mut own = material(&read("model_pbr.fx"), Some(7), 1);
        let before = own.settings.len();
        add_maps(&mut own, None, None);
        assert_eq!(own.settings.len(), before);
        add_maps(&mut own, Some(8), Some(9));
        assert_eq!((said(&own, "u_has_normal"), said(&own, "u_has_mr")), (1, 1));
        assert_eq!(own.textures, [(0, 7), (2, 8), (3, 9)]);
    }

    #[test]
    fn a_plant_without_highlights_has_no_gloss() {
        let mut surface = Surface { gloss_factor: Some(2.0), ..Surface::default() };
        let gloss = |surface: &Surface| {
            let mut own = Material::default();
            add_surface(&mut own, surface, true, false);
            own.settings.into_iter().find(|one| one.0 == "u_gloss_factor").map(|one| one.1)
        };
        assert_eq!(gloss(&surface), Some(Value::Floats(1, vec![0.0])));
        surface.has_highlights = true;
        assert_eq!(gloss(&surface), Some(Value::Floats(1, vec![2.0])));
        surface.gloss_factor = None;
        assert_eq!(gloss(&surface), None);
    }

    #[test]
    fn it_glows_only_with_a_normal_map() {
        let surface = Surface { emissive: Some([4.0, 2.0, 1.0]), ..Surface::default() };
        for has_normal in [true, false] {
            let mut own = Material::default();
            add_surface(&mut own, &surface, has_normal, false);
            assert_eq!(own.settings.iter().any(|one| one.0 == "u_has_glow"), has_normal);
        }
    }

    #[test]
    fn a_simple_material_has_one_metal() {
        let metal = |plain_metal| {
            let mut own = Material::default();
            add_surface(&mut own, &Surface { plain_metal, ..Surface::default() }, false, false);
            own.settings.into_iter().find(|one| one.0 == "u_metallic").map(|one| one.1)
        };
        assert_eq!(metal(Some(0.5)), Some(Value::Floats(1, vec![0.5])));
        assert_eq!(metal(None), None);
    }

    #[test]
    fn a_simple_material_has_one_glow() {
        let glow = |plain_glow| {
            let mut own = Material::default();
            add_surface(&mut own, &Surface { plain_glow, ..Surface::default() }, false, false);
            let found = |name| own.settings.iter().find(|one| one.0 == name).map(|one| &one.1);
            [found("u_plain_glow").cloned(), found("u_emissive").cloned()]
        };
        let [own, color] = glow(Some(4.0));
        assert_eq!(own, Some(Value::Floats(1, vec![4.0])));
        assert_eq!(color, Some(Value::Floats(3, vec![1.0; 3])));
        assert_eq!(glow(Some(0.0)), [None, None]);
        assert_eq!(glow(None), [None, None]);
    }

    #[test]
    fn what_cuts_is_not_seen() {
        assert!(!is_seen(&Read { alpha: Shown::Cut, ..Read::default() }));
        assert!(is_seen(&Read::default()));
    }
}
