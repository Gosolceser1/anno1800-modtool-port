//! The joints of all figures on the graphics card: "Compute Animations" of Anno 117 (0x1426254e0, `animation.fx`).
//!
//! In its order: the frames of the clips (`SampleCurves`), then the figures (`BlendBones`), groups of 32.
//! Left out: `StompMatrices` and `cLastBoneMatrices`. Only the movement of a pixel between two pictures reads them
//! (model_common.fxh, ghost.fx, functions_raytrace_model.fxh), which the viewer does not draw.
//! docs/anno117/engine/managers/ANNO117-OPTIMIZATION-MAP.md, 3.4.
use std::ffi::c_void;

use crate::bones::Bones;
use crate::gl::*;
use crate::program::{Begun, Program};
use crate::scene::Value;

const COMPUTE_SHADER: u32 = 0x91B9;
const STORAGE_BUFFER: u32 = 0x90D2;
const STORAGE_BARRIER: u32 = 0x2000;
const FETCH_BARRIER: u32 = 0x8;
const READ_WRITE: u32 = 0x88BA;
const STREAM: u32 = 0x88E0;
const GROUP: usize = 32; // numthreads
const SAMPLE: usize = 32; // bytes of a GPUSample
const NO_TRACK: u32 = u32::MAX;
/// Of Anno 1800: it adds nothing to the turn of the joint.
const NO_TURN: u32 = u32::MAX - 1;
const SAMPLES: &str = include_str!("../shaders/sample_curves.comp");
const BLENDS: &str = include_str!("../shaders/blend_bones.comp");
const UNPACKED: &str = include_str!("../shaders/unpacked.glsl");

/// What to do for one figure (`BlendCommand`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blend {
    pub clips: u32,
    pub first_joint: u32,
    /// 0: it stands still, and has one matrix.
    pub joints: u32,
    pub first_result: u32,
    pub first_sample: u32,
    pub object: u32,
    pub pad: [u32; 2],
}

/// Where one joint is in one clip (`SamplingCommand`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    key: u32,
    result: u32,
    frame: f32,
    weight: f32,
}

/// What the processor sends for a picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Orders {
    pub blends: Vec<Blend>,
    pub curves: Vec<Curve>,
    /// Of each figure, column by column; the fourth numbers are as `Bones::set` has them.
    pub worlds: Vec<[f32; 16]>,
}

impl Orders {
    /// A joint in a clip; *key*: its first frame, or, when the clip does not move it, whether it
    /// counts as one that is not turned (`Rule::Live`).
    pub fn curve(&mut self, key: Result<u32, bool>, frame: f32, weight: f32) {
        let result = self.curves.len() as u32;
        let key = key.unwrap_or_else(|is_unturned| if is_unturned { NO_TRACK } else { NO_TURN });
        self.curves.push(Curve { key, result, frame, weight });
    }

    /// What others have found goes behind it.
    pub fn joins(&mut self, others: Self) {
        let (curves, objects) = (self.curves.len() as u32, self.worlds.len() as u32);
        self.blends.extend(others.blends.into_iter().map(|own| Blend {
            first_sample: own.first_sample + curves,
            object: own.object + objects,
            ..own
        }));
        let curves =
            others.curves.into_iter().map(|own| Curve { result: own.result + curves, ..own });
        self.curves.extend(curves);
        self.worlds.extend(others.worlds);
    }
}

/// The functions of OpenGL 4.3, which not every driver has.
struct Compute {
    dispatch: unsafe extern "system" fn(u32, u32, u32),
    barrier: unsafe extern "system" fn(u32),
    image: unsafe extern "system" fn(u32, u32, i32, u8, i32, u32, u32),
}

impl Compute {
    /// # Safety
    /// As for `Gl::load`.
    unsafe fn load(find: Loader) -> Option<Self> {
        let names = ["glDispatchCompute", "glMemoryBarrier", "glBindImageTexture"];
        let [dispatch, barrier, image] = names.map(find);
        if [dispatch, barrier, image].iter().any(|own| own.is_null()) {
            return None;
        }
        // SAFETY: the driver's functions have these shapes: glcorearb.h.
        unsafe {
            Some(Self {
                dispatch: std::mem::transmute::<
                    *const c_void,
                    unsafe extern "system" fn(u32, u32, u32),
                >(dispatch),
                barrier: std::mem::transmute::<*const c_void, unsafe extern "system" fn(u32)>(
                    barrier,
                ),
                image: std::mem::transmute::<
                    *const c_void,
                    unsafe extern "system" fn(u32, u32, i32, u8, i32, u32, u32),
                >(image),
            })
        }
    }
}

/// By the numbers that the shaders bind them to.
#[derive(Clone, Copy)]
enum Buffer {
    Keys,
    Blends,
    Curves,
    Samples,
    Joints,
    Worlds,
}
const BUFFERS: usize = 6;
const LEAST: usize = 16; // bytes of a buffer

