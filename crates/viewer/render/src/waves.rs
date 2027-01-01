//! The small waves of Anno 1800: the slopes of a sea whose heights are shipped for each moment.
//! The engine works them out anew for every picture (0x141d157b0); the twin of
//! app/water_gradients_1800.py.

use anno_files::water::WaveClock;

use crate::gl::*;
use crate::measure::SCREEN;
use crate::program::Program;
use crate::scene::Value;
use crate::targets::beside;

const SLOPES: &str = include_str!("../shaders/waves_1800.frag");
const LAYERS: u32 = 0x8C1A; // GL_TEXTURE_2D_ARRAY
/// The two block formats of a volume of heights: DXGI number, format of OpenGL.
const FORMATS: [(u32, u32); 2] = [(95, 0x8E8F), (96, 0x8E8E)]; // BC6H without and with a sign
const HEADER: usize = 148;
const BLOCK: usize = 16; // bytes, for 4 x 4 heights

#[derive(Debug, PartialEq)]
struct Volume<'a> {
    format: u32,
    size: [i32; 2],
    slices: i32,
    blocks: &'a [u8],
}

impl<'a> Volume<'a> {
    /// None: it is something else, and would look like noise.
    fn read(file: &'a [u8]) -> Option<Self> {
        let number = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
        if !file.starts_with(b"DDS ") || file.get(84..88)? != b"DX10" {
            return None;
        }
        let (down, across, slices) = (number(12)?, number(16)?, number(24)?.max(1));
        let format = FORMATS.iter().find(|own| Some(own.0) == number(128))?.1;
        let slice = (across.div_ceil(4) as usize).checked_mul(down.div_ceil(4) as usize)?;
        let bytes = slice.checked_mul(BLOCK)?.checked_mul(slices as usize)?;
        let blocks = file.get(HEADER..HEADER.checked_add(bytes)?).filter(|own| !own.is_empty())?;
        Some(Self { format, size: [across as i32, down as i32], slices: slices as i32, blocks })
    }
}

pub struct Waves {
    program: Program,
    heights: u32,
    slopes: u32,
    buffer: u32,
    /// A drawing without corners of its own needs one.
    array: u32,
    size: [i32; 2],
    rate: f64,
    seconds: Option<f64>,
}

impl Waves {
    /// *file*: the shipped heights.
    pub fn new(gl: &Gl, file: &[u8], clock: WaveClock) -> Result<Self, String> {
        beside(gl, || Self::made(gl, file, clock))
    }

    fn made(gl: &Gl, file: &[u8], clock: WaveClock) -> Result<Self, String> {
        let own = Volume::read(file).ok_or("the small waves: no volume of heights")?;
        let program = Program::new(gl, SCREEN, SLOPES)?;
        let [across, down] = own.size;
        let (mut textures, mut buffer, mut array) = ([0; 2], 0, 0);
        let good = {
            gl.makes_array(&mut array);
            gl.glActiveTexture(TEXTURE0);
            gl.makes_textures(&mut textures);
            gl.glBindTexture(LAYERS, textures[0]);
            // SAFETY: the context is current on this thread (`Gl::load`); the driver reads as many
            // bytes as the list is told to have.
            unsafe {
                (gl.glCompressedTexImage3D)(
                    LAYERS,
                    0,
                    own.format,
                    across,
                    down,
                    own.slices,
                    0,
                    own.blocks.len() as i32,
                    own.blocks.as_ptr().cast(),
                );
            }
            gl.glTexParameteri(LAYERS, TEXTURE_MIN_FILTER, NEAREST);
            gl.glTexParameteri(LAYERS, TEXTURE_MAG_FILTER, NEAREST);
            gl.glBindTexture(LAYERS, textures[1]);
            gl.has_deep(LAYERS, 0, RG16F, [across, down, 1], RGBA);
            for (what, value) in [
                (MAX_LEVEL, clock.sizes as i32 - 1),
                (TEXTURE_MIN_FILTER, LINEAR_MIPMAP_LINEAR),
                (TEXTURE_MAG_FILTER, LINEAR),
                (WRAP_S, REPEAT),
                (WRAP_T, REPEAT),
            ] {
                gl.glTexParameteri(LAYERS, what, value);
            }
            gl.glBindTexture(LAYERS, 0);
            gl.makes_frame(&mut buffer);
            gl.glBindFramebuffer(FRAMEBUFFER, buffer);
            gl.glFramebufferTextureLayer(FRAMEBUFFER, COLOR_PLACE, textures[1], 0, 0);
            gl.glCheckFramebufferStatus(FRAMEBUFFER) == FRAMEBUFFER_COMPLETE
        };
        let [heights, slopes] = textures;
        let size = own.size;
        let rate = clock.rate;
        let mut own = Self { program, heights, slopes, buffer, array, size, rate, seconds: None };
        if !good {
            own.forget(gl);
            return Err("the small waves: the card cannot draw them".into());
        }
        Ok(own)
    }

    /// Lay the slopes as they are after so many *seconds* into the texture *unit*.
    pub fn lay(&mut self, gl: &Gl, seconds: f64, unit: u32) {
        if self.seconds != Some(seconds) {
            beside(gl, || self.draw(gl, seconds));
        }
        gl.glActiveTexture(TEXTURE0 + unit);
        gl.glBindTexture(LAYERS, self.slopes);
        gl.glActiveTexture(TEXTURE0);
    }

    fn draw(&mut self, gl: &Gl, seconds: f64) {
        self.seconds = Some(seconds);
        // Whole rounds drop out, so that a long run keeps its precision.
        let time = (seconds * self.rate).rem_euclid(1.0) as f32;
        gl.glBindFramebuffer(FRAMEBUFFER, self.buffer);
        gl.glViewport(0, 0, self.size[0], self.size[1]);
        gl.glDisable(DEPTH_TEST);
        gl.glDisable(BLEND);
        gl.glDisable(CULL_FACE);
        gl.glUseProgram(self.program.id);
        gl.glBindVertexArray(self.array);
        gl.glActiveTexture(TEXTURE0);
        gl.glBindTexture(LAYERS, self.heights);
        self.program.set_one(gl, "u_heights", &Value::Ints(1, vec![0]));
        self.program.set_one(gl, "u_wave_time", &Value::Floats(1, vec![time]));
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound
        // has no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArrays)(TRIANGLES, 0, 3) };
        gl.glBindTexture(LAYERS, self.slopes);
        gl.glGenerateMipmap(LAYERS);
        gl.glBindTexture(LAYERS, 0);
        gl.glBindVertexArray(0);
    }

    pub fn forget(&mut self, gl: &Gl) {
        gl.deletes_frame(self.buffer);
        gl.deletes_textures(&[self.heights, self.slopes]);
        gl.deletes_array(self.array);
        gl.glDeleteProgram(self.program.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_volume_has_all_its_slices() {
        let mut file = vec![0; HEADER + 4 * BLOCK * 3];
        file[..4].copy_from_slice(b"DDS ");
        file[84..88].copy_from_slice(b"DX10");
        for (at, value) in [(12, 8_u32), (16, 8), (24, 3), (128, 95)] {
            file[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        let own = Volume::read(&file).unwrap();
        assert_eq!((own.size, own.slices, own.format), ([8, 8], 3, 0x8E8F));
        assert_eq!(Volume::read(&file[..file.len() - 1]), None);
        file[128] = 98; // BC7
        assert_eq!(Volume::read(&file), None);
    }
}
