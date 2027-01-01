//! The sea of Anno 1800's world map, for its version of the scene shader (`Version::Planet`).
use anno_files::planet_clouds::CloudSheet;
use anno_files::planet_water::PlanetWater;

use crate::scene::{Alpha, Material, Value};
use crate::usual;

/// Only Anno 1800 has this sea, and the scene shows that game turned round across x (`is_mirrored` of the app).
const ACROSS: f64 = -1.0;

/// Where the material has its own sun, by its two angles in degrees (SphericalToCartesianDirection of the shader).
fn sun(around: f64, down: f64) -> [f64; 3] {
    let (around, down) = (around.to_radians(), down.to_radians());
    [ACROSS * down.sin() * around.cos(), down.cos(), down.sin() * around.sin()]
}

/// *ground*, *normal*: whether the material has those pictures already; *put* gives the texture of a shipped file.
pub fn add(
    own: &mut Material,
    read: &PlanetWater,
    [ground, normal]: [bool; 2],
    mut put: impl FnMut(&str) -> Option<u32>,
) {
    own.is_planet = true;
    own.alpha = Alpha::Blend;
    let floats = |all: &[f64]| all.iter().map(|&own| own as f32).collect::<Vec<_>>();
    let written = &read.written;
    let named = read.numbers.iter().map(|(name, &own)| (name.trim_start_matches('c'), own));
    for (name, value) in written.numbers.iter().map(|(name, &own)| (*name, own)).chain(named) {
        own.apart.push((format!("u_sea_{name}"), Value::Floats(1, floats(&[value]))));
    }
    let samples = written.samples.as_flattened();
    let angle = |name: &str| read.numbers.get(name).copied().unwrap_or_default();
    let [x, y, z] = sun(angle("cSunSpecAzimuthAngle"), angle("cSunSpecPolarAngle"));
    let [horizon, zenith] = read.air.unwrap_or_default();
    for (name, wide, all) in [
        ("u_sea_samples", 2, samples),
        ("u_sea_diffuse", 3, &read.diffuse[..]),
        ("u_sea_horizon", 3, &horizon),
        ("u_sea_zenith", 3, &zenith),
        ("u_sea_sun", 4, &[x, y, z, f64::from(u8::from(read.has_own_sun))]),
    ] {
        own.apart.push((name.into(), Value::Floats(wide, floats(all))));
    }
    // The names of the units are those of other versions (`#define` in the shader).
    let mut lay = |unit: &str, name: Option<&String>| {
        let found = usual::unit(unit).zip(name.and_then(|name| put(name)));
        own.apart_textures.extend(found);
        found.is_some()
    };
    let clouds = lay("u_water_flow_map", read.clouds.as_ref());
    let waves = lay("u_splat_n_r", read.waves.as_ref());
    let foam = read.foam.as_ref();
    let foam = [
        lay("u_water_foam_tex", foam.map(|own| &own[0])),
        lay("u_water_noise_tex", foam.map(|own| &own[1])),
        lay("u_splat_n_g", foam.map(|_| &written.noise)),
    ];
    let has = [read.ground.is_some() && ground, read.normal.is_some() && normal, clouds];
    let ways = [waves, read.air.is_some(), foam == [true; 3]];
    for (name, all) in [("u_sea_has", has), ("u_sea_ways", ways)] {
        own.apart.push((name.into(), Value::Ints(3, all.map(i32::from).to_vec())));
    }
    let count = written.samples.len() as i32;
    own.apart.push(("u_sea_count".into(), Value::Ints(1, vec![count])));
    own.apart.push(("u_is_sheet".into(), Value::Ints(1, vec![0])));
    own.apart.push(("u_sheet_lift".into(), Value::Floats(1, vec![0.0])));
}

