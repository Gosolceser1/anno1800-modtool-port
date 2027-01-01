//! The functions of OpenGL that drawing needs.
use std::ffi::{c_char, c_void};

pub const NONE: u32 = 0;
pub const LINES: u32 = 1;
pub const TRIANGLES: u32 = 4;
pub const TRIANGLE_STRIP: u32 = 5;
pub const DEPTH_BUFFER_BIT: u32 = 0x100;
pub const ALWAYS: u32 = 0x207;
pub const COLOR_BUFFER_BIT: u32 = 0x4000;
pub const RED: u32 = 0x1903;
pub const RGB: u32 = 0x1907;
pub const RGB9_E5: i32 = 0x8C3D;
pub const RGB8: i32 = 0x8051;
pub const RGB16F: i32 = 0x881B;
pub const RGB32F: i32 = 0x8815;
pub const TEXTURE_3D: u32 = 0x806F;
pub const WRAP_R: u32 = 0x8072;
pub const UNSIGNED_INT_5_9_9_9: u32 = 0x8C3E;
pub const BASE_LEVEL: u32 = 0x813C;
pub const R8: i32 = 0x8229;
pub const SWIZZLE_R: u32 = 0x8E42; // G, B and A follow
pub const LEQUAL: i32 = 0x203;
pub const VIEWPORT: u32 = 0xBA2;
pub const DEPTH_COMPONENT: u32 = 0x1902;
pub const DEPTH24: i32 = 0x81A6;
pub const COMPARE_MODE: u32 = 0x884C;
pub const COMPARE_FUNC: u32 = 0x884D;
pub const COMPARE_REF_TO_TEXTURE: i32 = 0x884E;
pub const FRAMEBUFFER_BINDING: u32 = 0x8CA6;
pub const FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;
pub const DEPTH_PLACE: u32 = 0x8D00;
pub const READ_FRAMEBUFFER: u32 = 0x8CA8;
pub const DRAW_FRAMEBUFFER: u32 = 0x8CA9;
pub const COLOR_PLACE: u32 = 0x8CE0;
pub const FRAMEBUFFER: u32 = 0x8D40;
pub const ONE: u32 = 1;
pub const LESS: u32 = 0x201;
pub const EQUAL: u32 = 0x202;
pub const DST_COLOR: u32 = 0x306;
pub const SRC_ALPHA: u32 = 0x302;
pub const ONE_MINUS_SRC_ALPHA: u32 = 0x303;
pub const ONE_MINUS_SRC1_ALPHA: u32 = 0x88FB;
pub const CULL_FACE: u32 = 0xB44;
pub const CLOCKWISE: u32 = 0x900; // GL_CW
pub const COUNTER_CLOCKWISE: u32 = 0x901;
pub const DEPTH_TEST: u32 = 0xB71;
pub const RASTERIZER_DISCARD: u32 = 0x8C89;
pub const BLEND: u32 = 0xBE2;
pub const TEXTURE_2D: u32 = 0xDE1;
pub const TEXTURE_2D_SAMPLES: u32 = 0x9100;
pub const MAX_SAMPLES: u32 = 0x8D57;
pub const RGBA: u32 = 0x1908;
pub const RG: u32 = 0x8227;
pub const NEAREST: i32 = 0x2600;
pub const LINEAR: i32 = 0x2601;
pub const LINEAR_MIPMAP_LINEAR: i32 = 0x2703;
pub const REPEAT: i32 = 0x2901;
pub const CLAMP_TO_EDGE: i32 = 0x812F;
pub const WRAP_S: u32 = 0x2802;
pub const WRAP_T: u32 = 0x2803;
pub const MAX_LEVEL: u32 = 0x813D;
pub const UNPACK_ALIGNMENT: u32 = 0xCF5;
pub const ANISOTROPY: u32 = 0x84FE;
pub const MAX_ANISOTROPY: u32 = 0x84FF;
pub const RGBA8: i32 = 0x8058;
pub const RGBA16F: i32 = 0x881A;
pub const RGB10_A2: i32 = 0x8059;
pub const R11F_G11F_B10F: i32 = 0x8C3A;
pub const R16F: i32 = 0x822D;
pub const RG16F: i32 = 0x822F;
pub const HALF_FLOAT: u32 = 0x140B;
pub const TEXTURE_MAG_FILTER: u32 = 0x2800;
pub const TEXTURE_MIN_FILTER: u32 = 0x2801;
pub const POLYGON_OFFSET_FILL: u32 = 0x8037;
pub const POLYGON_OFFSET_LINE: u32 = 0x2A02;
pub const FRONT_AND_BACK: u32 = 0x0408;
pub const LINE: u32 = 0x1B01;
pub const FILL: u32 = 0x1B02;
pub const RGBA32F: i32 = 0x8814;
pub const R32F: i32 = 0x822E;
pub const UNSIGNED_BYTE: u32 = 0x1401;
pub const UNSIGNED_INT: u32 = 0x1405;
pub const FLOAT: u32 = 0x1406;
pub const TEXTURE0: u32 = 0x84C0;
pub const ARRAY_BUFFER: u32 = 0x8892;
pub const ELEMENT_BUFFER: u32 = 0x8893;
pub const STORAGE_BUFFER: u32 = 0x90D2;
pub const INDIRECT_BUFFER: u32 = 0x8F3F;
pub const PARAMETER_BUFFER: u32 = 0x80EE;
pub const STATIC_DRAW: u32 = 0x88E4;
pub const STREAM_DRAW: u32 = 0x88E0;
pub const STREAM_READ: u32 = 0x88E1;
pub const PIXEL_PACK_BUFFER: u32 = 0x88EB;
pub const COMMANDS_COMPLETE: u32 = 0x9117;
pub const ALREADY_SIGNALED: u32 = 0x911A;
pub const CONDITION_SATISFIED: u32 = 0x911C;
pub const FRAGMENT_SHADER: u32 = 0x8B30;
pub const VERTEX_SHADER: u32 = 0x8B31;
pub const COMPILE_STATUS: u32 = 0x8B81;
pub const LINK_STATUS: u32 = 0x8B82;
/// KHR_parallel_shader_compile: whether the driver is through with a program.
pub const COMPLETION_STATUS: u32 = 0x91B1;
pub const ACTIVE_UNIFORMS: u32 = 0x8B86;

