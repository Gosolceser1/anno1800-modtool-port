//! A picture that changes over time, for its version of the scene shader (`Version::Film`).
use anno_files::cycles::{Change, Cycle};

use crate::scene::{Material, Value};
use crate::usual;

/// The seconds that a film goes by.
pub const SECONDS: &str = "u_film_seconds";

/// *put* gives the texture of a shipped file.
pub fn add(own: &mut Material, read: &Cycle, mut put: impl FnMut(&str) -> Option<u32>) {
    own.is_film = true;
    let mut told = |name: &str, all: &[f64]| {
        let all: Vec<f32> = all.iter().map(|&own| own as f32).collect();
        own.apart.push((name.into(), Value::Floats(all.len() as u8, all)));
    };
    let film = &read.film;
    told("u_film", &[film.columns, film.rows, film.frames, film.frame_duration]);
    told("u_film_place", &[film.tiling[0], film.tiling[1], read.scroll[0], read.scroll[1]]);
    let change = match read.change {
        Change::Always => [-1.0, 0.0],
        Change::AtTheEnd { part, way } => [way.into(), part],
    };
    told("u_film_change", &change);
    let colors = read.colors.as_deref().and_then(&mut put);
    let glow = read.glow.as_ref().and_then(|(name, strong)| Some((put(name)?, *strong)));
    let is_on = |own: bool| f64::from(u8::from(own));
    let strong = glow.map_or(0.0, |own| own.1);
    told("u_film_use", &[read.limit, is_on(read.is_mixed), is_on(colors.is_some()), strong]);
    own.apart_textures.extend(usual::unit("u_second_diffuse").zip(colors));
    own.apart_textures.extend(usual::unit("u_second_normal").zip(glow.map(|own| own.0)));
}
