//! The steps of Anno 117's bloom (light.fx csBloomHighlight, csBloomDownscale, csBloomUpscale): the
//! light above the threshold in half the size, halved again and again and mixed back up; its lens
//! flare (csLensFlareFeatures, csLensFlareBlur) mirrors one of the sizes through the middle of the
//! picture.
use anno_files::bloom_117::Bloom;

use crate::bloom::{Drawn, Lit, Made, Steps, one, several, whole};
use crate::gl::Gl;
use crate::grade::{self, Grade};
use crate::light::Model;

const HIGHLIGHT: (&str, &str) =
    ("117 highlight", include_str!("../shaders/bloom_117_highlight.frag"));
const DOWN: (&str, &str) = ("117 down", include_str!("../shaders/bloom_117_down.frag"));
const UP: (&str, &str) = ("117 up", include_str!("../shaders/bloom_117_up.frag"));
const FLARE: (&str, &str) = ("117 flare", include_str!("../shaders/bloom_117_flare.frag"));
const FLARE_BLUR: (&str, &str) =
    ("117 flare blur", include_str!("../shaders/bloom_117_flare_blur.frag"));

/// Half the picture, then halves of that while both sides keep *least* pixels.
fn sizes(size: [i32; 2], least: i32) -> Vec<[i32; 2]> {
    let mut found = vec![size.map(|side| (side >> 1).max(1))];
    loop {
        let last = found[found.len() - 1];
        let next = found[0].map(|side| (side >> found.len()).max(1));
        if next[0].min(next[1]) < least || next == last {
            return found;
        }
        found.push(next);
    }
}

pub(crate) fn draw(
    steps: &mut Steps,
    gl: &Gl,
    own: &Bloom,
    lit: Lit,
    grade: Option<&Grade>,
    dirt: u32,
    bright: f64,
) -> Result<Made, String> {
    let mut down = Vec::new();
    for (number, size) in sizes(lit.size, own.least_size).into_iter().enumerate() {
        down.push(steps.picture(gl, ("117 down", number), size, own.is_small)?);
    }
    let light = [("u_scene", lit.scene), ("u_glow", lit.glow)];
    let highlight = [("u_threshold", one(own.threshold / bright)), ("u_power", one(own.power))];
    steps.draw(gl, HIGHLIGHT, down[0], lit.size, &light, highlight, &grade::settings(gl, grade))?;
    for two in down.windows(2) {
        let samples =
            [("u_count", whole(own.samples.len() as i32)), ("u_samples", several(&own.samples))];
        steps.draw(
            gl,
            DOWN,
            two[1],
            two[0].size,
            &[("u_image", two[0].texture)],
            samples,
            &Vec::new(),
        )?;
    }
    let flare = match down.get(own.flare.level) {
        Some(&from) => Some(mirrored(steps, gl, own, from)?),
        None => None, // the picture is too small for it
    };
    let mut blurred = down[down.len() - 1];
    for (level, sharper) in down.iter().enumerate().rev().skip(1) {
        let mixed = steps.picture(gl, ("117 up", level), sharper.size, own.is_small)?;
        let two = [("u_image", blurred.texture), ("u_sharper", sharper.texture)];
        let settings = [("u_radius", one(own.radius)), ("u_weight", one(own.weight))];
        steps.draw(gl, UP, mixed, blurred.size, &two, settings, &Vec::new())?;
        blurred = mixed;
    }
    let strength = if flare.is_some() { own.flare.strength } else { 0.0 };
    Ok(Made {
        game: Model::Anno117 as i32,
        pictures: [blurred.texture, flare.unwrap_or(0), dirt],
        factors: [own.strength, strength, own.dirt].map(|own| own as f32),
    })
}

/// The lens flare of the picture *from*, blurred across and down.
fn mirrored(steps: &mut Steps, gl: &Gl, bloom: &Bloom, from: Drawn) -> Result<u32, String> {
    let own = &bloom.flare;
    let first = steps.picture(gl, ("117 flare", 0), from.size, bloom.is_small)?;
    let second = steps.picture(gl, ("117 flare", 1), from.size, bloom.is_small)?;
    let settings = [
        ("u_ghost_strength", one(own.ghost_strength)),
        ("u_halo_strength", one(own.halo_strength)),
        ("u_dispersal", one(own.dispersal)),
        ("u_halo_size", one(own.halo_size)),
        ("u_distortion", one(own.distortion)),
        ("u_ghosts", whole(own.ghosts)),
    ];
    steps.draw(gl, FLARE, first, from.size, &[("u_image", from.texture)], settings, &Vec::new())?;
    let samples: Vec<[f64; 3]> =
        own.blur.iter().map(|&[away, weight]| [away, weight, 0.0]).collect();
    for (from, into, along) in [(first, second, [1.0, 0.0]), (second, first, [0.0, 1.0])] {
        let settings = [
            ("u_dir", several(&[along])),
            ("u_count", whole(samples.len() as i32)),
            ("u_samples", several(&samples)),
        ];
        steps.draw(
            gl,
            FLARE_BLUR,
            into,
            from.size,
            &[("u_image", from.texture)],
            settings,
            &Vec::new(),
        )?;
    }
    Ok(first.texture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sizes_end_before_they_are_too_small() {
        assert_eq!(
            sizes([320, 200], 3),
            [[160, 100], [80, 50], [40, 25], [20, 12], [10, 6], [5, 3]]
        );
        assert_eq!(sizes([1, 1], 0), [[1, 1]]);
    }
}
