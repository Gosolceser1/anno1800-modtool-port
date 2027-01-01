//! Pictures that are drawn into instead of the window.

use crate::gl::*;

/// Depth alone.
#[derive(Default)]
pub struct DepthTarget {
    pub buffer: u32,
    pub texture: u32,
    pub size: [i32; 2],
}

impl DepthTarget {
    /// Have it in this *size*. *compares*: shaders ask it whether something is nearer, and the
    /// card makes the edge smooth (cLinearClampCmpSampler). Err: the card has no room.
    pub fn ready(&mut self, gl: &Gl, size: [i32; 2], compares: bool) -> Result<(), String> {
        if self.buffer != 0 && self.size == size {
            return Ok(());
        }
        self.forget(gl);
        let smooth = if compares { LINEAR } else { NEAREST };
        let good = {
            gl.makes_texture(&mut self.texture);
            gl.glActiveTexture(TEXTURE0);
            gl.glBindTexture(TEXTURE_2D, self.texture);
            gl.has_flat(TEXTURE_2D, 0, DEPTH24, size, DEPTH_COMPONENT);
            for (what, value) in [
                (TEXTURE_MIN_FILTER, smooth),
                (TEXTURE_MAG_FILTER, smooth),
                (WRAP_S, CLAMP_TO_EDGE),
                (WRAP_T, CLAMP_TO_EDGE),
            ] {
                gl.glTexParameteri(TEXTURE_2D, what, value);
            }
            if compares {
                gl.glTexParameteri(TEXTURE_2D, COMPARE_MODE, COMPARE_REF_TO_TEXTURE);
                gl.glTexParameteri(TEXTURE_2D, COMPARE_FUNC, LEQUAL);
            }
            gl.makes_frame(&mut self.buffer);
            gl.glBindFramebuffer(FRAMEBUFFER, self.buffer);
            gl.glFramebufferTexture2D(FRAMEBUFFER, DEPTH_PLACE, TEXTURE_2D, self.texture, 0);
            gl.glDrawBuffer(NONE);
            gl.glReadBuffer(NONE);
            gl.glCheckFramebufferStatus(FRAMEBUFFER) == FRAMEBUFFER_COMPLETE
        };
        if good {
            self.size = size;
            return Ok(());
        }
        self.forget(gl);
        Err(format!("the card gives no depth picture of {size:?}"))
    }

    /// Draw into it from now on, with nothing in it.
    pub fn begin(&self, gl: &Gl) {
        gl.glBindFramebuffer(FRAMEBUFFER, self.buffer);
        gl.glViewport(0, 0, self.size[0], self.size[1]);
        gl.glEnable(DEPTH_TEST);
        gl.glDepthFunc(LESS);
        gl.glDepthMask(1);
        gl.glDisable(BLEND);
        gl.glClear(DEPTH_BUFFER_BIT);
    }

    pub fn forget(&mut self, gl: &Gl) {
        gl.deletes_frame(self.buffer);
        gl.deletes_texture(self.texture);
        *self = Self::default();
    }
}

/// Colours, several pictures of them at once if wanted, and their depth.
pub struct Target {
    format: i32,
    /// The second picture holds one number in one byte; shaders read it as alpha, with black.
    has_mark: bool,
    has_depth: bool,
    pub buffer: u32,
    pub colors: Vec<u32>,
    pub depth: u32,
    pub size: [i32; 2],
    /// 0: one colour a pixel; else so many, and shaders read it with `sampler2DMS`.
    pub samples: i32,
}

impl Target {
    pub fn new(format: i32, count: usize, has_depth: bool) -> Self {
        let colors = vec![0; count];
        Self {
            format,
            has_mark: false,
            has_depth,
            buffer: 0,
            colors,
            depth: 0,
            size: [0; 2],
            samples: 0,
        }
    }

    /// Two pictures: light, and a mark that is written as red and read as alpha. Mixed over what is
    /// there with red 1 it comes out as an alpha would.
    pub fn marked(format: i32, has_depth: bool) -> Self {
        Self { has_mark: true, ..Self::new(format, 2, has_depth) }
    }

    /// Have it in this *size*, with nothing certain in it. Err: the card has no room.
    pub fn ready(&mut self, gl: &Gl, size: [i32; 2], samples: i32) -> Result<(), String> {
        if self.buffer != 0 && self.size == size && self.samples == samples {
            return Ok(());
        }
        self.forget(gl);
        (self.size, self.samples) = (size, samples);
        let kind = self.kind();
        let good = {
            gl.makes_frame(&mut self.buffer);
            gl.glBindFramebuffer(FRAMEBUFFER, self.buffer);
            gl.glActiveTexture(TEXTURE0);
            gl.makes_textures(&mut self.colors);
            for (place, &texture) in (COLOR_PLACE..).zip(&self.colors) {
                let is_mark = self.has_mark && place > COLOR_PLACE;
                self.shape(gl, texture, if is_mark { R8 } else { self.format }, RGBA);
                for (what, from) in (SWIZZLE_R..).zip([NONE, NONE, NONE, RED]) {
                    if is_mark {
                        gl.glTexParameteri(kind, what, from as i32);
                    }
                }
                gl.glFramebufferTexture2D(FRAMEBUFFER, place, kind, texture, 0);
            }
            if self.has_depth {
                gl.makes_texture(&mut self.depth);
                self.shape(gl, self.depth, DEPTH24, DEPTH_COMPONENT);
                gl.glFramebufferTexture2D(FRAMEBUFFER, DEPTH_PLACE, kind, self.depth, 0);
            }
            gl.glCheckFramebufferStatus(FRAMEBUFFER) == FRAMEBUFFER_COMPLETE
        };
        if good {
            return Ok(());
        }
        self.forget(gl);
        Err(format!("the card gives no picture of {size:?} with {samples} samples"))
    }