/// Where the driver has the function of that name; null: it has none.
pub type Loader<'a> = &'a dyn Fn(&str) -> *const c_void;

macro_rules! functions {
    ($($name:ident($($own:ident: $kind:ty),*) $(-> $gives:ty)?;)*) => {
        #[allow(non_snake_case)]
        pub struct Gl { $(pub $name: unsafe extern "system" fn($($kind),*) $(-> $gives)?,)* }

        impl Gl {
            /// All functions, or the name of the first that is missing.
            ///
            /// # Safety
            /// *find* gives the functions of the context that is current, and it stays current
            /// in this thread while they are used.
            pub unsafe fn load(find: Loader) -> Result<Self, String> {
                Ok(Self { $($name: {
                    let there = find(stringify!($name));
                    if there.is_null() {
                        return Err(format!("OpenGL has no {}", stringify!($name)));
                    }
                    // SAFETY: the driver's function has this shape: glcorearb.h.
                    unsafe { std::mem::transmute::<
                        *const c_void, unsafe extern "system" fn($($kind),*) $(-> $gives)?>(there) }
                },)* })
            }
        }
    };
}

functions! {
    glActiveTexture(unit: u32);
    glAttachShader(program: u32, shader: u32);
    glBindBuffer(kind: u32, buffer: u32);
    glBindBufferBase(kind: u32, place: u32, buffer: u32);
    glBindFramebuffer(kind: u32, buffer: u32);
    glBindTexture(kind: u32, texture: u32);
    glBindVertexArray(array: u32);
    glBlendFuncSeparate(from: u32, onto: u32, from_alpha: u32, onto_alpha: u32);
    glBlitFramebuffer(left: i32, low: i32, right: i32, high: i32, to_left: i32, to_low: i32,
        to_right: i32, to_high: i32, what: u32, how: u32);
    glBufferData(kind: u32, bytes: isize, data: *const c_void, how: u32);
    glBufferSubData(kind: u32, from: isize, bytes: isize, data: *const c_void);
    glCheckFramebufferStatus(kind: u32) -> u32;
    glClear(what: u32);
    glClearColor(red: f32, green: f32, blue: f32, cover: f32);
    glClientWaitSync(fence: *const c_void, how: u32, nanoseconds: u64) -> u32;
    glCompileShader(shader: u32);
    glCompressedTexImage2D(kind: u32, level: i32, inside: u32, across: i32, down: i32, edge: i32,
        bytes: i32, blocks: *const c_void);
    glCompressedTexImage3D(kind: u32, level: i32, inside: u32, across: i32, down: i32, deep: i32,
        edge: i32, bytes: i32, blocks: *const c_void);
    glCreateProgram() -> u32;
    glCreateShader(kind: u32) -> u32;
    glDeleteBuffers(count: i32, buffers: *const u32);
    glDeleteFramebuffers(count: i32, buffers: *const u32);
    glDeleteProgram(program: u32);
    glDeleteShader(shader: u32);
    glDeleteSync(fence: *const c_void);
    glDeleteTextures(count: i32, textures: *const u32);
    glDeleteVertexArrays(count: i32, arrays: *const u32);
    glDepthFunc(how: u32);
    glDepthMask(on: u8);
    glDisable(what: u32);
    glDrawArrays(how: u32, first: i32, count: i32);
    glDrawArraysInstanced(how: u32, first: i32, count: i32, copies: i32);
    glDrawArraysInstancedBaseInstance(how: u32, first: i32, count: i32, copies: i32, from: u32);
    glDrawBuffer(which: u32);
    glDrawBuffers(count: i32, places: *const u32);
    glFrontFace(way: u32);
    glClearDepth(depth: f64);
    glScissor(x: i32, y: i32, wide: i32, high: i32);
    glColorMaski(which: u32, red: u8, green: u8, blue: u8, alpha: u8);
    glPatchParameteri(what: u32, value: i32);
    glGenSamplers(count: i32, samplers: *mut u32);
    glDeleteSamplers(count: i32, samplers: *const u32);
    glPixelStorei(what: u32, value: i32);
    glSamplerParameteri(sampler: u32, what: u32, value: i32);
    glBindSampler(unit: u32, sampler: u32);
    glDrawElements(how: u32, count: i32, kind: u32, first: *const c_void);
    glDrawElementsInstancedBaseInstance(how: u32, count: i32, kind: u32, first: *const c_void,
        copies: i32, from: u32);
    glEnable(what: u32);
    glEnableVertexAttribArray(number: u32);
    glFenceSync(when: u32, how: u32) -> *const c_void;
    glFlush();
    glFramebufferTexture2D(kind: u32, place: u32, what: u32, texture: u32, level: i32);
    glFramebufferTextureLayer(kind: u32, place: u32, texture: u32, level: i32, layer: i32);
    glGenBuffers(count: i32, found: *mut u32);
    glGenFramebuffers(count: i32, found: *mut u32);
    glGenTextures(count: i32, found: *mut u32);
    glGenVertexArrays(count: i32, found: *mut u32);
    glGenerateMipmap(kind: u32);
    glGetActiveUniform(program: u32, number: u32, room: i32, length: *mut i32, size: *mut i32,
        kind: *mut u32, name: *mut c_char);
    glGetBufferSubData(kind: u32, from: isize, bytes: isize, found: *mut c_void);
    glGetFloatv(what: u32, found: *mut f32);
    glGetIntegerv(what: u32, found: *mut i32);
    glGetProgramInfoLog(program: u32, room: i32, length: *mut i32, text: *mut c_char);
    glGetProgramiv(program: u32, what: u32, found: *mut i32);
    glGetShaderInfoLog(shader: u32, room: i32, length: *mut i32, text: *mut c_char);
    glGetShaderiv(shader: u32, what: u32, found: *mut i32);
    glGetUniformBlockIndex(program: u32, name: *const c_char) -> u32;
    glGetUniformLocation(program: u32, name: *const c_char) -> i32;
    glLinkProgram(program: u32);
    glMultiDrawElements(how: u32, counts: *const i32, kind: u32, firsts: *const *const c_void,
        many: i32);
    glPolygonMode(faces: u32, how: u32);
    glPolygonOffset(slope: f32, steps: f32);
    glReadBuffer(which: u32);
    glReadPixels(x: i32, y: i32, across: i32, down: i32, form: u32, numbers: u32,
        pixels: *mut c_void);
    glShaderSource(shader: u32, count: i32, texts: *const *const c_char, lengths: *const i32);
    glTexImage2D(kind: u32, level: i32, inside: i32, across: i32, down: i32, edge: i32, form: u32,
        numbers: u32, pixels: *const c_void);
    glTexImage3D(kind: u32, level: i32, inside: i32, across: i32, down: i32, deep: i32,
        edge: i32, given: u32, sort: u32, data: *const c_void);
    glTexImage2DMultisample(kind: u32, samples: i32, inside: u32, across: i32, down: i32,
        same_places: u8);
    glTexParameterf(kind: u32, what: u32, value: f32);
    glTexParameteri(kind: u32, what: u32, value: i32);
    glTexSubImage2D(kind: u32, level: i32, x: i32, y: i32, across: i32, down: i32, form: u32,
        numbers: u32, pixels: *const c_void);
    glUniform1fv(place: i32, count: i32, values: *const f32);
    glUniform1iv(place: i32, count: i32, values: *const i32);
    glUniform2fv(place: i32, count: i32, values: *const f32);
    glUniform2iv(place: i32, count: i32, values: *const i32);
    glUniform3fv(place: i32, count: i32, values: *const f32);
    glUniform3iv(place: i32, count: i32, values: *const i32);
    glUniform4fv(place: i32, count: i32, values: *const f32);
    glUniform4uiv(place: i32, count: i32, values: *const u32);
    glUniformMatrix3fv(place: i32, count: i32, turned: u8, values: *const f32);
    glUniformMatrix4fv(place: i32, count: i32, turned: u8, values: *const f32);
    glUniformBlockBinding(program: u32, block: u32, place: u32);
    glUseProgram(program: u32);
    glVertexAttrib4f(number: u32, x: f32, y: f32, z: f32, w: f32);
    glVertexAttribDivisor(number: u32, copies: u32);
    glVertexAttribPointer(
        number: u32, parts: i32, kind: u32, even: u8, step: i32, at: *const c_void);
    glViewport(x: i32, y: i32, across: i32, down: i32);
}

