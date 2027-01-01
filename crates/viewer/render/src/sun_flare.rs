//! Draws the lens flare of the sun of Anno 1800 with the shipped light.fx (vsSunLensFlare and
//! psSunLensFlare): 15 pieces of one picture on the line from the sun through the middle of the
//! screen (`SunFlare` has them from the exe). Light is added and no depth is asked; the shader
//! itself looks at nine places of the depth how much of the sun is hidden. This gives it what
//! 0x141e79df0 and 0x141e496a0 give it. By day only, behind the particles.
//!
//! Here nothing but the object can hide the sun: the game has hills and other houses. Past the edge
//! of the picture both take the depth of the edge.
use std::sync::Arc;

use anno_files::game::Game;
use anno_files::shader_text::ShaderText;
use anno_files::sun_flare_1800::SunFlare;

use crate::gl::*;
use crate::light::Light;
use crate::matrix::{Matrix, times};
use crate::program::Program;
use crate::scene::{Settings, Value};
use crate::textures::Textures;
use crate::volumes::{Camera, EFFECT, FUNCTIONS, begin, end, mirrored, shared};

const SCATTERING: &str = "data/shaders/include/constants_scattering.fxh";
/// The flare's own part of cbLight, one of cbCamera and one of cbScattering.
const ASKED: &str = "uniform vec4 cLensFlareConstants[30];
uniform mat4 cMtxLensRot;
uniform vec2 cSunSamplePos;
uniform float cLensFlareAlpha, cScatteringSunCosOuterAngle;
uniform vec4 cTimer, cFOV;
uniform vec3 cLgtDirectionUncapped;
";
const VERTEX: &str = "out VSOutSunLensFlare v_piece;
void main() {
    VSInSunLensFlare corner;
    corner.Position = vec2(gl_VertexID % 2, gl_VertexID / 2) * 2.0 - 1.0;
    VSOutSunLensFlare piece;
    vsSunLensFlare(corner, gl_InstanceID, piece);
    v_piece = piece;
    gl_Position = on_screen(piece.Position);
}
";
const FRAGMENT: &str = "in VSOutSunLensFlare v_piece;
layout(location = 0) out vec4 frag;
void main() {
    PSOutSunLensFlare light;
    psSunLensFlare(v_piece, light);
    frag = light.Color;
}
";
/// The clock begins again that often, as the numbers of a shader get coarse: this program's choice.
const HOUR: f64 = 3600.0;

/// The numbers, the text of its program and its picture, read with the game.
pub struct Flare {
    rules: SunFlare,
    texts: [String; 2],
    picture: Vec<u8>,
}

impl Flare {
    /// Err: what is NOT FOUND.
    pub fn read(game: &Game) -> Result<Arc<Self>, String> {
        let rules = SunFlare::read(game)?;
        let [effect, scattering] = [EFFECT, SCATTERING].map(|own| ShaderText::read(game, own));
        let texts =
            texts(&shared(game)?, &effect?, &scattering?, &ShaderText::read(game, FUNCTIONS)?)?;
        let picture = game.bytes(&shipped(&rules.picture))?;
        Ok(Arc::new(Self { rules, texts, picture }))
    }
}

/// The exe names the picture as it was painted; shipped is its largest size.
fn shipped(painted: &str) -> String {
    let name = painted.rsplit_once('.').map_or(painted, |(name, _)| name);
    format!("{name}_0.dds")
}

/// What its vertex and its pixel shader are.
fn texts(
    shared: &str,
    effect: &ShaderText,
    scattering: &ShaderText,
    functions: &ShaderText,
) -> Result<[String; 2], String> {
    let mut both = shared.to_owned();
    for name in ["ToFloat2", "GammaToLinear"] {
        both += &functions.function(name)?;
        both.push('\n');
    }
    both += ASKED;
    both += &effect.define("PIQUARTER")?;
    for name in ["SKY_SCATTERING_OPTIMIZATION_FACTOR_FLOAT", "SKY_SCATTERING_OPTIMIZATION_FACTOR"] {
        both += &scattering.define(name)?;
    }
    for part in ["VSIn", "VSOut", "PSOut"] {
        both += &effect.structure(&format!("{part}SunLensFlare"))?;
    }
    Ok([
        format!("{both}{}\n{VERTEX}", effect.function("vsSunLensFlare")?),
        format!("{both}{}\n{FRAGMENT}", effect.function("psSunLensFlare")?),
    ])
}

