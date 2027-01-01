//! The lamps on Anno 117's smoke with light maps for six directions: of the point lights around an
//! effect the two that are strongest at its centre (functions_lighting_base.fxh,
//! GetPointLights6WayLighting, which ProcessVertex of particle_bindless.fx calls). Spot lights and
//! further lamps reach only the materials with ComplexLighting (functions_particles.fxh:81).
use anno_files::lamp_light::Shining;

use crate::scene::{Settings, Value};

/// idMax1 and idMax2 there.
const MOST: usize = 2;
/// The arrays in particles.frag: how many lamps a material with ComplexLighting has room for. The
/// viewer's own number; the game keeps lists of lamps by place instead.
pub(crate) const ROOM: usize = 32;

/// functions_light.fxh GetPointLightAttenuation.
fn attenuation(reach: f64, radius: f64, distance: f64) -> f64 {
    let (r2, d2) = (radius * radius, distance * distance);
    let left = (1.0 - d2 / (reach * reach)).clamp(0.0, 1.0);
    2.0 / (r2 + d2 + distance * (d2 + r2).sqrt()) * left
}

/// Those of the *lamps* that light an effect around *place*. *share*: how large a lamp itself is,
/// of its reach, and a spot light at least. *all*: the material has ComplexLighting, so each pixel asks every lamp; with more
/// than there is room for, those whose light ends nearest to *place*.
pub(crate) fn strongest(
    lamps: &[Shining],
    [share, least]: [f64; 2],
    place: [f64; 3],
    all: bool,
) -> Settings {
    let mut found: Vec<(f64, &Shining)> = Vec::new();
    for own in lamps.iter().filter(|own| all || own.cone == [0.0; 2]) {
        let away: [f64; 3] = std::array::from_fn(|axis| own.place[axis] - place[axis]);
        let distance = away.iter().map(|own| own * own).sum::<f64>().sqrt();
        if all {
            found.push((own.reach - distance, own));
        } else if distance < own.reach {
            found.push((attenuation(own.reach, share * own.reach, distance.max(1e-6)), own));
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(if all { ROOM } else { MOST });
    let size = |own: &Shining| match own.cone == [0.0; 2] {
        true => share * own.reach,
        false => least.max(share * own.reach),
    };
    let rows = |of: &dyn Fn(&Shining) -> ([f64; 3], f64)| {
        let row = |at: usize| {
            let ([x, y, z], last) = found.get(at).map_or(([0.0; 3], 1.0), |own| of(own.1));
            [x, y, z, last].map(|own| own as f32)
        };
        Value::Floats(4, (0..found.len().max(1)).flat_map(row).collect())
    };
    vec![
        ("u_lamp_count".into(), Value::Ints(1, vec![found.len() as i32])),
        ("u_lamp_place".into(), rows(&|own| (own.place, own.reach))),
        ("u_lamp_colour".into(), rows(&|own| (own.color, size(own)))),
        ("u_lamp_back".into(), rows(&|own| (own.back, own.cone[0]))),
        ("u_lamp_delta".into(), rows(&|own| ([own.cone[1], 0.0, 0.0], 0.0))),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_strongest_point_lights_count() {
        let lamp = |x: f64, cone| Shining {
            place: [x, 0.0, 0.0],
            reach: 10.0,
            color: [x; 3],
            falloff: 1.0,
            back: [0.0; 3],
            cone,
        };
        let all = [lamp(5.0, [0.0; 2]), lamp(1.0, [0.5, 2.0]), lamp(3.0, [0.0; 2])];
        let more = [&all[..], &[lamp(2.0, [0.0; 2]), lamp(30.0, [0.0; 2])]].concat();
        let found = strongest(&more, [0.1, 4.0], [0.0; 3], false);
        assert_eq!(found[0].1, Value::Ints(1, vec![2]));
        assert_eq!(found[1].1, Value::Floats(4, vec![2.0, 0.0, 0.0, 10.0, 3.0, 0.0, 0.0, 10.0]));
        // With ComplexLighting the spot light too, with its cone and its least size.
        let found = strongest(&all, [0.1, 4.0], [0.0; 3], true);
        assert_eq!(found[0].1, Value::Ints(1, vec![3]));
        let Value::Floats(4, sizes) = &found[2].1 else { panic!() };
        assert_eq!([sizes[3], sizes[7]], [4.0, 1.0]);
        let Value::Floats(4, delta) = &found[4].1 else { panic!() };
        assert_eq!([delta[0], delta[4]], [2.0, 0.0]);
    }
}
