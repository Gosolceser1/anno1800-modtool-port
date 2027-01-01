//! The pictures that the particles of an effect are drawn with.
//!
//! The twin of `material_texture` in app/particle_assets.py, of `source` in app/particle_normal.py and of
//! `material_maps` and `play_lit_sheets` in app/particle_117.py, which name the code of the games.
use crate::game::{Game, Which};
use crate::rdp::{Material, Rdp};

/// All of them shipped files.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pictures {
    pub color: String,
    /// None: the light sees a ball.
    pub normal: Option<String>,
    // Anno 117 only, from here on.
    pub albedo_ramp: Option<String>,
    pub emissive_ramp: Option<String>,
    /// The light from right, top and back, and from left, bottom and front.
    pub light: Option<[String; 2]>,
    /// How the pictures of a film move into each other.
    pub motion: Option<String>,
}

#[derive(Debug, Default)]
pub struct Found {
    /// One for each material; None: it is not drawn as a particle.
    pub materials: Vec<Option<Pictures>>,
    /// Pictures that are named and not shipped.
    pub missing: Vec<String>,
}

/// The pictures of an effect, as `Rdp::read` has it.
pub fn pictures(effect: &Rdp, game: &Game) -> Found {
    let mut missing = Vec::new();
    let materials =
        effect.materials.iter().map(|own| of_material(effect, own, game, &mut missing)).collect();
    Found { materials, missing }
}

fn of_material(
    effect: &Rdp,
    own: &Material,
    game: &Game,
    missing: &mut Vec<String>,
) -> Option<Pictures> {
    // The rest are waves, which go into the water. No shipped effect has a line that bends the picture behind it.
    if !(own.draws_colour() || own.bends_scene()) || own.line_type != 0 && own.bends_scene() {
        return None;
    }
    let mut shipped = |named: &str| {
        let target = named.replace('\\', "/").trim().to_lowercase();
        let found =
            Some(&target).filter(|target| !target.is_empty()).and_then(|target| game.pick(target));
        if found.is_none() && !target.is_empty() {
            missing.push(target);
        }
        found
    };
    let is_film = !own.movie_tex_path.is_empty();
    let color = shipped(if is_film && !own.bends_scene() {
        &own.movie_tex_path
    } else {
        &effect.texture_path
    })?;
    let normal = shipped(normal(effect, own));
    if game.which != Which::Anno117 {
        return Some(Pictures { color, normal, ..Pictures::default() });
    }
    let light = if is_film && is_lit_from_six_sides(own) {
        // One without the other is no use.
        shipped(&own.lightmap_rtbk_path)
            .zip(shipped(&own.lightmap_lbtf_path))
            .map(|(one, other)| [one, other])
    } else {
        None
    };
    // At -1 pictures a second nothing plays.
    let moves = is_film && own.movie_fps != -1.0 && own.motion_multiplier > 0.0;
    Some(Pictures {
        color,
        normal,
        albedo_ramp: shipped(&own.albedo_ramp_path),
        emissive_ramp: shipped(&own.emissive_ramp_path),
        light,
        motion: if moves { shipped(&own.motion_path) } else { None },
    })
}

fn is_lit_from_six_sides(own: &Material) -> bool {
    !own.lightmap_rtbk_path.is_empty() && !own.lightmap_lbtf_path.is_empty()
}

/// The normal map that a material asks for: that of its film, or of the effect. Only what the light shades has one.
fn normal<'a>(effect: &'a Rdp, own: &'a Material) -> &'a str {
    if !effect.lighting || own.additive || !own.draws_colour() || own.line_type != 0 {
        return "";
    }
    match own.movie_tex_path.is_empty() {
        true => &effect.normal_map_path,
        false if is_lit_from_six_sides(own) => "",
        false => &own.movie_norm_path,
    }
}

/// Anno 117: a sheet that is lit from six sides and has no speed plays once in the life of each particle. Call it for
/// an effect of that game before `pictures`.
pub fn play_lit_sheets(effect: &mut Rdp) {
    for own in &mut effect.materials {
        if own.movie_fps == -1.0 && is_lit_from_six_sides(own) {
            own.movie_fps = 0.0;
        }
    }
}
