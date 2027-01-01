//! The steps of Anno 1800's bloom (posteffect_aa_bloom.fx psBright, psBlur; the order of
//! default.pfx): the light above the bias in half the size, blurred twice, then twice more and
//! wider.
use anno_files::bloom_1800::Bloom;

use crate::bloom::{Lit, Made, Steps, one, several, whole};
use crate::gl::Gl;
use crate::light::Model;
use crate::scene::Value;

const BRIGHT: (&str, &str) = ("1800 bright", include_str!("../shaders/bloom_1800_bright.frag"));
const BLUR: (&str, &str) = ("1800 blur", include_str!("../shaders/bloom_1800_blur.frag"));

pub(crate) fn draw(steps: &mut Steps, gl: &Gl, own: &Bloom, lit: Lit) -> Result<Made, String> {
    let mut pictures = Vec::new();
    for (number, share) in own.pictures.shares.iter().enumerate() {
        let size = [0, 1].map(|at| ((f64::from(lit.size[at]) * share[at]) as i32).max(1));
        pictures.push(steps.picture(gl, ("1800", number), size, false)?);
    }
    let bright = [
        ("u_bias", one(own.bias)),
        ("u_brightness", one(own.brightness)),
        ("u_post_blur", one(own.post_blur)),
        ("u_limit", one(own.limit)),
    ];
    let light = [("u_scene", lit.scene), ("u_glow", lit.glow)];
    steps.draw(gl, BRIGHT, pictures[0], lit.size, &light, bright, &Vec::new())?;
    let row = |own: &[f64]| Value::Floats(1, own.iter().map(|&one| one as f32).collect());
    for ([from, into], [x, y, scale]) in own.pictures.order.into_iter().zip(own.passes) {
        let blur = [
            ("u_dir", several(&[[x, y]])),
            ("u_scale", one(scale)),
            ("u_count", whole(own.steps.len() as i32)),
            ("u_steps", row(&own.steps)),
            ("u_weights", row(&own.weights)),
        ];
        let read = pictures[from];
        let image = [("u_image", read.texture)];
        steps.draw(gl, BLUR, pictures[into], read.size, &image, blur, &Vec::new())?;
    }
    Ok(Made {
        game: Model::Anno1800 as i32,
        pictures: [pictures[2].texture, pictures[0].texture, 0],
        factors: own.factors.map(|own| own as f32),
    })
}
