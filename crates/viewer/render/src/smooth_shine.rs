//! What the scene shader has to know of a smoothed shine (`anno_files::smooth_shine`): how many normals a pixel takes
//! and where.
use anno_files::smooth_shine::SmoothShine;

use crate::scene::{Settings, Value};

/// The room in the shader; the games' own lists end with so many too.
const MOST: usize = 16;

/// None: one normal for each pixel.
pub fn settings(own: Option<&SmoothShine>) -> Settings {
    let own = own.filter(|own| own.places.len() <= MOST);
    let mut places: Vec<f32> =
        own.iter().flat_map(|own| own.places.iter().flatten()).map(|&at| at as f32).collect();
    let count = places.len() / 2;
    places.resize(2 * MOST, 0.0);
    let power = own.map_or(1.0, |own| own.exponent as f32);
    let all = [
        ("u_shine_count", Value::Ints(1, vec![count as i32])),
        ("u_shine_places", Value::Floats(2, places)),
        ("u_shine_power", Value::Floats(1, vec![power])),
    ];
    all.into_iter().map(|(name, own)| (name.to_owned(), own)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_always_room_for_all() {
        let two = SmoothShine { places: vec![[0.25, 0.25], [-0.25, -0.5]], exponent: 0.4 };
        let many = SmoothShine { places: vec![[0.0; 2]; MOST + 1], ..two.clone() };
        let said = [Some(&two), Some(&many), None].map(|own| settings(own).swap_remove(0).1);
        assert_eq!(said, [2, 0, 0].map(|own| Value::Ints(1, vec![own])));
        let Value::Floats(2, places) = settings(Some(&two)).swap_remove(1).1 else { panic!() };
        assert_eq!((places.len(), &places[..5]), (2 * MOST, &[0.25, 0.25, -0.25, -0.5, 0.0][..]));
    }
}
