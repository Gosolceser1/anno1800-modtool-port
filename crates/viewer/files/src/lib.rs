//! Reading the game's files, called from Python through ctypes.
pub mod account_117;
pub mod animation;
pub mod archive;
pub mod assets;
pub mod atmosphere_117;
pub mod audience;
pub mod banding;
pub mod bc6h;
pub mod bc7;
pub mod bend_rules;
pub mod bloom_117;
pub mod bloom_1800;
pub mod bound_sun;
pub mod brush;
pub mod build_grid;
pub mod build_menu;
pub mod burnt_1800;
pub mod cart_traffic;
pub mod carts;
pub mod casters;
pub mod catalogue;
pub mod cfg;
pub mod clip;
pub mod clock;
pub mod cloth;
pub mod cloth_afar_117;
pub mod cloth_sheen;
pub mod cloud_shadow_1800;
pub mod clouds_117;
pub mod coarser;
pub mod collapse;
pub mod color_table;
mod color_table_117;
mod color_table_1800;
pub mod contact_shadow_117;
mod cores;
pub mod cycles;
pub mod daylight;
pub mod daylight_117;
pub mod daylight_1800;
pub mod destroyed_1800;
pub mod dirt_117;
pub mod disk;
pub mod effect_afar;
mod effect_afar_117;
mod effect_afar_1800;
pub mod effect_pictures;
pub mod effect_run;
pub mod effect_size;
pub mod effects;
mod elements_117;
pub mod emitter;
pub mod environment;
pub mod exr;
pub mod extract;
pub mod eye_117;
pub mod facing;
pub mod facts;
pub mod farm_vehicles;
pub mod felling_117;
pub mod felling_1800;
pub mod fewer_sizes_117;
pub mod field_hands;
pub mod field_looks;
pub mod filedb;
pub mod finished_sky_117;
mod floors_1800;
mod followed;
pub mod footprints;
pub mod frames;
pub mod free_area;
pub mod game;
pub mod gate;
pub mod gbuffer_117;
pub mod ghost_noise;
pub mod ground;
pub mod half;
mod health_117;
pub mod helps;
pub mod hours;
pub mod hours_117;
pub mod hours_1800;
pub mod hunters;
pub mod hurt;
pub mod in_hand;
pub mod incident_fire;
pub mod inflate;
mod inherited;
pub mod inside;
pub mod inspect;
pub mod interface_117;
pub mod joined_1800;
pub mod json;
pub mod lamp_afar;
pub mod lamp_light;
pub mod lamp_light_117;
pub mod lamp_light_1800;
pub mod lamp_shadow_117;
pub mod lamps;
pub mod land;
mod land_place;
pub mod land_rules;
pub mod language;
pub mod language_117;
pub mod language_1800;
pub mod lava_117;
pub mod layers;
pub mod layouts;
pub mod least_area_117;
pub mod least_size;
pub mod level_materials;
mod links;
mod logo_1800;
pub mod lone;
pub mod looks;
pub mod mark_colors;
pub mod markers;
pub mod material;
pub mod mesh_levels;
pub mod mirror_rules;
pub mod mixed_depth;
pub mod mod_check;
pub mod model_number;
pub mod mods;
pub mod mods_on;
pub mod modules;
pub mod mounts;
pub mod muzzles;
pub mod names;
pub mod nearer;
pub mod neighbours;
pub mod nodes;
pub mod noise_117;
pub mod occlusion;
mod occlusion_117;
mod occlusion_1800;
pub mod on_water;
pub mod opens_117;
mod operands;
pub mod options_menu;
pub mod out_of_step;
pub mod owner_color;
pub mod part_size;
pub mod particle_order;
pub mod particle_rules;
pub mod particle_shadow;
pub mod parts;
pub mod patch;
pub mod people;
pub mod phases;
pub mod placed;
pub mod placement;
pub mod plain_pictures;
pub mod planet_clouds;
pub mod planet_water;
pub mod plans;
pub mod plant_shadows_117;
pub mod planted;
pub mod planted_117;
pub mod planted_1800;
pub mod plants;
pub mod plot;
pub mod png;
pub mod png_read;
pub mod probes;
pub mod program;
pub mod prop_colors;
pub mod prop_distance_1800;
pub mod quality;
pub mod quay_1800;
pub mod rdm;
pub mod rdp;
pub mod regions;
pub mod ripples_117;
pub mod ruins;
pub mod samples;
pub mod saves;
pub mod scenarios_1800;
pub mod scene;
pub mod sequence;
pub mod shader_text;
pub mod shaders;
pub mod shadow;
pub mod shadow_parts;
mod shadow_push;
pub mod shakes_117;
pub mod shared_ground;
pub mod sharpen_117;
pub mod shimmer_117;
pub mod ships;
pub mod sides;
pub mod skeleton;
pub mod skin_117;
mod sky_box;
pub mod sky_cube_117;
pub mod slots;
pub mod small_plants;
pub mod smooth_shine;
pub mod speeds;
pub mod states_1800;
pub mod stone_text;
pub mod stream_rules;
pub mod street_units;
pub mod streets_117;
pub mod struck_117;
pub mod style;
mod style_kept;
pub mod style_looks;
pub mod style_marks;
pub mod style_report;
pub mod style_shape;
mod style_work;
pub mod sun_flare_1800;
pub mod surface;
pub mod surface_rules;
pub mod surface_shader;
pub mod taa_117;
pub mod templates;
pub mod tone;
pub mod torn_cloth;
pub mod touched;
pub mod trail_rules;
mod trailers;
mod troops_117;
pub mod turning;
mod turrets_1800;
pub mod unshipped;
pub mod variants;
pub mod volume_rules;
mod war_flag_1800;
pub mod water;
pub mod water_shader;
pub mod way_times;
pub mod which;
pub mod whole_building;
pub mod whole_chain;
pub mod whole_object_117;
pub mod whole_object_1800;
pub mod wind;
pub mod wind_pictures;
pub mod woodcutters;
pub mod work_area;
pub mod zeros;

