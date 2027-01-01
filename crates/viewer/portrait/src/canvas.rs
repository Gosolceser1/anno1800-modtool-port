//! Draws a loaded portrait into an off-screen picture, with whatever OpenGL context is current.
use std::ffi::c_void;

use anno_render::finish::{self, Finish};
use anno_render::gl::{
    CLAMP_TO_EDGE, COLOR_PLACE, FRAMEBUFFER, FRAMEBUFFER_BINDING, FRAMEBUFFER_COMPLETE, NEAREST,
    RGBA, RGBA8, TEXTURE_2D, TEXTURE_MAG_FILTER, TEXTURE_MIN_FILTER, UNSIGNED_BYTE, WRAP_S, WRAP_T,
};
use anno_render::light;
use anno_render::looks::{Looks, Shared};
use anno_render::matrix::{Matrix, times};
use anno_render::renderer::{Frame, Renderer};
use anno_render::scene::{Corners, Settings, Stream};
use anno_render::studio::Studio;

use crate::Portrait;

/// The camera's whole angle from bottom to top, in radians.
const FIELD: f64 = std::f64::consts::FRAC_PI_4;
/// The name of the studio light; it needs no file of the game.
const WORLD: &str = "Forest";
/// The most samples of a pixel that are asked of the card to smooth the edges.
const SMOOTHEST: i32 = 4;

/// The picture that the finished scene is put into, to be read back.
#[derive(Default)]
struct Target {
    frame: u32,
    texture: u32,
    size: [i32; 2],
}

/// What is on the graphics card to draw one portrait. It belongs to the context that was current
/// when it was made, and has to be used on that context's thread.
pub struct Canvas {
    renderer: Renderer,
    looks: Looks,
    finish: Finish,
    target: Target,
    studio: Studio,
    /// The portrait that was taken last: whether it has bones, how many, and its corners.
    skinned: bool,
    bones: usize,
    bounds: [[f64; 3]; 2],
    /// The colour behind the portrait.
    pub background: [f32; 3],
    /// How far the camera goes around the portrait, in radians; 0: it looks from the front.
    pub yaw: f64,
    /// How much of the picture's height the portrait fills.
    pub fill: f64,
}

impl Canvas {
    /// # Safety
    /// *find* gives the OpenGL functions of the context that is current, and that context stays
    /// current on this thread as long as the canvas is used (`context::find` with
    /// `context::Hidden`, or the caller's own).
    pub unsafe fn new(find: &dyn Fn(&str) -> *const c_void) -> Result<Self, String> {
        // SAFETY: the caller holds what the renderer asks for.
        let renderer = unsafe { Renderer::new(find) }?;
        let looks = Looks::new(renderer.gl(), None).ok_or("the card has no room for a texture")?;
        let finish = Finish::new(renderer.gl());
        let studio = Studio::named(WORLD).ok_or("the studio light is not there")?;
        Ok(Self {
            renderer,
            looks,
            finish,
            target: Target::default(),
            studio,
            skinned: false,
            bones: 0,
            bounds: [[-1.0; 3], [1.0; 3]],
            background: [0.16, 0.17, 0.19],
            yaw: 0.0,
            fill: 0.9,
        })
    }

    /// Put the meshes and textures of the *portrait* on the card, in place of what was there.
    /// Textures that cannot be used are named in the result; the portrait is drawn without them.
    pub fn take(&mut self, portrait: &Portrait) -> Result<Vec<String>, String> {
        let gl = self.renderer.gl();
        self.looks.textures.forget(gl);
        let sharp = portrait.rules.sharpness.map(|own| own as f32);
        self.looks = Looks::new(gl, sharp).ok_or("the card has no room for a texture")?;
        let shared = Shared {
            waters: &portrait.waters,
            rules: &portrait.rules,
            rooms: None,
            has_stone: false,
        };
        let read = |name: &str| portrait.pictures.get(&name.to_lowercase());
        let materials: Vec<_> =
            portrait.looks.iter().map(|own| self.looks.material(gl, own, &shared, read)).collect();
        let stream = Stream {
            numbers: &portrait.more,
            attributes: &[(10, 4), (11, 4), (12, 4), (13, 4), (14, 4), (15, 4)],
        };
        let more = if portrait.more.is_empty() { &[][..] } else { std::slice::from_ref(&stream) };
        let corners = Corners {
            skinned: true,
            numbers: &portrait.numbers,
            first_like: &portrait.first_like,
            more,
            copies: &[],
        };
        self.renderer.model(&corners, portrait.blocks.clone(), materials)?;
        self.renderer.has_skin(portrait.rules.skin.clone());
        (self.skinned, self.bones) = (true, portrait.bone_count());
        self.bounds = portrait.bounds;
        Ok(std::mem::take(&mut self.looks.left_out))
    }