/// The clouds over it. Without their picture the material stays as it is.
pub fn add_clouds(own: &mut Material, read: &CloudSheet, mut put: impl FnMut(&str) -> Option<u32>) {
    let Some(heights) = usual::unit("u_water_flow_map").zip(put(&read.heights)) else { return };
    (own.is_planet, own.over_all, own.alpha) = (true, true, Alpha::Blend);
    own.apart_textures.push(heights);
    let of = |name: &str| read.numbers.get(name).copied().unwrap_or_default() as f32;
    let floats = |wide, all: Vec<f32>| Value::Floats(wide, all);
    let scale = of("cTexCoordScale");
    let said = read.written.numbers.iter();
    own.apart
        .extend(said.map(|(name, &own)| (format!("u_sheet_{name}"), floats(1, vec![own as f32]))));
    own.apart.extend(
        [
            ("u_is_sheet", Value::Ints(1, vec![1])),
            ("u_sheet_steps", Value::Ints(1, vec![read.written.steps])),
            ("u_sheet_lift", floats(1, vec![of("cCloudsHeight")])),
            ("u_sheet_laid", floats(2, vec![scale * of("cTexCoordRatio"), scale])),
            (
                "u_sheet_moves",
                floats(2, vec![of("cCloudMovementSpeed"), of("cCloudAnimationSpeed")]),
            ),
            (
                "u_sheet_light",
                floats(
                    4,
                    vec![
                        of("cCloudLightingDepth"),
                        of("cCloudLightingFalloff"),
                        of("cMaxCloudLightingPuffyness"),
                        of("cCloudLightingPuffynessFalloff"),
                    ],
                ),
            ),
            ("u_sheet_bright", floats(2, vec![of("cCloudLightingIntensity"), of("cOpacity")])),
            ("u_sheet_tint", floats(3, read.tint.map(|own| own as f32).to_vec())),
        ]
        .map(|(name, value)| (name.to_owned(), value)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_own_sun_stands_where_the_two_angles_say() {
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-12);
        assert!(near(sun(0.0, 0.0), [0.0, 1.0, 0.0]));
        assert!(near(sun(0.0, 90.0), [-1.0, 0.0, 0.0]));
        assert!(near(sun(90.0, 90.0), [0.0, 0.0, 1.0]));
    }

    /// Each uniform of the shader is given, and none that it does not have.
    #[test]
    fn the_shader_is_told_all_that_it_asks() {
        let read = PlanetWater::tried();
        let mut own = Material::default();
        // Whoever loads the pictures asks for them beforehand: one that is not told there is never there.
        let there = read.pictures().count();
        add(&mut own, &read, [true; 2], |name| read.pictures().any(|own| own == name).then_some(1));
        // The two angles come as one place.
        compared(&own, "u_sea_", &["u_sea_SunSpecAzimuthAngle", "u_sea_SunSpecPolarAngle"]);
        assert_eq!((there, own.apart_textures.len()), (5, 5));
        assert!(own.blends() && own.asks_depth());
        let mut own = Material::default();
        add_clouds(&mut own, &CloudSheet::tried(), |_| Some(1));
        compared(&own, "u_sheet_", &[]);
        assert!(own.blends() && own.over_all);
    }

    /// What the two shaders ask for by names that begin like that against what the material is told; *more*: only told.
    fn compared(own: &Material, first: &str, more: &[&str]) {
        let texts = [crate::versions::VERTEX, crate::versions::FRAGMENT];
        let shader =
            texts.map(|own| crate::versions::source(own, crate::versions::Version::Planet));
        let shader = shader.concat();
        let told: std::collections::BTreeSet<_> = own
            .apart
            .iter()
            .map(|own| own.0.as_str())
            .filter(|own| own.starts_with(first))
            .collect();
        let asked = shader.lines().filter(|own| own.starts_with("uniform "));
        let asked = asked.flat_map(|own| own.split([' ', ',', ';', '[']));
        let asked: std::collections::BTreeSet<_> =
            asked.filter(|own| own.starts_with(first)).collect();
        let missing: Vec<_> = asked.difference(&told).collect();
        assert!(missing.is_empty(), "nobody tells {missing:?}");
        let only: Vec<_> = told.difference(&asked).copied().collect();
        assert_eq!(only, more);
    }
}