use anno_bridge::{guarded, read, write};
use assets::{Entry, Reading, Wanted};
use effects::{Effect, Grammar, Problem, Sources};
use names::Words;

/// The version of the calls below. Python refuses a library with another one and works on alone.
#[unsafe(no_mangle)]
pub extern "C" fn anno_files_version() -> u32 {
    6
}

/// Find the entries of an assets.xml (app/asset_entries.py says what they are).
///
/// *text*: UTF-8; *reading*: the number of an `assets::Reading`. *tags*: the
/// markers to look for in each entry, joined by line breaks; *section*: another one, of which
/// the first place in the entry is told. *found* and *count* get a list that only
/// `anno_files_assets_free` may release.
///
/// # Safety
/// The pointers belong to memory of the lengths beside them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anno_files_assets(
    text: *const u8,
    text_length: usize,
    reading: u32,
    section: *const u8,
    section_length: usize,
    tags: *const u8,
    tags_length: usize,
    found: *mut *mut Entry,
    count: *mut usize,
) -> i32 {
    guarded(|| {
        // SAFETY: the caller lends this memory for the call and says its length;
        // `read` and `write` refuse null, what is not aligned and what is too long.
        let text = unsafe { read(text, text_length) }?;
        // SAFETY: as above.
        let section = unsafe { read(section, section_length) }?;
        // SAFETY: as above.
        let tags = unsafe { read(tags, tags_length) }?;
        // SAFETY: as above.
        let found = unsafe { write(found, 1) }?;
        // SAFETY: as above.
        let count = unsafe { write(count, 1) }?;
        let wanted = Wanted::new(section, tags)?;
        let entries = assets::entries(text, &wanted, Reading::of(reading)?)?.into_boxed_slice();
        count[0] = entries.len();
        found[0] = Box::into_raw(entries).cast();
        Some(())
    })
}

/// Release a list of `anno_files_assets`.
///
/// # Safety
/// Both values come from one call that answered DONE, and each list is released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anno_files_assets_free(found: *mut Entry, count: usize) -> i32 {
    guarded(|| {
        if found.is_null() {
            return None;
        }
        // SAFETY: a call of ours made it from a boxed slice of this length, and it is given back once.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(found, count)) });
        Some(())
    })
}