/// The calls that anybody may make: they take numbers and no pointer, and the driver answers a wrong one
/// with an error and does nothing. They have the names of the functions, so `gl.glClear(..)` is such a
/// call, and `(gl.glReadPixels)(..)` one whose maker has to say why it is sound.
/// Drawing is not among them: it reads the buffers as far as it is told to.
macro_rules! plain {
    ($($name:ident($($own:ident: $kind:ty),*) $(-> $gives:ty)?;)*) => {
        #[allow(non_snake_case, clippy::too_many_arguments)]
        impl Gl {
            $(pub fn $name(&self, $($own: $kind),*) $(-> $gives)? {
                // SAFETY: who called `load` promised that the context of these functions is current on
                // this thread while they are used; no pointer is handed over.
                unsafe { (self.$name)($($own),*) }
            })*
        }
    };
}

plain! {
    glActiveTexture(unit: u32);
    glAttachShader(program: u32, shader: u32);
    glBindBuffer(kind: u32, buffer: u32);
    glBindBufferBase(kind: u32, place: u32, buffer: u32);
    glBindFramebuffer(kind: u32, buffer: u32);
    glBindTexture(kind: u32, texture: u32);
    glBindVertexArray(array: u32);
    glBlendFuncSeparate(from: u32, onto: u32, from_alpha: u32, onto_alpha: u32);
    glBlitFramebuffer(left: i32, low: i32, right: i32, high: i32, to_left: i32, to_low: i32,
        to_right: i32, to_high: i32, what: u32, how: u32);
    glCheckFramebufferStatus(kind: u32) -> u32;
    glClear(what: u32);
    glClearColor(red: f32, green: f32, blue: f32, cover: f32);
    glCompileShader(shader: u32);
    glCreateProgram() -> u32;
    glCreateShader(kind: u32) -> u32;
    glDeleteProgram(program: u32);
    glDeleteShader(shader: u32);
    glDepthFunc(how: u32);
    glDepthMask(on: u8);
    glDisable(what: u32);
    glDrawBuffer(which: u32);
    glFrontFace(way: u32);
    glClearDepth(depth: f64);
    glScissor(x: i32, y: i32, wide: i32, high: i32);
    glColorMaski(which: u32, red: u8, green: u8, blue: u8, alpha: u8);
    glPatchParameteri(what: u32, value: i32);
    glPixelStorei(what: u32, value: i32);
    glSamplerParameteri(sampler: u32, what: u32, value: i32);
    glBindSampler(unit: u32, sampler: u32);
    glEnable(what: u32);
    glEnableVertexAttribArray(number: u32);
    glFlush();
    glFramebufferTexture2D(kind: u32, place: u32, what: u32, texture: u32, level: i32);
    glFramebufferTextureLayer(kind: u32, place: u32, texture: u32, level: i32, layer: i32);
    glGenerateMipmap(kind: u32);
    glLinkProgram(program: u32);
    glPolygonMode(faces: u32, how: u32);
    glPolygonOffset(slope: f32, steps: f32);
    glReadBuffer(which: u32);
    glTexImage2DMultisample(kind: u32, samples: i32, inside: u32, across: i32, down: i32,
        same_places: u8);
    glTexParameterf(kind: u32, what: u32, value: f32);
    glTexParameteri(kind: u32, what: u32, value: i32);
    glUniformBlockBinding(program: u32, block: u32, place: u32);
    glUseProgram(program: u32);
    glVertexAttrib4f(number: u32, x: f32, y: f32, z: f32, w: f32);
    glVertexAttribDivisor(number: u32, copies: u32);
    glViewport(x: i32, y: i32, across: i32, down: i32);
}

