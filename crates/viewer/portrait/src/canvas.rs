//! Draws a loaded portrait into an off-screen picture, with whatever OpenGL context is current.
use std::ffi::c_void;
use std::time::Instant;

use anno_render::finish::Extras;
use anno_render::finish::{self, Finish};
use anno_render::gl::{
    CLAMP_TO_EDGE, COLOR_PLACE, FRAMEBUFFER, FRAMEBUFFER_BINDING, FRAMEBUFFER_COMPLETE, NEAREST,
    PIXEL_PACK_BUFFER, RGBA, RGBA8, STREAM_READ, TEXTURE_2D, TEXTURE_MAG_FILTER,
    TEXTURE_MIN_FILTER, UNSIGNED_BYTE, WRAP_S, WRAP_T,
};
use anno_render::light::{self, Light, Model, side_of};
use anno_render::looks::{Looks, Shared};
use anno_render::matrix::{Matrix, look_along, times};
use anno_render::renderer::{Frame, Renderer};
use anno_render::scene::{Corners, Settings, Stream};
use anno_render::sky_cubes::SkyCubes;
use anno_render::studio::Studio;

use crate::Portrait;
use crate::cam::PortraitCam;
use crate::lighting::Lighting;

/// The camera's whole angle from bottom to top, in radians.
const FIELD: f64 = std::f64::consts::FRAC_PI_4;
/// The name of the studio light; it needs no file of the game.
const WORLD: &str = "Forest";
/// The most samples of a pixel that are asked of the card to smooth the edges.
const SMOOTHEST: i32 = 4;

/// `glFenceSync`: when the card has done all that was asked of it so far; `glClientWaitSync`: hand
/// it what is still waiting first.
const COMMANDS_COMPLETE: u32 = 0x9117;
const FLUSH_FIRST: u32 = 1;
/// The longest that the card is waited for when a draw is timed, in nanoseconds.
const PATIENCE: u64 = 5_000_000_000;

/// The seconds that the last `Canvas::draw` took.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spent {
    /// Drawing. With `Canvas::timed` until the card has done it, else only until it was told.
    pub draw: f64,
    /// Bringing the pixels back from the card. Without `Canvas::timed` the wait for the card is in
    /// here.
    pub read: f64,
}

/// The picture that the finished scene is put into, to be read back.
#[derive(Default)]
struct Target {
    frame: u32,
    texture: u32,
    size: [i32; 2],
    /// Where the card puts the pixels by itself when it has drawn them, and whether it was asked
    /// to (`ask`).
    buffer: u32,
    asked: bool,
}