/// The words of a text that Python joined by line breaks; None: not UTF-8.
///
/// # Safety
/// *text* belongs to memory of that length, which stays as it is while the answer is used.
unsafe fn lines<'a>(text: *const u8, length: usize) -> Option<Vec<&'a str>> {
    // SAFETY: the caller lends this memory for the call and says its length;
    // `read` and `write` refuse null, what is not aligned and what is too long.
    let text = std::str::from_utf8(unsafe { read(text, length) }?).ok()?;
    Some(if text.is_empty() { Vec::new() } else { text.split('\n').collect() })
}

/// Which of *count* paths belong to one asset (names.rs). All texts are joined by line breaks.
/// *order* and *sizes* have room for *count* numbers each; *keys* gets the key of each path,
/// joined as well, and *keys_length* says how much room it has and then how long it is.
///
/// # Safety
/// The pointers belong to memory of the lengths beside them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anno_files_groups(
    paths: *const u8,
    paths_length: usize,
    count: usize,
    folders: *const u8,
    folders_length: usize,
    endings: *const u8,
    endings_length: usize,
    kinds: *const u8,
    kinds_length: usize,
    order: *mut u32,
    sizes: *mut u32,
    groups: *mut usize,
    keys: *mut u8,
    keys_length: *mut usize,
) -> i32 {
    guarded(|| {
        // SAFETY: the caller lends this memory for the call and says its length;
        // `read` and `write` refuse null, what is not aligned and what is too long.
        let paths = unsafe { lines(paths, paths_length) }?;
        if paths.len() != count {
            return None;
        }
        let words = Words {
            // SAFETY: the caller lends this memory for the call and says its length;
            // `read` and `write` refuse null, what is not aligned and what is too long.
            folders: unsafe { lines(folders, folders_length) }?,
            // SAFETY: as above.
            endings: unsafe { lines(endings, endings_length) }?,
            // SAFETY: as above.
            kinds: unsafe { lines(kinds, kinds_length) }?,
        };
        let found = names::groups(&paths, &words)?;
        let joined = found.keys.join("\n");
        // SAFETY: the caller lends this memory for the call and says its length;
        // `read` and `write` refuse null, what is not aligned and what is too long.
        let keys_length = &mut unsafe { write(keys_length, 1) }?[0];
        // SAFETY: as above.
        unsafe { write(keys, *keys_length) }?
            .get_mut(..joined.len())?
            .copy_from_slice(joined.as_bytes());
        *keys_length = joined.len();
        // SAFETY: the caller lends this memory for the call and says its length;
        // `read` and `write` refuse null, what is not aligned and what is too long.
        unsafe { write(order, count) }?.copy_from_slice(&found.order);
        // SAFETY: as above.
        unsafe { write(sizes, count) }?[..found.sizes.len()].copy_from_slice(&found.sizes);
        // SAFETY: as above.
        unsafe { write(groups, 1) }?[0] = found.sizes.len();
        Some(())
    })
}

/// The pieces of a text that Python joined by zero characters; None: not UTF-8.
///
/// # Safety
/// *text* belongs to memory of that length, which stays as it is while the answer is used.
unsafe fn pieces<'a>(text: *const u8, length: usize) -> Option<Vec<&'a str>> {
    // SAFETY: the caller lends this memory for the call and says its length;
    // `read` and `write` refuse null, what is not aligned and what is too long.
    let text = std::str::from_utf8(unsafe { read(text, length) }?).ok()?;
    Some(if text.is_empty() { Vec::new() } else { text.split('\0').collect() })
}