/// What the driver gives names to: made and deleted one at a time, or as many as a list has room for.
macro_rules! named {
    ($($gen:ident, $delete:ident, $makes:ident, $makes_all:ident, $deletes:ident, $deletes_all:ident;)*) => {
        impl Gl {
            $(pub fn $makes(&self, into: &mut u32) {
                self.$makes_all(std::slice::from_mut(into));
            }

            pub fn $makes_all(&self, into: &mut [u32]) {
                // SAFETY: the context is current on this thread (`load`); the driver writes as many names as
                // the list has places.
                unsafe { (self.$gen)(into.len() as i32, into.as_mut_ptr()) }
            }

            /// 0 is no name: nothing is done for it.
            pub fn $deletes(&self, own: u32) {
                self.$deletes_all(&[own]);
            }

            pub fn $deletes_all(&self, own: &[u32]) {
                // SAFETY: the context is current on this thread (`load`); the driver reads as many names as
                // the list has.
                unsafe { (self.$delete)(own.len() as i32, own.as_ptr()) }
            })*
        }
    };
}

named! {
    glGenTextures, glDeleteTextures, makes_texture, makes_textures, deletes_texture, deletes_textures;
    glGenBuffers, glDeleteBuffers, makes_buffer, makes_buffers, deletes_buffer, deletes_buffers;
    glGenVertexArrays, glDeleteVertexArrays, makes_array, makes_arrays, deletes_array, deletes_arrays;
    glGenFramebuffers, glDeleteFramebuffers, makes_frame, makes_frames, deletes_frame, deletes_frames;
    glGenSamplers, glDeleteSamplers, makes_sampler, makes_samplers, deletes_sampler, deletes_samplers;
}

