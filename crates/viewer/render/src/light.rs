//! The light and the camera of a picture as settings of the scene shader: the twin of what
//! GLMeshRenderer.render sets before it draws.
use anno_files::bound_sun::Bound;
use anno_files::daylight::Daylight;
use anno_files::game::Which;

use crate::scene::{Settings, Value};
use crate::studio::turned;

/// Light without shadows, lamps, reflections and clouds: those have passes of their own.
#[derive(Clone, Debug)]
pub struct Light {
    /// The sky by the direction of a surface: nine colours (spherical harmonics).
    pub sky: [[f32; 3]; 9],
    /// Where the sun is, of length 1, and its colour.
    pub sun: [f32; 3],
    pub sun_color: [f32; 3],
    /// 0 at night, 1 by day.
    pub day: f32,
    /// The colour that windows shine in by night; whoever draws them sets it. Black: not found.
    pub windows: [f32; 3],
    /// None: the light of a studio, which belongs to no game.
    pub game: Option<GameLight>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Anno117 = 1,
    Anno1800 = 2,
}

/// The numbers of a game's own light, all of them read from its files.
#[derive(Clone, Debug)]
pub struct GameLight {
    pub model: Model,
    pub shine: [f32; 3],
    pub ambient: [f32; 3],
    /// By day alone the sun leaves a flare.
    pub is_day: bool,
    /// Where the sun stands for the water.
    pub water_sun: [f32; 3],
    pub uncapped_sun: [f32; 3],
    pub scattered_sun: [f32; 3],
    pub around: [[f32; 3]; 3],
    pub sky_turn: Option<f64>,
    /// `Daylight::bound`.
    pub bound: Option<Bound>,
    /// By how much the sky pictures of Anno 117 stand turned about the axis that goes up, in radians.
    pub sky_beside: f64,
    pub sun_occlusion: f32,
    pub shine_occlusion: f32,
    pub occlusion: f32,
    pub exposure: f32,
    /// `Daylight::lows`; only the picture of Anno 117 asks for them.
    pub lows: [f32; 2],
    pub brightest: f32,
    pub white: f32,
    pub glow: f32,
    pub night_glow: f32,
    /// What Anno 1800's night leaves of the light of particles: of lit ones, and of those that add.
    pub night_sprites: Option<[f64; 2]>,
}

impl Light {
    /// The light of a place in a game, as `anno_files` reads it.
    pub fn of(which: Which, own: &Daylight) -> Self {
        let three = |own: [f64; 3]| own.map(|one| one as f32);
        let game = GameLight {
            night_sprites: own.night_sprites.map(|own| [own.lit, own.additive]),
            model: match which {
                Which::Anno117 => Model::Anno117,
                Which::Anno1800 => Model::Anno1800,
            },
            is_day: own.moment.as_ref().is_none_or(|own| own.is_day),
            shine: three(own.sun_color),
            ambient: three(own.ambient),
            water_sun: three(own.water_sun),
            uncapped_sun: three(own.uncapped_sun),
            scattered_sun: three(own.scattered_sun),
            around: own.around.map(three),
            sky_turn: own.sky_turn,
            bound: own.bound,
            sky_beside: 0.0,
            sun_occlusion: own.sun_occlusion as f32,
            shine_occlusion: own.shine_occlusion as f32,
            occlusion: own.occlusion as f32,
            exposure: own.exposure as f32,
            lows: own.lows.unwrap_or_default().map(|own| own as f32),
            brightest: own.brightest as f32,
            white: own.white as f32,
            glow: own.glow as f32,
            night_glow: own.night_glow as f32,
        };
        Self {
            sky: own.sky.map(three),
            sun: three(own.sun),
            sun_color: three(own.sun_color),
            day: own.moment.map_or(1.0, |moment| moment.day_ratio as f32),
            windows: [0.0; 3],
            game: Some(game),
        }
    }
}