/// Read the materials of Anno 1800's effects (effects.rs). All texts are joined by zero
/// characters. *files*: a path and its text, in turn; *includes*: the file an #include stands
/// in, its target and the path that is meant; *effects*: paths; *grammar*: the words for
/// material, category and define, then the types. *found* and *length* get a text that only
/// `anno_files_text_free` may release; app/rust_effects.py says how it is laid out.
///
/// # Safety
/// The pointers belong to memory of the lengths beside them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anno_files_effects(
    files: *const u8,
    files_length: usize,
    includes: *const u8,
    includes_length: usize,
    effects: *const u8,
    effects_length: usize,
    grammar: *const u8,
    grammar_length: usize,
    found: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    guarded(|| {
        // SAFETY: the caller lends this memory for the call and says its length;
        // `read` and `write` refuse null, what is not aligned and what is too long.
        let files = unsafe { pieces(files, files_length) }?;
        // SAFETY: as above.
        let includes = unsafe { pieces(includes, includes_length) }?;
        // SAFETY: as above.
        let effects = unsafe { pieces(effects, effects_length) }?;
        // SAFETY: as above.
        let grammar = unsafe { pieces(grammar, grammar_length) }?;
        // SAFETY: as above.
        let found = unsafe { write(found, 1) }?;
        // SAFETY: as above.
        let length = unsafe { write(length, 1) }?;
        let [material, category, define, types @ ..] = &grammar[..] else { return None };
        if files.len() % 2 != 0 || includes.len() % 3 != 0 {
            return None;
        }
        let sources = Sources {
            files: files.as_chunks::<2>().0.iter().map(|one| (one[0], one[1])).collect(),
            includes: includes
                .as_chunks::<3>()
                .0
                .iter()
                .map(|one| ((one[0], one[1]), one[2]))
                .collect(),
        };
        let grammar = Grammar { material, category, define, types: types.to_vec() };
        let text = told(&effects::read(&effects, &sources, &grammar)?).into_boxed_str();
        length[0] = text.len();
        found[0] = Box::into_raw(text).cast();
        Some(())
    })
}

/// The answer of `anno_files_effects`: pieces joined by zero characters.
fn told(effects: &[Effect]) -> String {
    let mut text: Vec<String> = Vec::new();
    for effect in effects {
        text.push(effect.problems.len().to_string());
        for problem in &effect.problems {
            text.extend(match problem {
                Problem::Told(problem) => [String::new(), problem.clone()],
                Problem::Unexpected { material, word } => [material.clone(), word.clone()],
            });
        }
        text.push(effect.entries.len().to_string());
        for entry in &effect.entries {
            text.extend([&entry.kind, &entry.name, &entry.material].map(String::clone));
            text.push(entry.fields.len().to_string());
            text.extend(entry.fields.iter().flat_map(|(key, value)| [key.clone(), value.clone()]));
        }
    }
    text.join("\0")
}

/// Release what `anno_files_effects` or `anno_files_png` gave.
///
/// # Safety
/// Both values come from one call that answered DONE, and each text is released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anno_files_text_free(found: *mut u8, length: usize) -> i32 {
    guarded(|| {
        if found.is_null() {
            return None;
        }
        // SAFETY: a call of ours made it from a boxed slice of this length, and it is given back once.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(found, length)) });
        Some(())
    })
}

/// Unpack BC7 *blocks* to a picture *width* pixels wide of red, green, blue and alpha that just
/// fills *pixels*.
///
/// # Safety
/// The pointers belong to memory of the lengths beside them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anno_files_bc7(
    blocks: *const u8,
    blocks_length: usize,
    width: usize,
    pixels: *mut u8,
    pixels_length: usize,
) -> i32 {
    guarded(|| {
        // SAFETY: the caller lends this memory for the call and says its length;
        // `read` and `write` refuse null, what is not aligned and what is too long.
        let blocks = unsafe { read(blocks, blocks_length) }?;
        // SAFETY: as above.
        bc7::unpack(blocks, width, unsafe { write(pixels, pixels_length) }?)
    })
}

/// Write a picture *width* pixels wide with *channels* bytes each (1: grey, 3: red, green, blue,
/// 4: and alpha) as a PNG file. *found* and *length* get bytes that only
/// `anno_files_text_free` may release.
///
/// # Safety
/// The pointers belong to memory of the lengths beside them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anno_files_png(
    pixels: *const u8,
    pixels_length: usize,
    width: usize,
    channels: usize,
    found: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    guarded(|| {
        // SAFETY: the caller lends this memory for the call and says its length;
        // `read` and `write` refuse null, what is not aligned and what is too long.
        let pixels = unsafe { read(pixels, pixels_length) }?;
        // SAFETY: as above.
        let found = unsafe { write(found, 1) }?;
        // SAFETY: as above.
        let length = unsafe { write(length, 1) }?;
        let file = png::packed(pixels, width, channels)?.into_boxed_slice();
        length[0] = file.len();
        found[0] = Box::into_raw(file).cast();
        Some(())
    })
}