/// Where the sun stands on the screen, -1 to 1, and what is left of the flare there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stands {
    at: [f64; 2],
    left: f64,
}

/// None: it is behind the one who looks, or the flare has faded. *sun*: towards it.
fn stands(rules: &SunFlare, projection: &Matrix, view: &Matrix, sun: [f64; 3]) -> Option<Stands> {
    let ahead: f64 = (0..3).map(|k| -view[4 * k + 2] * sun[k]).sum();
    // An even view without a vanishing point has no sun in it.
    if ahead <= 0.0 || projection[15] != 0.0 {
        return None;
    }
    let both = times(projection, view);
    let row = |at: usize| {
        (0..3).map(|k| both[4 * k + at] * sun[k] * rules.far).sum::<f64>() + both[12 + at]
    };
    let deep = row(3);
    let at = [row(0) / deep, row(1) / deep];
    let gone = at.iter().map(|own| (own * 0.5).powi(2)).sum::<f64>().clamp(0.0, 1.0);
    let left = (1.0 - gone).powf(rules.power);
    (left > 0.0).then_some(Stands { at, left })
}

/// The same with the picture on the card.
pub struct Flares {
    own: Arc<Flare>,
    program: Option<Result<Program, ()>>,
    textures: Textures,
    picture: Option<u32>,
    array: u32,
}

impl Flares {
    pub fn new(own: Arc<Flare>) -> Self {
        Self { own, program: None, textures: Textures::default(), picture: None, array: 0 }
    }

    fn stands(&self, light: &Light, projection: &Matrix, view: &Matrix) -> Option<Stands> {
        let game = light.game.as_ref().filter(|own| own.is_day)?;
        stands(&self.own.rules, projection, view, game.uncapped_sun.map(f64::from))
    }

    /// Whether there is something of it in such a view.
    pub fn shows(&self, light: &Light, projection: &Matrix, view: &Matrix) -> bool {
        self.stands(light, projection, view).is_some() && !matches!(self.program, Some(Err(())))
    }

    /// Add it to the scene that is bound; *depth*: a copy of its depth, *seconds*: the clock.
    pub fn draw(
        &mut self,
        gl: &Gl,
        light: &Light,
        (projection, view): (&Matrix, &Matrix),
        depth: u32,
        seconds: f64,
    ) -> Result<(), String> {
        let Some(stands) = self.stands(light, projection, view) else { return Ok(()) };
        let mut wrong = None;
        if self.program.is_none() {
            self.picture = self.textures.shipped(gl, &self.own.picture);
            let made = match self.picture {
                Some(_) => Program::new(gl, &self.own.texts[0], &self.own.texts[1]),
                None => Err(format!("its picture {}", self.own.rules.picture)),
            };
            self.program = Some(made.map_err(|why| wrong = Some(why)));
        }
        if let Some(why) = wrong {
            return Err(format!("the flare of the sun: {why}"));
        }
        let (Some(Ok(program)), Some(picture)) = (&mut self.program, self.picture) else {
            return Ok(());
        };
        let Some(camera) = Camera::new(projection, view).settings(false) else { return Ok(()) };
        begin(gl, true);
        if self.array == 0 {
            gl.makes_array(&mut self.array);
        }
        gl.glUseProgram(program.id);
        gl.glActiveTexture(TEXTURE0 + 1);
        gl.glBindTexture(TEXTURE_2D, depth);
        gl.glActiveTexture(TEXTURE0);
        gl.glBindTexture(TEXTURE_2D, picture);
        for way in [WRAP_S, WRAP_T] {
            gl.glTexParameteri(TEXTURE_2D, way, CLAMP_TO_EDGE);
        }
        gl.glBindVertexArray(self.array);
        program.set(gl, &camera);
        let sun = light.game.as_ref().map_or([0.0; 3], |own| own.uncapped_sun.map(f64::from));
        program.set(gl, &asks(&self.own.rules, stands, projection, sun, seconds));
        let many = self.own.rules.pieces.len() as i32;
        // SAFETY: the context is current on this thread (`Gl::load`); the array that is bound has
        // no streams, the shader makes the corners from their numbers.
        unsafe { (gl.glDrawArraysInstanced)(TRIANGLE_STRIP, 0, 4, many) };
        end(gl);
        Ok(())
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.textures.forget(gl);
        if let Some(Ok(own)) = self.program.take() {
            gl.glDeleteProgram(own.id);
        }
        gl.deletes_array(self.array);
        (self.picture, self.array) = (None, 0);
    }
}