/// What is on the graphics card to draw one portrait. It belongs to the context that was current
/// when it was made, and has to be used on that context's thread.
pub struct Canvas {
    renderer: Renderer,
    looks: Looks,
    finish: Finish,
    /// The second one is only for `start_cut_out`.
    targets: [Target; 2],
    /// Whether `start_cut_out` has drawn what `finish_cut_out` has not fetched yet.
    started: bool,
    studio: Studio,
    /// The light of the game and its sky that shines back, if one was taken (`lit`).
    light: Option<Light>,
    sky: Option<SkyCubes>,
    /// The portrait that was taken last: whether it has bones, how many, and its corners.
    skinned: bool,
    bones: usize,
    bounds: [[f64; 3]; 2],
    /// The game's camera; None: one that shows the whole portrait from the front.
    pub camera: Option<PortraitCam>,
    /// Whether the sun of the game's light turns with the camera, as in a session of the game.
    pub sun_follows: bool,
    /// The colour behind the portrait.
    pub background: [f32; 3],
    /// How far the camera goes around the portrait, in radians; 0: it looks from the front.
    pub yaw: f64,
    /// How much of the picture's height the portrait fills.
    pub fill: f64,
    /// How much nearer than the game's camera shows it: 1.3 cuts the picture 1.3 times tighter. The
    /// middle of the top edge stays where it is, so that no head or hat is cut off; the sides and
    /// the bottom come in. Only with a game's camera (`camera`).
    pub zoom: f64,
    /// The shape (width by height) of the picture that `zoom` and the game's camera are meant
    /// for. A picture of another shape then shows the same from top to bottom and more or less at
    /// its sides, so that a flat picture cuts no head off. None: the shape of the picture itself.
    pub shape: Option<f64>,
    /// Whether `draw` waits for the card before it reads the pixels, so that `spent` tells drawing
    /// and reading apart. It makes nothing faster or slower as a whole.
    pub timed: bool,
    /// How long the last `draw` took.
    pub spent: Spent,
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
            targets: Default::default(),
            started: false,
            studio,
            light: None,
            sky: None,
            camera: None,
            sun_follows: false,
            skinned: false,
            bones: 0,
            bounds: [[-1.0; 3], [1.0; 3]],
            background: [0.16, 0.17, 0.19],
            yaw: 0.0,
            fill: 0.9,
            zoom: 1.0,
            shape: None,
            timed: false,
            spent: Spent::default(),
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
        self.renderer.surface_shader = Some(portrait.surface.clone());
        self.renderer.model(&corners, portrait.blocks.clone(), materials)?;
        self.renderer.has_skin(portrait.rules.skin.clone());
        (self.skinned, self.bones) = (true, portrait.bone_count());
        self.bounds = portrait.bounds;
        Ok(std::mem::take(&mut self.looks.left_out))
    }

    /// Show the portrait in that light of the game from now on; None: in the studio's again.
    pub fn lit(&mut self, lighting: Option<&Lighting>) {
        let gl = self.renderer.gl();
        if let Some(mut sky) = self.sky.take() {
            sky.forget(gl);
        }
        self.light = lighting.map(|own| own.light.clone());
        self.sky = lighting.and_then(|own| Some(SkyCubes::new(gl, own.environment.as_ref()?)));
        let extras = lighting.map(|own| Extras {
            model: Model::Anno1800,
            curves: own.curves.clone(),
            table: own.table.as_ref(),
            bloom: None,
            dirt: None,
            sharpen: None,
            air: None,
            flare: None,
            eye: None,
        });
        self.finish.take(gl, extras);
    }

    /// The camera for a picture of that *size*: projection and view. The game's camera if one is
    /// set (`camera`); else one that looks at the middle of the portrait from so far away that
    /// all of it is in the picture.
    pub fn matrices(&self, [wide, high]: [u32; 2]) -> (Matrix, Matrix) {
        let [low, top] = self.bounds;
        let middle: [f64; 3] = std::array::from_fn(|axis| (low[axis] + top[axis]) / 2.0);
        let half: [f64; 3] = std::array::from_fn(|axis| (top[axis] - low[axis]) / 2.0);
        let radius = (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt();
        let (wide, high) = (f64::from(wide.max(1)), f64::from(high.max(1)));
        let shift = |[x, y, z]: [f64; 3]| {
            let mut own = anno_render::matrix::UNTURNED;
            own[12..15].copy_from_slice(&[x, y, z]);
            own
        };
        // *tangent*: of half the angle from the bottom of the picture to its top.
        let projection = |tangent: f64, distance: f64| {
            let near = (distance - radius * 2.0).max(distance * 0.02).max(0.001);
            let far = distance + radius * 4.0;
            let mut own = [0.0; 16];
            own[0] = high / (tangent * wide);
            own[5] = 1.0 / tangent;
            own[10] = (far + near) / (near - far);
            own[11] = -1.0;
            own[14] = 2.0 * far * near / (near - far);
            own
        };
        if let Some(camera) = &self.camera {
            // The scene is the game's with x mirrored, and so is its camera.
            let there = |[x, y, z]: [f64; 3]| [-x, y, z];
            let (from, at, up) = (there(camera.from), there(camera.at), there(camera.up));
            let way = std::array::from_fn(|axis| at[axis] - from[axis]);
            let view = times(&look_along(way, up), &shift(from.map(|value| -value)));
            let away: [f64; 3] = std::array::from_fn(|axis| middle[axis] - from[axis]);
            let distance = away.iter().map(|own| own * own).sum::<f64>().sqrt();
            // Its angle is the one from the left of the picture to its right.
            let zoom = self.zoom.clamp(0.01, 100.0);
            let shape = self.shape.filter(|own| *own > 0.0).unwrap_or(wide / high);
            let mut nearer = projection((0.5 * camera.fov).tan() / shape / zoom, distance);
            // Up by what the top edge would else lose.
            nearer[9] = zoom - 1.0;
            return (nearer, view);
        }
        let tangent = (0.5 * FIELD).tan();
        // Far enough for its height, and for its width in a narrow picture; the depth comes on top.
        let across = half[0].max(half[2]);
        let needed = (half[1] / tangent).max(across * high / (tangent * wide));
        let distance = needed / self.fill.clamp(0.05, 1.0) + across;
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
        let view = times(&shift([0.0, 0.0, -distance]), &times(&about_y, &model));
        (projection(tangent, distance), view)
    }

    /// Draw the portrait that was taken, posed by *bones* (`Portrait::bones`), into a picture of
    /// that *size*. Gives its pixels as red, green, blue, alpha, row by row from the top.
    pub fn draw(&mut self, bones: &[[f32; 16]], size: [u32; 2]) -> Result<Vec<u8>, String> {
        let begins = Instant::now();
        self.paint(bones, size, 0)?;
        let drawn = begins.elapsed().as_secs_f64();
        let found = self.fetch(0);
        self.spent = Spent { draw: drawn, read: begins.elapsed().as_secs_f64() - drawn };
        Ok(found)
    }

    /// Tell the card to draw the posed portrait into the picture *which*. The pixels are not
    /// waited for (but with `timed`): `fetch` brings them.
    fn paint(&mut self, bones: &[[f32; 16]], size: [u32; 2], which: usize) -> Result<(), String> {
        let [wide, high] = size.map(|side| side.clamp(1, 16384) as i32);
        if self.skinned {
            if bones.len() != self.bones {
                return Err(format!("{} bones were given for {}", bones.len(), self.bones));
            }
            self.renderer.pose(bones);
        }
        // What the card was asked to keep of the picture before is not this picture.
        self.targets[which].asked = false;
        let (projection, view) = self.matrices(size);
        // The sun of the game's sessions turns with the camera; that of a portrait stands still.
        let light = match &self.light {
            Some(own) if self.sun_follows => {
                own.goes_with(&view, side_of(&view)).unwrap_or_else(|| own.clone())
            }
            Some(own) => own.clone(),
            None => self.studio.light(&view),
        };
        let mut settings = light::settings(&projection, &view, &light, true);
        if let Some(sky) = &self.sky {
            sky.bind(self.renderer.gl());
        }
        let sky = self.sky.as_ref();
        settings.extend(sky.map_or_else(|| SkyCubes::default().settings(), SkyCubes::settings));
        let frame = Frame { settings: &settings, scrolled: 0.0 };
        let mut before = 0;
        // SAFETY: the context is current on this thread (`new`); the driver writes one number.
        unsafe { (self.renderer.gl().glGetIntegerv)(FRAMEBUFFER_BINDING, &mut before) };
        self.ready([wide, high], which)?;
        let gl = self.renderer.gl();
        let samples = finish::samples(gl).find(|&own| own <= SMOOTHEST).unwrap_or(0);
        self.finish.begin(gl, [wide, high], samples)?;
        self.renderer.draw_solid(&frame)?;
        let middle = |block: &anno_render::scene::Block| block.middle;
        self.renderer.draw_blended(&frame, &view, middle, |_gl| Settings::new(), None)?;
        let gl = self.renderer.gl();
        self.finish.end(gl, self.targets[which].frame, self.background, None, &light)?;
        if self.timed {
            // SAFETY: the context is current on this thread (`new`); the fence is made, waited for
            // and given back here, and a driver that makes none gives null, which the others take.
            unsafe {
                let fence = (gl.glFenceSync)(COMMANDS_COMPLETE, 0);
                (gl.glClientWaitSync)(fence, FLUSH_FIRST, PATIENCE);
                (gl.glDeleteSync)(fence);
            }
        }
        gl.glBindFramebuffer(FRAMEBUFFER, before as u32);
        Ok(())
    }

    /// Ask the card to put the pixels of the picture *which* into a buffer of its own as soon as
    /// it has drawn them. Nothing is waited for; `fetch` takes them out of that buffer.
    ///
    /// Reading a picture straight into the memory makes the driver ask the card and wait for its
    /// answer, and it keeps the processor busy while it waits, even when the picture is long
    /// finished: two such questions were most of what a frame of a live view cost.
    fn ask(&mut self, which: usize) {
        let gl = self.renderer.gl();
        let target = &mut self.targets[which];
        let [wide, high] = target.size;
        if target.buffer == 0 {
            gl.makes_buffer(&mut target.buffer);
            gl.glBindBuffer(PIXEL_PACK_BUFFER, target.buffer);
            gl.makes_room(PIXEL_PACK_BUFFER, wide as usize * high as usize * 4, STREAM_READ);
        }
        gl.glBindBuffer(PIXEL_PACK_BUFFER, target.buffer);
        let mut before = 0;
        // SAFETY: the context is current on this thread (`new`); the driver writes one number, and
        // null says that the pixels go to the begin of the buffer that is bound, which has four
        // bytes for each of them.
        unsafe {
            (gl.glGetIntegerv)(FRAMEBUFFER_BINDING, &mut before);
            gl.glBindFramebuffer(FRAMEBUFFER, target.frame);
            (gl.glReadPixels)(0, 0, wide, high, RGBA, UNSIGNED_BYTE, std::ptr::null_mut());
        }
        gl.glBindFramebuffer(FRAMEBUFFER, before as u32);
        gl.glBindBuffer(PIXEL_PACK_BUFFER, 0);
        target.asked = true;
    }

    /// Bring back the pixels of the picture *which*, row by row from the top. This waits until
    /// the card has drawn it.
    fn fetch(&mut self, which: usize) -> Vec<u8> {
        let gl = self.renderer.gl();
        let asked = std::mem::take(&mut self.targets[which].asked);
        let target = &self.targets[which];
        let [wide, high] = target.size;
        let mut pixels = vec![0_u8; wide as usize * high as usize * 4];
        let mut before = 0;
        if asked {
            gl.glBindBuffer(PIXEL_PACK_BUFFER, target.buffer);
            // SAFETY: the context is current on this thread (`new`); the buffer was made for this
            // picture (`ask`, `ready`), and `pixels` has room for all of it.
            unsafe {
                let bytes = pixels.len() as isize;
                (gl.glGetBufferSubData)(PIXEL_PACK_BUFFER, 0, bytes, pixels.as_mut_ptr().cast());
            }
            gl.glBindBuffer(PIXEL_PACK_BUFFER, 0);
        } else {
            // SAFETY: the context is current on this thread (`new`); the driver writes one
            // number, and `pixels` has four bytes for each pixel of the picture, which is what it
            // writes there.
            unsafe {
                (gl.glGetIntegerv)(FRAMEBUFFER_BINDING, &mut before);
                gl.glBindFramebuffer(FRAMEBUFFER, target.frame);
                let into = pixels.as_mut_ptr().cast();
                (gl.glReadPixels)(0, 0, wide, high, RGBA, UNSIGNED_BYTE, into);
            }
            gl.glBindFramebuffer(FRAMEBUFFER, before as u32);
        }
        // OpenGL has the lowest row first.
        let row = (wide as usize * 4).max(1);
        let mut found = Vec::with_capacity(pixels.len());
        pixels.chunks_exact(row).rev().for_each(|own| found.extend_from_slice(own));
        // The alpha is of no use to a caller: the background is already behind the portrait.
        found.as_chunks_mut::<4>().0.iter_mut().for_each(|own| own[3] = 255);
        found
    }

    /// The same picture without a background: where the portrait is not, the pixels are clear, and
    /// its edges and its glass let through what a caller puts behind them. The colours are not
    /// multiplied by the alpha.
    ///
    /// The drawing code itself has no alpha to give (its last step always writes an opaque pixel),
    /// so the portrait is drawn twice, before black and before white; what differs between the two
    /// pictures is background. That takes twice the time of `draw`.
    pub fn draw_cut_out(&mut self, bones: &[[f32; 16]], size: [u32; 2]) -> Result<Vec<u8>, String> {
        self.start_cut_out(bones, size)?;
        self.finish_cut_out().ok_or_else(|| "the card has no picture to give".to_owned())
    }

    /// The first half of `draw_cut_out`: tell the card to draw and to keep the pixels ready, and do
    /// not wait for it.
    ///
    /// Waiting is what costs: a driver keeps the processor busy until the card is done. A caller
    /// that draws a frame every so often (a live view) fetches each frame with `finish_cut_out`
    /// when the next one is due: the card has long finished it then, and nothing is waited for.
    pub fn start_cut_out(&mut self, bones: &[[f32; 16]], size: [u32; 2]) -> Result<(), String> {
        self.started = false;
        let kept = self.background;
        self.background = [0.0; 3];
        let dark = self.paint(bones, size, 0);
        self.background = [1.0; 3];
        let bright = self.paint(bones, size, 1);
        self.background = kept;
        dark.and(bright)?;
        self.ask(0);
        self.ask(1);
        self.renderer.gl().glFlush(); // or the card may not begin before it is asked for the pixels
        self.started = true;
        Ok(())
    }

    /// The second half of `draw_cut_out`: the picture that `start_cut_out` began, once.
    pub fn finish_cut_out(&mut self) -> Option<Vec<u8>> {
        if !std::mem::take(&mut self.started) {
            return None;
        }
        let (mut found, bright) = (self.fetch(0), self.fetch(1));
        for (own, bright) in found.as_chunks_mut::<4>().0.iter_mut().zip(bright.as_chunks::<4>().0)
        {
            *own = cut_out([own[0], own[1], own[2]], [bright[0], bright[1], bright[2]]);
        }
        Some(found)
    }

    /// Make the picture *which* to read back from that *size*, if it is not.
    fn ready(&mut self, size: [i32; 2], which: usize) -> Result<(), String> {
        if self.targets[which].size == size && self.targets[which].frame != 0 {
            return Ok(());
        }
        let gl = self.renderer.gl();
        gl.deletes_frame(self.targets[which].frame);
        gl.deletes_texture(self.targets[which].texture);
        gl.deletes_buffer(self.targets[which].buffer);
        self.targets[which] = Target { size, ..Target::default() };
        gl.makes_texture(&mut self.targets[which].texture);
        gl.glBindTexture(TEXTURE_2D, self.targets[which].texture);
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
        gl.makes_frame(&mut self.targets[which].frame);
        gl.glBindFramebuffer(FRAMEBUFFER, self.targets[which].frame);
        gl.glFramebufferTexture2D(
            FRAMEBUFFER,
            COLOR_PLACE,
            TEXTURE_2D,
            self.targets[which].texture,
            0,
        );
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
        for own in std::mem::take(&mut self.targets) {
            gl.deletes_frame(own.frame);
            gl.deletes_texture(own.texture);
            gl.deletes_buffer(own.buffer);
        }
        self.started = false;
        if let Some(mut sky) = self.sky.take() {
            sky.forget(gl);
        }
        self.looks.textures.forget(gl);
        self.finish.forget(gl);
        self.renderer.forget();
    }
}

/// One pixel without its background, from what it is before black (*dark*) and before white
/// (*bright*): before black it is colour times alpha, before white that plus what is left of white.
fn cut_out(dark: [u8; 3], bright: [u8; 3]) -> [u8; 4] {
    let through: i32 = (0..3).map(|at| i32::from(bright[at]) - i32::from(dark[at])).sum();
    let alpha = (255 - through.clamp(0, 765) / 3) as u32;
    if alpha == 0 {
        return [0; 4];
    }
    let whole = |own: u8| ((u32::from(own) * 255 + alpha / 2) / alpha).min(255) as u8;
    [whole(dark[0]), whole(dark[1]), whole(dark[2]), alpha as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_differs_before_black_and_white_is_background() {
        // Nothing of the portrait, all of it, and half of a pure red.
        assert_eq!(cut_out([0, 0, 0], [255, 255, 255]), [0, 0, 0, 0]);
        assert_eq!(cut_out([200, 100, 50], [200, 100, 50]), [200, 100, 50, 255]);
        assert_eq!(cut_out([128, 0, 0], [255, 127, 127]), [255, 0, 0, 128]);
    }
}
