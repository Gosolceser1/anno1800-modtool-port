//! Anno 117's small contact shadows on the card: the twin of app/gl_screen_shadow_117.py and of the shader in
//! app/screen_shadow_117.py. The pass runs after the shade in corners and reads the depth that it has drawn, as the
//! game gives both the same picture (0x1472e1a70 +0x560, older build). Its text is the shipped one, spelled as GLSL.
//! The effect has a second technique, SSSBlur, which the game's pass does not run.
use anno_files::contact_shadow_117::{ContactRules, EFFECT};
use anno_files::game::Game;
use anno_files::shader_text::{HEAD, ShaderText};

use crate::early::Early;
use crate::gl::*;
use crate::matrix::Matrix;
use crate::measure::SCREEN;
use crate::program::Program;
use crate::scene::Value;
use crate::targets::Target;

const RANDOM: &str = "data/shaders/include/functions_random.fxh";
const FUNCTIONS: &str = "data/shaders/include/functions.fxh";
const OWN: &str = include_str!("../shaders/contact_shadow_117.glsl");
const MAIN: &str = "\nvoid main() {\n    csScreenSpaceShadows(ivec3(int(gl_FragCoord.x), u_size.y - 1 - \
                    int(gl_FragCoord.y), 0));\n}\n";
/// What GLSL spells differently, beyond `ShaderText`: the function that has it, there, here.
const RESPELLED: [(&str, &str, &str); 6] = [
    ("ComputeOcclusion", "cCameraBuffer[CAMERA_JITTERED].", "camera_"),
    ("ComputeOcclusion", "(int)texel.x", "int(texel.x)"),
    ("ComputeOcclusion", "(int)texel.y", "int(texel.y)"),
    ("ComputeOcclusion", "any(uv < 0.0)", "any(lessThan(uv, vec2(0.0)))"),
    ("ComputeOcclusion", "any(uv > 1.0)", "any(greaterThan(uv, vec2(1.0)))"),
    ("csScreenSpaceShadows", "cOutTex[dtID.xy] =", "frag ="),
];

/// The effect as a fragment shader. Err: what was not found.
pub fn source(game: &Game) -> Result<String, String> {
    let [effect, random, functions] =
        [EFFECT, RANDOM, FUNCTIONS].map(|own| ShaderText::read(game, own));
    let (effect, random, functions) = (effect?, random?, functions?);
    let mut found = format!("{OWN}{HEAD}");
    for field in effect.buffer("cbScreenSpaceShadows")?.split(';') {
        match field.split_whitespace().collect::<Vec<_>>()[..] {
            ["float", name] => found.push_str(&format!("uniform float {name};\n")),
            ["uint" | "int", name] => found.push_str(&format!("uniform int {name};\n")),
            [] => {}
            _ => return Err(format!("{field} in {EFFECT}")),
        }
    }
    found.push_str(&random.function("InterleavedGradientNoise")?);
    found.push_str(&functions.function_giving("float", "LinearStep")?);
    found.push_str(&functions.function_giving("float", "DepthToViewZInf")?);
    for name in ["ScreenFade", "ComputeOcclusion", "csScreenSpaceShadows"] {
        let mut text = effect.function(name)?;
        for (_, there, here) in RESPELLED.iter().filter(|own| own.0 == name) {
            if !text.contains(there) {
                return Err(format!("{there} in {EFFECT}"));
            }
            text = text.replace(there, here);
        }
        found.push_str(&text);
        found.push('\n');
    }
    Ok(found + MAIN)
}

pub struct ContactShade {
    rules: ContactRules,
    source: String,
    program: Option<Program>,
    target: Target,
    array: u32,
}

impl ContactShade {
    pub fn new(rules: ContactRules, source: String) -> Self {
        Self { rules, source, program: None, target: Target::new(R8, 1, false), array: 0 }
    }

    pub(crate) fn source(&self) -> &String {
        &self.source
    }

    /// How much of them the light takes.
    pub fn share(&self) -> f32 {
        self.rules.share as f32
    }