    /// The camera for a picture of that *size*: projection and view. It looks at the middle of the
    /// portrait from so far away that all of it is in the picture.
    pub fn camera(&self, [wide, high]: [u32; 2]) -> (Matrix, Matrix) {
        let [low, top] = self.bounds;
        let middle: [f64; 3] = std::array::from_fn(|axis| (low[axis] + top[axis]) / 2.0);
        let half: [f64; 3] = std::array::from_fn(|axis| (top[axis] - low[axis]) / 2.0);
        let (wide, high) = (f64::from(wide.max(1)), f64::from(high.max(1)));
        let tangent = (0.5 * FIELD).tan();
        // Far enough for its height, and for its width in a narrow picture; the depth comes on top.
        let across = half[0].max(half[2]);
        let needed = (half[1] / tangent).max(across * high / (tangent * wide));
        let distance = needed / self.fill.clamp(0.05, 1.0) + across;
        let radius = (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt();
        let near = (distance - radius * 1.5).max(distance * 0.02).max(0.001);
        let far = distance + radius * 4.0;
        let mut projection = [0.0; 16];
        projection[0] = high / (tangent * wide);
        projection[5] = 1.0 / tangent;
        projection[10] = (far + near) / (near - far);
        projection[11] = -1.0;
        projection[14] = 2.0 * far * near / (near - far);
        let shift = |[x, y, z]: [f64; 3]| {
            let mut own = anno_render::matrix::UNTURNED;
            own[12..15].copy_from_slice(&[x, y, z]);
            own
        };
        // A portrait of the game looks along -z, away from a camera that stands on +z.
        let (spin, turn) = (self.yaw + std::f64::consts::PI).sin_cos();
        #[rustfmt::skip]
        let about_y = [
            turn, 0.0, spin, 0.0,
            0.0, 1.0, 0.0, 0.0,
            -spin, 0.0, turn, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ];
        let model = shift(middle.map(|value| -value));
        (projection, times(&shift([0.0, 0.0, -distance]), &times(&about_y, &model)))
    }

    /// Draw the portrait that was taken, posed by *bones* (`Portrait::bones`), into a picture of
    /// that *size*. Gives its pixels as red, green, blue, alpha, row by row from the top.
    pub fn draw(&mut self, bones: &[[f32; 16]], size: [u32; 2]) -> Result<Vec<u8>, String> {
        let [wide, high] = size.map(|side| side.clamp(1, 16384) as i32);
        if self.skinned {
            if bones.len() != self.bones {
                return Err(format!("{} bones were given for {}", bones.len(), self.bones));
            }
            self.renderer.pose(bones);
        }
        let (projection, view) = self.camera(size);
        let light = self.studio.light(&view);
        let settings = light::settings(&projection, &view, &light, true);
        let frame = Frame { settings: &settings, scrolled: 0.0 };
        let mut before = 0;
        // SAFETY: the context is current on this thread (`new`); the driver writes one number.
        unsafe { (self.renderer.gl().glGetIntegerv)(FRAMEBUFFER_BINDING, &mut before) };
        self.ready([wide, high])?;
        let gl = self.renderer.gl();
        let samples = finish::samples(gl).find(|&own| own <= SMOOTHEST).unwrap_or(0);
        self.finish.begin(gl, [wide, high], samples)?;
        self.renderer.draw_solid(&frame)?;
        let middle = |block: &anno_render::scene::Block| block.middle;
        self.renderer.draw_blended(&frame, &view, middle, |_gl| Settings::new(), None)?;
        let gl = self.renderer.gl();
        self.finish.end(gl, self.target.frame, self.background, None, &light)?;
        let mut pixels = vec![0_u8; wide as usize * high as usize * 4];
        gl.glBindFramebuffer(FRAMEBUFFER, self.target.frame);
        // SAFETY: the context is current on this thread (`new`); `pixels` has four bytes for each
        // pixel of the picture, which is what the driver writes.
        unsafe {
            (gl.glReadPixels)(0, 0, wide, high, RGBA, UNSIGNED_BYTE, pixels.as_mut_ptr().cast());
        }
        gl.glBindFramebuffer(FRAMEBUFFER, before as u32);
        // OpenGL has the lowest row first.
        let row = wide as usize * 4;
        let mut found = Vec::with_capacity(pixels.len());
        pixels.chunks_exact(row).rev().for_each(|own| found.extend_from_slice(own));
        // The alpha is of no use to a caller: the background is already behind the portrait.
        found.chunks_exact_mut(4).for_each(|own| own[3] = 255);
        Ok(found)
    }

    /// Make the picture to read back from that *size*, if it is not.
    fn ready(&mut self, size: [i32; 2]) -> Result<(), String> {
        if self.target.size == size && self.target.frame != 0 {
            return Ok(());
        }
        let gl = self.renderer.gl();
        gl.deletes_frame(self.target.frame);
        gl.deletes_texture(self.target.texture);
        self.target = Target { size, ..Target::default() };
        gl.makes_texture(&mut self.target.texture);
        gl.glBindTexture(TEXTURE_2D, self.target.texture);
        // SAFETY: the context is current on this thread (`new`); null says that nothing is copied.
        unsafe {
            let nothing = std::ptr::null();
            (gl.glTexImage2D)(
                TEXTURE_2D,
                0,
                RGBA8,
                size[0],
                size[1],
                0,
                RGBA,
                UNSIGNED_BYTE,
                nothing,
            );
        }
        for (what, value) in [
            (TEXTURE_MIN_FILTER, NEAREST),
            (TEXTURE_MAG_FILTER, NEAREST),
            (WRAP_S, CLAMP_TO_EDGE),
            (WRAP_T, CLAMP_TO_EDGE),
        ] {
            gl.glTexParameteri(TEXTURE_2D, what, value);
        }
        gl.glBindTexture(TEXTURE_2D, 0);
        gl.makes_frame(&mut self.target.frame);
        gl.glBindFramebuffer(FRAMEBUFFER, self.target.frame);
        gl.glFramebufferTexture2D(FRAMEBUFFER, COLOR_PLACE, TEXTURE_2D, self.target.texture, 0);
        if gl.glCheckFramebufferStatus(FRAMEBUFFER) != FRAMEBUFFER_COMPLETE {
            return Err(format!(
                "the card makes no picture of {} by {} to draw to",
                size[0], size[1]
            ));
        }
        Ok(())
    }

    /// Give back what is on the card. The context has to be current still.
    pub fn forget(&mut self) {
        let gl = self.renderer.gl();
        gl.deletes_frame(self.target.frame);
        gl.deletes_texture(self.target.texture);
        self.target = Target::default();
        self.looks.textures.forget(gl);
        self.finish.forget(gl);
        self.renderer.forget();
    }
}