impl Gl {
    /// All of *own* into the buffer that is bound as that *kind*, in place of what it had.
    pub fn fills_buffer<T: Copy>(&self, kind: u32, own: &[T], how: u32) {
        let bytes = size_of_val(own) as isize;
        // SAFETY: the context is current on this thread (`load`); the driver copies as many bytes as the
        // list has before the call ends.
        unsafe { (self.glBufferData)(kind, bytes, own.as_ptr().cast(), how) }
    }

    /// So many *bytes* of room in the buffer that is bound as that *kind*; nobody knows what is in it.
    pub fn makes_room(&self, kind: u32, bytes: usize, how: u32) {
        // SAFETY: the context is current on this thread (`load`); null says that nothing is copied.
        unsafe { (self.glBufferData)(kind, bytes as isize, std::ptr::null(), how) }
    }

    /// *own* into the buffer that is bound as that *kind*, so many bytes *from* its begin. What has no room there is
    /// not taken: the driver says so and does nothing.
    pub fn fills_part<T: Copy>(&self, kind: u32, from: usize, own: &[T]) {
        let bytes = size_of_val(own) as isize;
        // SAFETY: the context is current on this thread (`load`); the driver copies as many bytes as the
        // list has before the call ends.
        unsafe { (self.glBufferSubData)(kind, from as isize, bytes, own.as_ptr().cast()) }
    }