    pub fn kind(&self) -> u32 {
        if self.samples > 0 { TEXTURE_2D_SAMPLES } else { TEXTURE_2D }
    }

    fn shape(&self, gl: &Gl, texture: u32, format: i32, given: u32) {
        let ([across, down], samples) = (self.size, self.samples);
        gl.glBindTexture(self.kind(), texture);
        if samples > 0 {
            let kind = TEXTURE_2D_SAMPLES;
            gl.glTexImage2DMultisample(kind, samples, format as u32, across, down, 1);
            return;
        }
        gl.has_flat(TEXTURE_2D, 0, format, self.size, given);
        for (what, value) in [
            (TEXTURE_MIN_FILTER, NEAREST),
            (TEXTURE_MAG_FILTER, NEAREST),
            (WRAP_S, CLAMP_TO_EDGE),
            (WRAP_T, CLAMP_TO_EDGE),
        ] {
            gl.glTexParameteri(TEXTURE_2D, what, value);
        }
    }

    /// Draw into the first *count* of its pictures from now on.
    pub fn begin(&self, gl: &Gl, count: usize) {
        let places: Vec<u32> = (0..count as u32).map(|at| COLOR_PLACE + at).collect();
        gl.glBindFramebuffer(FRAMEBUFFER, self.buffer);
        gl.draws_into(&places);
        gl.glViewport(0, 0, self.size[0], self.size[1]);
    }

    /// Copy the first picture into the framebuffer *into*, the average of its samples.
    pub fn copy(&self, gl: &Gl, into: u32) {
        let [across, down] = self.size;
        gl.glBindFramebuffer(READ_FRAMEBUFFER, self.buffer);
        gl.glReadBuffer(COLOR_PLACE);
        gl.glBindFramebuffer(DRAW_FRAMEBUFFER, into);
        let (what, how) = (COLOR_BUFFER_BIT, NEAREST as u32);
        gl.glBlitFramebuffer(0, 0, across, down, 0, 0, across, down, what, how);
        gl.glBindFramebuffer(FRAMEBUFFER, into);
    }

    /// Copy the depth into that of *into*, which has its size: one sample of each pixel.
    pub fn copy_depth(&self, gl: &Gl, into: &Target) {
        self.gives_depth(gl, into.buffer);
    }

    /// The same into the framebuffer with that number.
    pub fn gives_depth(&self, gl: &Gl, into: u32) {
        let [across, down] = self.size;
        let (what, how) = (DEPTH_BUFFER_BIT, NEAREST as u32);
        gl.glBindFramebuffer(READ_FRAMEBUFFER, self.buffer);
        gl.glBindFramebuffer(DRAW_FRAMEBUFFER, into);
        gl.glBlitFramebuffer(0, 0, across, down, 0, 0, across, down, what, how);
    }

    /// Average the samples of each of its pictures into the same one of *into*, which has their
    /// size.
    pub fn average(&self, gl: &Gl, into: &Target) {
        let [across, down] = self.size;
        for place in (COLOR_PLACE..).take(self.colors.len()) {
            gl.glBindFramebuffer(READ_FRAMEBUFFER, self.buffer);
            gl.glReadBuffer(place);
            gl.glBindFramebuffer(DRAW_FRAMEBUFFER, into.buffer);
            gl.draws_into(&[place]);
            let (what, how) = (COLOR_BUFFER_BIT, NEAREST as u32);
            gl.glBlitFramebuffer(0, 0, across, down, 0, 0, across, down, what, how);
        }
    }

    pub fn forget(&mut self, gl: &Gl) {
        gl.deletes_frame(self.buffer);
        gl.deletes_textures(&self.colors);
        gl.deletes_texture(self.depth);
        let has_mark = self.has_mark;
        *self = Self::new(self.format, self.colors.len(), self.has_depth);
        self.has_mark = has_mark;
    }
}

/// Do *draw*, which binds other framebuffers; afterwards the one of before is bound again.
pub fn beside<T>(gl: &Gl, draw: impl FnOnce() -> T) -> T {
    let before = Bound::now(gl);
    let done = draw();
    before.again(gl);
    done
}

/// The framebuffer that is bound, and its viewport.
pub struct Bound {
    buffer: u32,
    pub place: [i32; 4],
}

impl Bound {
    pub fn now(gl: &Gl) -> Self {
        Self { buffer: gl.bound_frame(), place: gl.bound_place() }
    }

    pub fn again(&self, gl: &Gl) {
        let [x, y, across, down] = self.place;
        gl.glBindFramebuffer(FRAMEBUFFER, self.buffer);
        gl.glViewport(x, y, across, down);
    }
}
