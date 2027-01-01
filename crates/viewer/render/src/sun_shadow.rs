//! The shadow of the sun on what is not drawn by the scene shader: smoke, cracks,
//! the dust that lies, the earth under guns.
use crate::gl::*;
use crate::scene::{Settings, Value};

const HERE: &str = "@SUN_SHADOW@\n";
const SUN_MAP: u32 = 62;
const CLOUDS: u32 = 63;

/// That of one picture.
pub struct SunShadow<'a> {
    /// Its map, and what the scene shader has to know of it.
    pub map: u32,
    pub settings: &'a Settings,
    /// Anno 1800: the picture of the clouds, and what the scene shader has to know of them.
    pub clouds: Option<(u32, Settings)>,
}

/// That *shader* with the functions that ask for the shadow.
pub(crate) fn within(shader: &str) -> String {
    shader.replacen(HERE, include_str!("../shaders/sun_shadow.glsl"), 1)
}

/// Give a program that has them the shadow. None: the sun shines everywhere.
pub(crate) fn settings(own: Option<&SunShadow>) -> Settings {
    let int = |name: &str, own: i32| (name.into(), Value::Ints(1, vec![own]));
    let mut found = vec![
        int("u_shadow_map", SUN_MAP as i32),
        int("u_cloud_map", CLOUDS as i32),
        ("u_shadow_radius".into(), Value::Floats(1, vec![0.0])),
        int("u_cloud_on", own.is_some_and(|own| own.clouds.is_some()).into()),
    ];
    let Some(own) = own else { return found };
    found.extend(own.settings.iter().cloned());
    found.extend(own.clouds.iter().flat_map(|own| own.1.iter().cloned()));
    found
}

pub(crate) fn bind(gl: &Gl, own: Option<&SunShadow>) {
    let Some(own) = own else { return };
    for (unit, texture) in
        [(SUN_MAP, own.map), (CLOUDS, own.clouds.as_ref().map_or(0, |own| own.0))]
    {
        gl.glActiveTexture(TEXTURE0 + unit);
        gl.glBindTexture(TEXTURE_2D, texture);
    }
    gl.glActiveTexture(TEXTURE0);
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_these_shaders_ask_for_it() {
        for own in [
            include_str!("../shaders/particles.frag"),
            include_str!("../shaders/scars.frag"),
            include_str!("../shaders/earth.frag"),
        ] {
            assert!(super::within(own).contains("float shadow_pcf("));
        }
    }
}
