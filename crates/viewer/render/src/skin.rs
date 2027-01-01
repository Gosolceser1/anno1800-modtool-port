//! Anno 117: the skin of the people in portraits (model_skin.fx, skin_blur.fx). Before the light the skin leaves its soft
//! light and how it is blurred; that is blurred across and down, and the light takes it in place of its own. The numbers:
//! `anno_files::skin_117`.
use anno_files::skin_117::SkinRules;

use crate::gl::*;
use crate::measure::SCREEN;
use crate::program::Program;
use crate::scene::{Material, Value};
use crate::targets::Target;

/// The setting of a material that is skin.
pub const IS_SKIN: &str = "u_is_skin";
const BLUR: &str = include_str!("../shaders/skin_blur.frag");
const MARK: &str = "// @NOISE@\n";

pub fn is_skin(material: &Material) -> bool {
    material.apart.iter().any(|own| own.0 == IS_SKIN)
}

pub struct SkinBlur {
    rules: SkinRules,
    program: Option<Program>,
    /// The light and the kind of the skin, with the depth of all that is solid.
    pub left: Target,
    steps: [Target; 2],
    array: u32,
}

impl SkinBlur {
    pub fn new(rules: SkinRules) -> Self {
        let steps = [(); 2].map(|()| Target::new(RGBA32F, 1, false));
        Self { rules, program: None, left: Target::new(RGBA32F, 2, true), steps, array: 0 }
    }

    /// Have room for a picture of that *size*, and draw into `left` from now on.
    pub fn begin(&mut self, gl: &Gl, size: [i32; 2]) -> Result<(), String> {
        if self.program.is_none() {
            let text = BLUR.replace(MARK, &self.rules.noise);
            let made = Program::new(gl, SCREEN, &text);
            self.program = Some(made.map_err(|error| format!("the blur of skin: {error}"))?);
            gl.makes_array(&mut self.array);
        }
        self.left.ready(gl, size, 0)?;
        self.steps.iter_mut().try_for_each(|own| own.ready(gl, size, 0))?;
        self.left.begin(gl, 2);
        gl.glDisable(BLEND);
        gl.glEnable(DEPTH_TEST);
        gl.glDepthFunc(LESS);
        gl.glDepthMask(1);
        gl.glClearColor(0.0, 0.0, 0.0, 0.0);
        gl.glClear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
        Ok(())
    }

    /// Blur what is in `left`; the texture of it. *steep*: 1 / tan of half the angle that the camera sees.
    pub fn end(&mut self, gl: &Gl, steep: f64) -> u32 {
        let Some(program) = &mut self.program else { return 0 };
        let own = &self.rules;
        let high = f64::from(self.left.size[1]) / own.height;
        let reach = (own.reach / own.samples * steep * high) as f32;
        let blur = [own.samples, own.turned, own.middle, own.apart].map(|own| own as f32).to_vec();
        gl.glDisable(DEPTH_TEST);
        gl.glDisable(CULL_FACE);
        gl.glBindVertexArray(self.array);
        gl.glUseProgram(program.id);
        gl.glActiveTexture(TEXTURE0 + 1);
        gl.glBindTexture(TEXTURE_2D, self.left.colors[1]);
        gl.glActiveTexture(TEXTURE0);
        program.set_one(gl, "u_light", &Value::Ints(1, vec![0]));
        program.set_one(gl, "u_kind_of", &Value::Ints(1, vec![1]));
        program.set_one(gl, "u_blur", &Value::Floats(4, blur));
        program.set_one(gl, "u_reach", &Value::Floats(1, vec![reach]));
        let mut from = self.left.colors[0];
        for (step, way) in self.steps.iter().zip([[1, 0], [0, 1]]) {
            step.begin(gl, 1);
            program.set_one(gl, "u_way", &Value::Ints(2, way.to_vec()));
            gl.glBindTexture(TEXTURE_2D, from);
            // SAFETY: the context is current on this thread (`Gl::load`); the array that is
            // bound has no streams, the shader makes the corners from their numbers.
            unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
            from = step.colors[0];
        }
        gl.glBindVertexArray(0);
        gl.glEnable(DEPTH_TEST);
        from
    }

    pub fn forget(&mut self, gl: &Gl) {
        if let Some(program) = self.program.take() {
            gl.glDeleteProgram(program.id);
        }
        self.left.forget(gl);
        self.steps.iter_mut().for_each(|own| own.forget(gl));
        gl.deletes_array(self.array);
        self.array = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blur_has_one_place_for_the_noise_of_the_game() {
        assert_eq!(BLUR.matches(MARK).count(), 1);
        assert_eq!(BLUR.matches("InterleavedGradientNoise(").count(), 1);
    }
}