/// Which way the right of a camera goes over the ground, about the axis that goes up; it is known also when the camera
/// looks straight down.
pub fn side_of(view: &Matrix) -> f64 {
    view[8].atan2(view[0])
}

impl Light {
    /// This light when its sun goes with a camera that has *side* (`side_of`); the water's goes with *view* itself
    /// (`anno_files::bound_sun`). None: a studio's, or that was not found.
    pub fn goes_with(&self, view: &Matrix, side: f64) -> Option<Self> {
        let game = self.game.as_ref()?;
        let bound = game.bound?;
        let row = |at: usize| [0, 1, 2].map(|k| view[4 * k + at]);
        let (right, up, ahead) = (row(0), row(1), row(2).map(|own| -own));
        let (z, x) = side.sin_cos();
        let (aside, flat) = ([x, 0.0, z], [z, 0.0, -x]);
        // The game: atan2(z, x) of the camera + the angle. Its axes are left-handed, so more of it is further left; the
        // same side of the picture is meant in the mirrored scene.
        let (sine, cosine) = bound.beside.sin_cos();
        let shines = [0, 2].map(|k| cosine * flat[k] - sine * aside[k]);
        let set = |own: [f32; 3]| {
            let far = f64::from(own[0]).hypot(f64::from(own[2]));
            [(-shines[0] * far) as f32, own[1], (-shines[1] * far) as f32]
        };
        let sun = set(self.sun);
        let side = |own: [f32; 3]| f64::from(own[2]).atan2(f64::from(own[0]));
        let beside = bound.sky.unwrap_or(side(sun) - side(self.sun));
        let (sine, cosine) = beside.sin_cos();
        let sky = self.sky.map(|band| band.map(f64::from));
        let turn = [[cosine, 0.0, sine], [0.0, 1.0, 0.0], [-sine, 0.0, cosine]];
        let sky = turned(&sky, &turn).map(|band| band.map(|own| own as f32));
        let unit = |own: [f64; 3]| {
            let long = own.iter().map(|at| at * at).sum::<f64>().sqrt();
            own.map(|at| at / long)
        };
        let [x, y, z, higher] = bound.water;
        let [x, y, z] = unit([x, y, z]);
        let mut water = std::array::from_fn(|k| right[k] * x + up[k] * y + ahead[k] * z);
        water[1] += higher;
        let game = GameLight {
            water_sun: unit(water).map(|own| own as f32),
            uncapped_sun: set(game.uncapped_sun),
            sky_beside: beside,
            ..game.clone()
        };
        Some(Self { sky, sun, game: Some(game), ..self.clone() })
    }
}

type Matrix = [f64; 16]; // column by column

/// Cosine and sine of the turn of Anno 1800's sky pictures, and which way x goes in them: the scene
/// is the game's mirrored. *turn*: beyond where the light shines; *sun*: towards it, in the scene.
/// cMtxEnvironmentRotation: atan2(x, z) of cLgtDirection + the turn. Anno 117's sky has none; it stands *beside* where
/// it was worked out only while the sun goes with the camera.
fn sky_turn(turn: Option<f64>, sun: [f64; 3], beside: f64) -> [f32; 3] {
    let Some(turn) = turn else { return [beside.cos() as f32, -beside.sin() as f32, 1.0] };
    let shines = [sun[0], -sun[2]]; // away from the light, and in the game's x
    let (sine, cosine) = (shines[0].atan2(shines[1]) + turn).sin_cos();
    [cosine as f32, sine as f32, -1.0]
}

