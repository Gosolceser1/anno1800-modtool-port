//! Where in the sun's map a shadow can be seen (sun_cells.comp): Anno 117 leaves out what casts none there
//! (shadow.fx csMarkShadowRegions, read by IsInShadowPartition). Anno 1800 was not found to have it.
use crate::gl::*;
use crate::matrix::Matrix;
use crate::program::{Begun, Program};
use crate::scene::{Settings, Value};
use crate::table::More;

const COMPUTE_SHADER: u32 = 0x91B9;
const STORAGE_BUFFER: u32 = 0x90D2;
const STREAM: u32 = 0x88E0;
const STORAGE_BARRIER: u32 = 0x2000;
const CELLS: u32 = 6; // as in the shaders
const GROUP: i32 = 8;

/// What the picture shows, and where the parts are in the map.
pub struct Seen {
    /// So many cells across, and down.
    pub cells: u32,
    /// The depths of the solid scene, and with what something shines through.
    pub depths: [u32; 2],
    pub size: [i32; 2],
    pub to_view: Matrix,
    pub to_world: Matrix,
    pub empty: f64,
    pub plane_limit: f64,
    pub pieces: Vec<[f64; 4]>,
}

pub struct Cells {
    program: Program,
    buffer: u32,
}

impl Cells {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let text = include_str!("../shaders/sun_cells.comp");
        let program = Begun::of(gl, &[(COMPUTE_SHADER, text)]).done(gl)?;
        let mut buffer = 0;
        gl.makes_buffer(&mut buffer);
        Ok(Self { program, buffer })
    }

    /// Fill the cells; they stay bound for the shader that asks them.
    pub fn mark(&mut self, gl: &Gl, more: &More, seen: &Seen) {
        let floats = |many: u8, own: &[f64]| {
            Value::Floats(many as _, own.iter().map(|&own| own as f32).collect())
        };
        let matrix = |own: &Matrix| Value::Matrices4(own.iter().map(|&own| own as f32).collect());
        // More than any depth: nothing is seen there.
        let nothing = vec![u32::MAX; (seen.cells * seen.cells) as usize];
        let settings: Settings = [
            ("u_cells", Value::Ints(1, vec![seen.cells as i32])),
            ("u_depth", Value::Ints(1, vec![0])),
            ("u_after", Value::Ints(1, vec![1])),
            ("u_to_view", matrix(&seen.to_view)),
            ("u_to_world", matrix(&seen.to_world)),
            ("u_empty", floats(1, &[seen.empty])),
            ("u_parts", Value::Ints(1, vec![seen.pieces.len() as i32])),
            ("u_pieces", floats(4, &seen.pieces.concat())),
            ("u_eye", floats(3, &seen.to_world[12..15])),
            ("u_plane_limit", floats(1, &[seen.plane_limit])),
        ]
        .map(|(name, value)| (name.to_owned(), value))
        .into();
        gl.glBindBuffer(STORAGE_BUFFER, self.buffer);
        gl.fills_buffer(STORAGE_BUFFER, &nothing, STREAM);
        gl.glBindBuffer(STORAGE_BUFFER, 0);
        // SAFETY: the context is current on this thread (`Gl::load`); numbers only.
        unsafe { (more.glBindBufferBase)(STORAGE_BUFFER, CELLS, self.buffer) };
        for (unit, texture) in (0..).zip(seen.depths) {
            gl.glActiveTexture(TEXTURE0 + unit);
            gl.glBindTexture(TEXTURE_2D, texture);
        }
        gl.glActiveTexture(TEXTURE0);
        gl.glUseProgram(self.program.id);
        self.program.set(gl, &settings);
        let [across, down] = seen.size.map(|own| ((own + GROUP - 1) / GROUP) as u32);
        // SAFETY: the context is current on this thread (`Gl::load`); the buffer has cells *
        // cells numbers, and the shader is told *cells*.
        unsafe { (more.glDispatchCompute)(across, down, 1) };
        // SAFETY: the context is current on this thread (`Gl::load`).
        unsafe { (more.glMemoryBarrier)(STORAGE_BARRIER) };
    }

    pub fn forget(&mut self, gl: &Gl) {
        gl.glDeleteProgram(self.program.id);
        gl.deletes_buffer(self.buffer);
    }
}