    /// The attribute with that *number* of the vertex array that is bound: so many *parts*, each a float, from the
    /// *buffer*. A corner has *step* bytes there, and this begins *from* bytes after its first.
    pub fn reads_floats(&self, buffer: u32, number: u32, parts: i32, step: usize, from: usize) {
        if buffer == 0 {
            return;
        }
        self.glBindBuffer(ARRAY_BUFFER, buffer);
        self.glEnableVertexAttribArray(number);
        let from = std::ptr::without_provenance(from);
        // SAFETY: the context is current on this thread (`load`); with a buffer bound the pointer is a
        // place in that buffer, and nothing is read before something is drawn.
        unsafe { (self.glVertexAttribPointer)(number, parts, FLOAT, 0, step as i32, from) }
    }

    /// Draw into these pictures of the framebuffer that is bound.
    pub fn draws_into(&self, places: &[u32]) {
        // SAFETY: the context is current on this thread (`load`); the driver reads as many places as the
        // list has.
        unsafe { (self.glDrawBuffers)(places.len() as i32, places.as_ptr()) }
    }
}

/// Bytes of a texel that is handed over in that form.
fn bytes(given: u32, each: u32) -> usize {
    let parts = match given {
        RED | DEPTH_COMPONENT => 1,
        RG => 2,
        RGB => 3,
        _ => 4,
    };
    const BYTE: u32 = 0x1400;
    const SHORT: u32 = 0x1402;
    match each {
        BYTE | UNSIGNED_BYTE => parts,
        SHORT | HALF_FLOAT => 2 * parts,
        UNSIGNED_INT_5_9_9_9 => 4, // all parts together
        _ => 4 * parts,
    }
}

/// Whether a list of so many bytes *there* has all texels of a picture of that *size*; it tells when not.
fn is_whole(size: &[i32], given: u32, each: u32, there: usize) -> bool {
    let texels = size.iter().try_fold(1_usize, |all, &own| all.checked_mul(own.try_into().ok()?));
    let asked = texels.and_then(|own| own.checked_mul(bytes(given, each)));
    let whole = asked.is_some_and(|own| own <= there);
    if !whole {
        eprintln!("NOT DRAWN: a picture of {size:?} texels has only {there} bytes");
    }
    whole
}

/// Pictures for the texture that is bound as that *kind*. *form*: which colours are handed over, and
/// as what numbers. The rows follow each other without a gap. A list that is too short is not taken.
impl Gl {
    pub fn takes_flat<T: Copy>(
        &self,
        kind: u32,
        level: i32,
        kept: i32,
        [across, down]: [i32; 2],
        (given, each): (u32, u32),
        own: &[T],
    ) {
        if is_whole(&[across, down], given, each, size_of_val(own)) {
            let from = own.as_ptr().cast();
            self.glPixelStorei(UNPACK_ALIGNMENT, 1);
            // SAFETY: the context is current on this thread (`load`); `is_whole` has counted that the list
            // has all bytes that the driver reads, and the rows have no gap.
            unsafe { (self.glTexImage2D)(kind, level, kept, across, down, 0, given, each, from) }
            self.glPixelStorei(UNPACK_ALIGNMENT, 4);
        }
    }