/// The settings of a picture (`Frame::settings`). *linear*: the picture is tone mapped later, in
/// a pass of its own; else the shader does it.
pub fn settings(projection: &Matrix, view: &Matrix, light: &Light, linear: bool) -> Settings {
    let matrix = |own: &Matrix| Value::Matrices4(own.iter().map(|&at| at as f32).collect());
    let three = |own: [f32; 3]| Value::Floats(3, own.to_vec());
    let one = |own: f32| Value::Floats(1, vec![own]);
    let whole = |own: i32| Value::Ints(1, vec![own]);
    // The sun as the camera has it.
    let sun = light.sun.map(f64::from);
    let seen = std::array::from_fn(|row| (0..3).map(|k| view[4 * k + row] * sun[k]).sum::<f64>());
    let is_117 = light.game.as_ref().is_some_and(|game| game.model == Model::Anno117);
    let mut found = vec![
        ("u_proj", matrix(projection)),
        ("u_view", matrix(view)),
        ("u_linear_out", whole(linear.into())),
        ("u_sh", Value::Floats(3, light.sky.concat())),
        ("u_light", three(seen.map(|at| at as f32))),
        ("u_sun_dir", three(light.sun)),
        ("u_sun_col", three(light.sun_color)),
        ("u_day_ratio", one(light.day)),
        ("u_window_color", three(light.windows)),
        ("u_game_light", whole(light.game.as_ref().map_or(0, |game| game.model as i32))),
        // Whose rules lamps, glow and glass follow: 1: those of Anno 117.
        ("u_anno_mode", whole(is_117.into())),
        ("u_glow_brightness", one(light.game.as_ref().map_or(1.0, |game| game.glow))),
        ("u_night_glow_brightness", one(light.game.as_ref().map_or(1.0, |game| game.night_glow))),
    ];
    if let Some(game) = &light.game {
        found.extend([
            ("u_spec_col", three(game.shine)),
            ("u_lgt_ambient", three(game.ambient)),
            ("u_water_sun", three(game.water_sun)),
            ("u_stone_sun", three(game.uncapped_sun)),
            ("u_scatter_sun", three(game.scattered_sun)),
            ("u_env", Value::Floats(3, game.around.concat())),
            ("u_sky_turn", three(sky_turn(game.sky_turn, sun, game.sky_beside))),
            ("u_sun_ao", one(game.sun_occlusion)),
            ("u_spec_occ", one(game.shine_occlusion)),
            ("u_ao_intensity", one(game.occlusion)),
        ]);
    }
    found.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sky_turns_with_the_light() {
        // functions_pbr_lighting.fxh: MUL(N, cMtxEnvironmentRotation), as in scene.frag.
        let looked = |own: [f32; 3], [x, y, z]: [f32; 3]| {
            let x = x * own[2];
            [x * own[0] - z * own[1], y, x * own[1] + z * own[0]].map(|at| (at * 1e3).round() / 1e3)
        };
        // The light comes from +x of the scene and shines to -x: to +x of the game, 90 degrees.
        let plain = sky_turn(Some(0.0), [1.0, 0.0, 0.0], 0.0);
        assert_eq!(looked(plain, [-1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]);
        assert_eq!(looked(plain, [0.0, 0.0, 1.0]), [-1.0, 0.0, 0.0]);
        // A quarter more: 180 degrees, so the game's x and z change their signs.
        let further = sky_turn(Some(std::f64::consts::FRAC_PI_2), [1.0, 0.0, 0.0], 0.0);
        assert_eq!(looked(further, [-0.6, 0.0, 0.8]), [-0.6, 0.0, -0.8]);
        // Anno 117: as it is.
        assert_eq!(looked(sky_turn(None, [1.0, 0.0, 0.0], 0.0), [0.6, 0.0, 0.8]), [0.6, 0.0, 0.8]);
        // What stood at +x stands a quarter further, at +z.
        let beside = sky_turn(None, [1.0, 0.0, 0.0], std::f64::consts::FRAC_PI_2);
        assert_eq!(looked(beside, [0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]);
    }

    fn light(model: Model, beside: f64, sky: Option<f64>) -> Light {
        let game = GameLight {
            model,
            is_day: true,
            shine: [1.0; 3],
            ambient: [1.0; 3],
            water_sun: [0.6, 0.8, 0.0],
            uncapped_sun: [0.8, 0.6, 0.0],
            scattered_sun: [1.0; 3],
            around: [[0.0; 3]; 3],
            sky_turn: (model == Model::Anno1800).then_some(0.0),
            bound: Some(Bound { beside: beside.to_radians(), sky, water: [1.0, 0.0, 1.8, 1.4] }),
            sky_beside: 0.0,
            sun_occlusion: 1.0,
            shine_occlusion: 1.0,
            occlusion: 1.0,
            exposure: 1.0,
            lows: [0.0; 2],
            brightest: 1.0,
            white: 1.0,
            glow: 1.0,
            night_glow: 1.0,
            night_sprites: None,
        };
        // Brighter towards +x, where the sun is.
        let mut sky_bands = [[0.0; 3]; 9];
        sky_bands[3] = [1.0; 3];
        Light {
            sky: sky_bands,
            sun: [0.6, 0.8, 0.0],
            sun_color: [1.0; 3],
            day: 1.0,
            windows: [0.0; 3],
            game: Some(game),
        }
    }

    /// How much of the light a wall gets that faces the camera, and from how far right it comes.
    fn seen(own: &Light, ahead: [f64; 3]) -> [f64; 2] {
        let view = crate::matrix::look_along(ahead, [0.0, 1.0, 0.0]);
        let found = own.goes_with(&view, side_of(&view)).expect("a light of a game");
        assert!((found.sun[1] - own.sun[1]).abs() < 1e-6, "its height stays");
        let long = ahead[0].hypot(ahead[2]);
        let [x, z] = [ahead[0] / long, ahead[2] / long];
        let sun = found.sun.map(f64::from);
        [-(sun[0] * x + sun[2] * z), sun[0] * -z + sun[2] * x]
    }

    #[test]
    fn the_sun_of_anno_1800_keeps_behind_the_viewer() {
        let own = light(Model::Anno1800, 65.0, None);
        for ahead in [[0.0, -0.3, -1.0], [1.0, -0.4, 0.2], [-0.5, -0.2, 0.7]] {
            let [front, right] = seen(&own, ahead);
            assert!((front - 0.6 * 65f64.to_radians().cos()).abs() < 1e-6, "{front}");
            assert!((right - 0.6 * 65f64.to_radians().sin()).abs() < 1e-6, "{right}");
        }
    }

    #[test]
    fn the_sun_of_rome_stands_behind_the_building() {
        let own = light(Model::Anno117, -140.0, Some(0.5));
        for ahead in [[0.0, -0.3, -1.0], [1.0, -0.4, 0.2]] {
            assert!(seen(&own, ahead)[0] < -0.4);
        }
        // By day its sky stands still, whatever the camera does.
        let at = |ahead| {
            let view = crate::matrix::look_along(ahead, [0.0, 1.0, 0.0]);
            own.goes_with(&view, side_of(&view)).unwrap()
        };
        let [one, other] = [at([0.0, -0.3, -1.0]), at([1.0, -0.4, 0.2])];
        assert_eq!(one.sky, other.sky);
        let game = one.game.expect("still a game's");
        assert_eq!(game.sky_beside, 0.5);
        // From +x to an angle of 0.5 towards +z.
        assert!((f64::from(one.sky[3][0]) - 0.5f64.cos()).abs() < 1e-6);
        assert!((f64::from(one.sky[2][0]) - 0.5f64.sin()).abs() < 1e-6);
    }

    #[test]
    fn the_water_shines_from_the_right() {
        let own = light(Model::Anno1800, 65.0, None);
        let view = crate::matrix::look_along([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
        let [x, y, z] = own.goes_with(&view, side_of(&view)).unwrap().game.unwrap().water_sun;
        assert!(x > 0.0 && y > 0.0 && z < 0.0, "right, up and ahead: {x} {y} {z}");
        assert!((f64::from(x) / f64::from(-z) - 1.0 / 1.8).abs() < 1e-6);
    }
}