pub struct Poses {
    compute: Compute,
    programs: [Program; 2],
    buffers: [u32; BUFFERS],
}

impl Poses {
    /// *keys*: `Frames::keys`; *joints*: of all skeletons.
    ///
    /// # Safety
    /// As for `Gl::load`.
    pub unsafe fn new(
        gl: &Gl,
        find: Loader,
        keys: &[[u32; 4]],
        joints: &[[u32; 4]],
    ) -> Result<Self, String> {
        // SAFETY: the caller holds what `Gl::load` asks for.
        let compute = unsafe { Compute::load(find) }.ok_or("OpenGL has no compute shaders")?;
        let made = |text: &str| {
            let text = text.replace("//@ unpacked", UNPACKED);
            Begun::of(gl, &[(COMPUTE_SHADER, &text)]).done(gl)
        };
        let programs = [made(SAMPLES)?, made(BLENDS)?];
        let mut buffers = [0; BUFFERS];
        gl.makes_buffers(&mut buffers);
        let own = Self { compute, programs, buffers };
        // The last frame looks at the one behind it, with a share of 0.
        let keys: Vec<[u32; 4]> = keys.iter().copied().chain([[0; 4]]).collect();
        own.fill(gl, Buffer::Keys, &keys);
        own.fill(gl, Buffer::Joints, joints);
        Ok(own)
    }

    fn fill<T: Copy>(&self, gl: &Gl, which: Buffer, all: &[T]) {
        let bytes = size_of_val(all);
        if bytes >= LEAST {
            gl.glBindBuffer(STORAGE_BUFFER, self.buffers[which as usize]);
            gl.fills_buffer(STORAGE_BUFFER, all, STREAM);
        } else {
            self.room(gl, which, bytes);
            gl.fills_part(STORAGE_BUFFER, 0, all);
        }
    }

    /// A buffer is never empty: the drivers do not bind that.
    fn room(&self, gl: &Gl, which: Buffer, bytes: usize) {
        gl.glBindBuffer(STORAGE_BUFFER, self.buffers[which as usize]);
        gl.makes_room(STORAGE_BUFFER, bytes.max(LEAST), STREAM);
    }

    /// Make *count* matrices in the texture of the *bones*.
    pub fn run(&mut self, gl: &Gl, orders: &Orders, bones: &mut Bones, count: usize) {
        if orders.blends.is_empty() {
            return;
        }
        self.fill(gl, Buffer::Blends, &orders.blends);
        self.fill(gl, Buffer::Curves, &orders.curves);
        self.fill(gl, Buffer::Worlds, &orders.worlds);
        self.room(gl, Buffer::Samples, orders.curves.len() * SAMPLE);
        let texture = bones.room(gl, count);
        let counts = [orders.curves.len(), orders.blends.len()];
        for (at, &own) in self.buffers.iter().enumerate() {
            gl.glBindBufferBase(STORAGE_BUFFER, at as u32, own);
        }
        // SAFETY: the context is current on this thread (`Gl::load`); numbers only.
        unsafe { (self.compute.image)(0, texture, 0, 0, 0, READ_WRITE, RGBA32F as u32) };
        for ((program, count), barrier) in
            self.programs.iter_mut().zip(counts).zip([STORAGE_BARRIER, FETCH_BARRIER])
        {
            if count == 0 {
                continue;
            }
            gl.glUseProgram(program.id);
            program.set_one(gl, "u_commands", &Value::Ints(1, vec![count as i32]));
            // SAFETY: the context is current on this thread (`Gl::load`); the six buffers have
            // room for all commands (`fill`, `room`).
            unsafe { (self.compute.dispatch)(count.div_ceil(GROUP) as u32, 1, 1) };
            // SAFETY: the context is current on this thread (`Gl::load`).
            unsafe { (self.compute.barrier)(barrier) };
        }
        // SAFETY: the context is current on this thread (`Gl::load`); numbers only.
        unsafe { (self.compute.image)(0, 0, 0, 0, 0, READ_WRITE, RGBA32F as u32) };
        gl.glBindBuffer(STORAGE_BUFFER, 0);
    }

    pub fn forget(&mut self, gl: &Gl) {
        gl.deletes_buffers(&self.buffers);
        self.programs.iter().for_each(|own| gl.glDeleteProgram(own.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shares_of_the_helpers_follow_each_other() {
        let mut one = Orders::default();
        one.blends.push(Blend { clips: 1, joints: 2, ..Blend::default() });
        one.worlds.push([0.0; 16]);
        one.curve(Ok(7), 0.5, 1.0);
        one.curve(Err(true), 0.5, 1.0);
        let mut all = one.clone();
        all.joins(one);
        assert_eq!([all.blends[1].first_sample, all.blends[1].object], [2, 1]);
        assert_eq!((all.curves[3].key, all.curves[3].result), (NO_TRACK, 3));
        assert_eq!([size_of::<Blend>(), size_of::<Curve>()], [32, 16]); // 0x142527c62, 0x142527cb6
    }
}