    /// The same in place of what the picture had: from its corner on, its first size.
    pub fn takes_again<T: Copy>(
        &self,
        kind: u32,
        [across, down]: [i32; 2],
        (given, each): (u32, u32),
        own: &[T],
    ) {
        if is_whole(&[across, down], given, each, size_of_val(own)) {
            let from = own.as_ptr().cast();
            self.glPixelStorei(UNPACK_ALIGNMENT, 1);
            // SAFETY: as in `takes_flat`; what has no room in the texture the driver refuses.
            unsafe { (self.glTexSubImage2D)(kind, 0, 0, 0, across, down, given, each, from) }
            self.glPixelStorei(UNPACK_ALIGNMENT, 4);
        }
    }

    pub fn takes_deep<T: Copy>(
        &self,
        kind: u32,
        level: i32,
        kept: i32,
        [across, down, deep]: [i32; 3],
        (given, each): (u32, u32),
        own: &[T],
    ) {
        if is_whole(&[across, down, deep], given, each, size_of_val(own)) {
            let from = own.as_ptr().cast();
            self.glPixelStorei(UNPACK_ALIGNMENT, 1);
            // SAFETY: as in `takes_flat`, with the layers one behind the other.
            unsafe {
                (self.glTexImage3D)(kind, level, kept, across, down, deep, 0, given, each, from);
            }
            self.glPixelStorei(UNPACK_ALIGNMENT, 4);
        }
    }

    /// Room for a picture; nobody knows what is in it. *given*: which colours it has.
    pub fn has_flat(&self, kind: u32, level: i32, kept: i32, [across, down]: [i32; 2], given: u32) {
        let none = std::ptr::null();
        // SAFETY: the context is current on this thread (`load`); null says that nothing is copied.
        unsafe { (self.glTexImage2D)(kind, level, kept, across, down, 0, given, FLOAT, none) }
    }

    pub fn has_deep(&self, kind: u32, level: i32, kept: i32, size: [i32; 3], given: u32) {
        let ([across, down, deep], none) = (size, std::ptr::null());
        // SAFETY: the context is current on this thread (`load`); null says that nothing is copied.
        unsafe { (self.glTexImage3D)(kind, level, kept, across, down, deep, 0, given, FLOAT, none) }
    }

    /// The framebuffer that is drawn into now.
    pub fn bound_frame(&self) -> u32 {
        let mut own = 0;
        // SAFETY: the context is current on this thread (`load`); the driver writes one number here.
        unsafe { (self.glGetIntegerv)(FRAMEBUFFER_BINDING, &mut own) };
        own as u32
    }

    /// The part of it that is drawn into: its corner, its width and its height.
    pub fn bound_place(&self) -> [i32; 4] {
        let mut own = [0; 4];
        // SAFETY: the context is current on this thread (`load`); a viewport is four numbers.
        unsafe { (self.glGetIntegerv)(VIEWPORT, own.as_mut_ptr()) };
        own
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_with_too_few_bytes_is_not_taken() {
        assert!(is_whole(&[3, 2], RGBA, UNSIGNED_BYTE, 24));
        assert!(!is_whole(&[3, 2], RGBA, UNSIGNED_BYTE, 23));
        assert!(is_whole(&[5, 3], RED, UNSIGNED_BYTE, 15), "the rows have no gap");
        assert!(is_whole(&[2, 2, 2], RG, HALF_FLOAT, 32));
        assert!(is_whole(&[4, 1], RGB, UNSIGNED_INT_5_9_9_9, 16));
        assert!(!is_whole(&[2, 2], RGBA, FLOAT, 63));
        assert!(!is_whole(&[-1, 2], RGBA, FLOAT, 64));
        assert!(!is_whole(&[i32::MAX; 3], RGBA, FLOAT, 64));
    }
}