    /// Make them from the *depth* of the scene, drawn with this camera; their texture. *nearest*: that of the game's
    /// camera.
    pub fn draw(
        &mut self,
        (gl, early): (&Gl, &Early),
        (depth, size): (u32, [i32; 2]),
        nearest: f64,
        (projection, view): (&Matrix, &Matrix),
        to_sun: [f32; 3],
    ) -> Result<u32, String> {
        if self.program.is_none() {
            let made = early.take(gl, [SCREEN.to_owned(), self.source.clone()]);
            self.program = Some(made.map_err(|error| format!("contact shadows: {error}"))?);
            gl.makes_array(&mut self.array);
        }
        let Some(program) = &mut self.program else { return Ok(0) };
        self.target.ready(gl, size, 0)?;
        self.target.begin(gl, 1);
        let own = &self.rules;
        let one = |own: f64| Value::Floats(1, vec![own as f32]);
        let far =
            [projection[10] - 1.0, projection[10] + 1.0].map(|own| (projection[14] / own) as f32);
        let [seen, forth, back] = camera(nearest, projection, view);
        let settings = [
            ("cDepthBuffer", Value::Ints(1, vec![0])),
            ("u_size", Value::Ints(2, size.to_vec())),
            ("u_depth_range", Value::Floats(2, far.to_vec())),
            ("camera_ProjDesc", Value::Floats(4, vec![nearest as f32, 0.0, 0.0, 0.0])),
            ("camera_MtxView", Value::Matrices4(seen)),
            ("camera_MtxProj", Value::Matrices4(forth)),
            ("camera_MtxProjInv", Value::Matrices4(back)),
            ("cLgtDirection", Value::Floats(3, to_sun.map(|own| -own).to_vec())),
            ("cFrameCounter", one(0.0)), // one still picture, not a running count
            ("cObjectThickness", one(own.thickness)),
            ("cStepSize", one(own.reach / f64::from(own.steps))),
            ("cMaxSteps", Value::Ints(1, vec![own.steps as i32])),
            ("cUseAdaptiveOcclusion", Value::Ints(1, vec![own.adaptive.into()])),
            ("cDistanceFadeOutStartWS", one(own.fade[0])),
            ("cDistanceFadeOutEndWS", one(own.fade[1])),
            ("cMaxDistanceFadeOutFactor", one(own.fade_left)),
        ];
        gl.glDisable(DEPTH_TEST);
        gl.glDisable(BLEND);
        gl.glDisable(CULL_FACE);
        gl.glBindVertexArray(self.array);
        gl.glUseProgram(program.id);
        gl.glActiveTexture(TEXTURE0);
        gl.glBindTexture(TEXTURE_2D, depth);
        for (name, value) in &settings {
            program.set_one(gl, name, value);
        }
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        gl.glBindVertexArray(0);
        gl.glEnable(DEPTH_TEST);
        Ok(self.target.colors[0])
    }

    pub fn forget(&mut self, gl: &Gl) {
        if let Some(program) = self.program.take() {
            gl.glDeleteProgram(program.id);
        }
        self.target.forget(gl);
        gl.deletes_array(self.array);
        self.array = 0;
    }
}

/// The game's view, projection and its inverse: it looks along +z, and its depth is near / distance.
fn camera(near: f64, projection: &Matrix, view: &Matrix) -> [Vec<f32>; 3] {
    let (wide, high) = (projection[0], projection[5]);
    let seen = (0..16).map(|at| if at % 4 == 2 { -view[at] } else { view[at] });
    let forth = [wide, 0., 0., 0., 0., high, 0., 0., 0., 0., 0., 1., 0., 0., near, 0.];
    let back =
        [1. / wide, 0., 0., 0., 0., 1. / high, 0., 0., 0., 0., 0., 1. / near, 0., 0., 1., 0.];
    let small = |own: [f64; 16]| own.iter().map(|&own| own as f32).collect();
    [seen.map(|own| own as f32).collect(), small(forth), small(back)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_depth_goes_there_and_back() {
        let mut projection = [0.0; 16];
        (projection[0], projection[5]) = (1.5, 2.5);
        let [_, forth, back] = camera(0.5, &projection, &[0.0; 16]);
        let times = |own: &[f32], at: [f32; 4]| -> [f32; 4] {
            std::array::from_fn(|row| (0..4).map(|column| own[4 * column + row] * at[column]).sum())
        };
        let seen = times(&forth, [1.0, 2.0, 8.0, 1.0]);
        assert_eq!(seen[2] / seen[3], 0.5 / 8.0);
        let home = times(&back, seen.map(|own| own / seen[3]));
        let home = home.map(|own| own / home[3]);
        assert!(
            home.iter().zip([1.0, 2.0, 8.0, 1.0]).all(|(own, there)| (own - there).abs() < 1e-5)
        );
    }
}