/// What its shaders ask beside the camera.
fn asks(
    rules: &SunFlare,
    Stands { at: [x, y], left }: Stands,
    projection: &Matrix,
    sun: [f64; 3],
    seconds: f64,
) -> Settings {
    // Each piece on its place of the line, and the two turned rows, as 0x141e79df0 stores them.
    let placed = rules.pieces.iter().flat_map(|own| {
        let mut own = *own;
        (own[4], own[5]) = (x as f32 * own[7], y as f32 * own[7]);
        own
    });
    let (sine, cosine) = y.atan2(-x).sin_cos();
    #[rustfmt::skip]
    let turned = [
        cosine, -sine, 0., 0.,
        sine, cosine, 0., 0.,
        0., 0., 1., 0.,
        0., 0., 0., 1.,
    ];
    let half = 1.0 / projection[5]; // the tangent of half the angle that one sees upwards
    let field = 2.0 * half.atan();
    let shines = mirrored(sun).map(|own| -own);
    let floats = |name: &str, own: &[f64]| {
        (name.to_owned(), Value::Floats(own.len() as u8, own.iter().map(|&at| at as f32).collect()))
    };
    vec![
        ("cLensFlareConstants".to_owned(), Value::Floats(4, placed.collect())),
        ("cMtxLensRot".to_owned(), Value::Matrices4(turned.map(|at| at as f32).to_vec())),
        floats("cSunSamplePos", &[0.5 * x + 0.5, 0.5 - 0.5 * y]),
        floats("cLensFlareAlpha", &[left]),
        floats("cScatteringSunCosOuterAngle", &[rules.outer.cos()]),
        floats("cTimer", &[seconds.rem_euclid(HOUR), 0.0, 0.0, 0.0]),
        floats("cFOV", &[field, 1.0 / field, half, 0.0]),
        floats("cLgtDirectionUncapped", &shines),
        ("u_picture".to_owned(), Value::Ints(1, vec![0])),
        ("u_depth".to_owned(), Value::Ints(1, vec![1])),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> SunFlare {
        let piece = [0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.5, -1.0];
        SunFlare { pieces: vec![piece], picture: String::new(), far: 1e6, power: 2.0, outer: 0.1 }
    }

    #[test]
    fn the_flare_goes_when_one_looks_away() {
        #[rustfmt::skip]
        let sees = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., -1., -1., 0., 0., -0.2, 0.];
        #[rustfmt::skip]
        let plain = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
        let at = |sun| stands(&rules(), &sees, &plain, sun);
        assert_eq!(at([0.0, 0.0, 1.0]), None); // behind
        let own = at([0.0, 0.0, -1.0]).unwrap();
        assert!(own.left > 0.999 && own.at == [0.0; 2]);
        let own = at([0.5, 0.5, -0.5]).unwrap(); // in the corner to the right and up
        assert!((own.at[0] - 1.0).abs() < 1e-3 && (own.at[1] - 1.0).abs() < 1e-3);
        assert!((own.left - 0.25).abs() < 1e-3);
        assert_eq!(at([0.9, 0.0, -0.1]), None); // far beside
        // A piece at -1 lies on the other side of the middle.
        let told = asks(&rules(), own, &sees, [0.5, 0.5, -0.5], 0.0);
        let Value::Floats(4, placed) = &told[0].1 else { panic!() };
        assert!((placed[4] + 1.0).abs() < 1e-3 && (placed[5] + 1.0).abs() < 1e-3);
    }

    #[test]
    #[ignore = "needs the installed game: ANNO_1800"]
    fn the_shipped_shader_has_the_flare() {
        let game = Game::open(std::env::var_os("ANNO_1800").unwrap().as_ref()).unwrap();
        let own = Flare::read(&game).unwrap();
        assert!(own.texts[0].contains("cLensFlareConstants[index + 1]"));
        assert!(own.texts[1].contains("cLensFlareAlpha") && own.picture.starts_with(b"DDS "));
    }
}
