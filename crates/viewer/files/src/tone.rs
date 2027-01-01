//! What the steady colour of a part does to its surfaces (`Part::shade`), for the window and for a GLB.
use crate::game::{Game, Which};
use crate::material::{Material, Thin};
use crate::parts::{Kind, Part};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub color: [f64; 3],
    /// How much is seen of what lies on something else.
    pub share: f64,
    /// `Part::casts`.
    pub casts: bool,
}

impl Default for Tone {
    fn default() -> Self {
        Self { color: [1.0; 3], share: 1.0, casts: true }
    }
}

impl Tone {
    /// Only meshes, marks on the ground (`MarkColors`) and the props of Anno 1800 have one. Err: NOT FOUND.
    pub fn of<'a>(part: &Part, game: &'a Game) -> Result<Self, &'a str> {
        let [red, green, blue, alpha] = part.shade.unwrap_or([1.0; 4]);
        let color = [red, green, blue];
        // Of cloth and of the props of Anno 1800 it is not known whether they ask their file.
        let casts = part.casts || part.kind != Kind::Model;
        Ok(match part.kind {
            Kind::Model if part.shade.is_some() => {
                Self { color: shade(color), share: share(alpha), casts }
            }
            Kind::Prop if part.shade.is_some() && game.which == Which::Anno1800 => Self {
                color: game.shaders().linear(of_prop(color)),
                share: alpha.clamp(0.0, 1.0),
                casts,
            },
            Kind::Decal => {
                let stored = game.mark_colors()?.stored(color);
                Self { color: game.shaders().linear(stored), share: alpha, casts }
            }
            _ => Self { casts, ..Self::default() },
        })
    }

    /// Where a dye mask covers the surface, the dye takes the place of the colour (`Material::shaded`).
    /// *lies*: it is mixed with what is below it.
    pub fn on(self, own: &mut Material, lies: bool) {
        own.shaded(self.color);
        own.casts.sun &= self.casts;
        own.casts.lamps &= self.casts;
        if lies {
            own.opacity *= self.share;
        } else if self.share < 1.0 {
            let less = 1.0 - self.share;
            own.thin = if own.leaves_holes { Thin::Holes(less) } else { Thin::Mixed(less) };
        }
    }

    pub fn bits(self) -> ([u64; 4], bool) {
        let [red, green, blue] = self.color;
        ([red, green, blue, self.share].map(f64::to_bits), self.casts)
    }
}

/// The factor of a surface with that colour, for `packed`: GetObjectColor of model_base.fxh in Anno 1800 and of
/// functions_model.fxh in Anno 117 (a fifteenth of each step, squared).
pub fn shade(color: [f64; 3]) -> [f64; 3] {
    let [two, blue] = packed(color).map(f64::from);
    [two % 16.0, (two / 16.0).floor(), blue].map(|own| (1.0 - own / 15.0).powi(2))
}

/// The alpha of a mesh with that of its colour: the upper four bits of eight, as with `packed`. Anno 117: 0x1424b4543
/// and 0x1424bd725, UnpackModelAlpha of model_base.fxh; Anno 1800: 0x141caad8b, GetObjectColor of model_base.fxh.
fn share(alpha: f64) -> f64 {
    f64::from((alpha.clamp(0.0, 1.0) * 255.0).round() as u8 >> 4) / 15.0
}

/// The colour of the props in a PROPCONTAINER of Anno 1800 as their shader gets it: the container's own times that of its
/// file (0x141cbc560 to 0x141cbc600). Half of it goes to the card, rounded to eight bits (0x141d835e0 to 0x141d83632), of
/// blue without the two lowest (0x141d8367e), and UnpackPropColor of functions_prop.fxh doubles it.
fn of_prop(color: [f64; 3]) -> [f64; 3] {
    let half = f64::from(u8::MAX) / 2.0;
    let [red, green, blue] = color.map(|own| (own * half + 0.5) as u8);
    [red, green, blue & !3].map(|own| f64::from(own) / half)
}

/// What a colour takes away, as `v_colored` of the scene shaders reads it: 15 - red + 16 times 15 - green, and
/// 15 - blue; nothing for white. Anno 1800 keeps the upper four bits of eight (0x141caad82), to which it rounds: 255
/// times it and a half, cut off (0x141c955b1). Anno 117 does the same: it rounds at 0x14231efa7 and keeps the upper
/// four at 0x14231ca17.
pub fn packed(color: [f64; 3]) -> [f32; 2] {
    let [red, green, blue] =
        color.map(|own| 15 - ((own.clamp(0.0, 1.0) * 255.0).round() as u8 >> 4));
    [f32::from(red) + 16.0 * f32::from(green), f32::from(blue)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_has_four_bits_and_white_takes_nothing_away() {
        assert_eq!(packed([1.0; 3]), [0.0, 0.0]);
        // projectile_bomb_01.cfg: 128 of 255, the upper bits are 8.
        assert_eq!(packed([0.501961; 3]), [7.0 + 16.0 * 7.0, 7.0]);
        assert_eq!(packed([0.0, 1.0, 0.0]), [15.0, 15.0]);
        assert_eq!(shade([1.0, 0.0, 1.0]), [1.0, 0.0, 1.0]);
        assert!((shade([0.501961; 3])[1] - (8.0_f64 / 15.0).powi(2)).abs() < 1e-12);
        // burnt_decal_08 in hippodrome_stage_1.cfg: 105 of 255.
        assert_eq!([share(1.0), share(0.4117647), share(0.0)], [1.0, 6.0 / 15.0, 0.0]);
    }

    #[test]
    fn a_prop_keeps_half_of_its_colour_in_eight_bits() {
        assert_eq!(of_prop([1.0, 0.0, 0.0]), [128.0 / 127.5, 0.0, 0.0]);
        // universal_farm_module_01.cfg, brown: 0.51, 0.38 and 0.26, whose blue is 33 and loses one.
        let own = of_prop([0.51, 0.38, 0.26]).map(|own| (own * 127.5).round());
        assert_eq!(own, [65.0, 48.0, 32.0]);
    }

    #[test]
    fn only_what_lies_on_something_shows_less() {
        let tone = Tone { color: [0.5; 3], share: 0.4, casts: false };
        let mut own = Material { opacity: 0.5, ..Material::default() };
        tone.on(&mut own, false);
        assert_eq!((own.shade, own.opacity), (Some([0.5; 3]), 0.5));
        assert_eq!(own.thin, Thin::Mixed(0.6));
        assert!(!own.casts.sun && !own.casts.lamps);
        let mut holed = Material { leaves_holes: true, ..Material::default() };
        tone.on(&mut holed, false);
        assert_eq!(holed.thin, Thin::Holes(0.6));
        own.thin = Thin::Whole;
        tone.on(&mut own, true);
        assert_eq!(own.thin, Thin::Whole);
        assert_eq!(own.opacity, 0.2);
    }
}
