//! How the light sees a material: how its pictures are read, gloss, glow, shade and glass.
//!
//! For every shipped material of both games (functions_pbr.fxh InitPbr, model_common.fxh psBasePrepare, cloth.fx):
//! - normal map: x and y in red and green, z from both, the glow in blue, the gloss in alpha;
//! - metal map: metal in red, the ambient shade in alpha, at full strength. Without that map nothing is metal and
//!   nothing is shaded.
//!
//! A value that neither the file nor the shipped shaders give is None.
use crate::shaders::Shaders;
use crate::templates::Fields;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    /// What the gloss is multiplied by; 1 where the effect does not ask for a factor.
    pub gloss_factor: Option<f64>,
    /// How much smaller the steps of its colour texture are taken; None: as they are.
    pub detail: Option<f64>,
    /// The gloss where there is no normal map, before the factor.
    pub bare_gloss: f64,
    /// Its shine is smoothed: a pixel takes several normals (`smooth_shine`).
    pub is_smoothed: bool,
    /// A face seen from behind turns its normal; otherwise it keeps the one of its front.
    pub turns_back: bool,
    /// Not for plants of Anno 1800 that turn them off (prop_plant.fx DISABLE_PLANT_GLOSSINESS).
    pub has_highlights: bool,
    /// The sky is mirrored in it.
    pub reflects: bool,
    /// Up to this gloss highlights and mirrored sky fade in, from none at 0; None: they do not fade.
    pub zero_gloss_fade: Option<f64>,
    /// What the glow is multiplied by, as the shaders get it; None: nothing glows. By day the blue of the normal map
    /// glows in the colour of the diffuse map.
    pub emissive: Option<[f64; 3]>,
    /// What plays keeps it from glowing by day (`Sequence::dims`).
    pub dimmed: bool,
    /// Plants of Anno 117: the alpha of the vertex colours is shade.
    pub plant_shade: Option<PlantShade>,
    pub glass_reflectivity: Option<f64>,
    /// Anno 117: it is seen through more or less by where the camera is (ENABLE_CAM_DEPEND_ALPHA).
    pub has_camera_alpha: bool,
    /// Anno 117: how the places on the textures are changed.
    pub mapping: Option<Mapping>,
    /// One metal and one glow for all of it, where the effect has no maps for them (model_lowpoly.fx of both games).
    pub plain_metal: Option<f64>,
    pub plain_glow: Option<f64>,
    /// Anno 117: damage paints brown, dull dirt on it (functions_pbr.fxh:394 to 416, cApplyDamageDirt).
    pub takes_dirt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlantShade {
    pub intensity: Option<f64>,
    pub on_albedo: Option<f64>,
}

/// model_common.fxh ApplyUVTransform: turned around the centre, tiled, flipped, moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapping {
    pub tiling: [f64; 2],
    pub is_flipped: [bool; 2],
    pub offset: [f64; 2],
    /// In degrees.
    pub rotation: f64,
    pub is_around_centre: bool,
}

impl Surface {
    pub(crate) fn of(
        fields: &Fields,
        effect: &str,
        is_double_sided: bool,
        shaders: &Shaders,
    ) -> Self {
        let rules = shaders.light(effect);
        let is_on = |name| fields.is_on(name);
        Self {
            gloss_factor: if rules.has_gloss_factor {
                fields.number("cglossinessfactor")
            } else {
                Some(1.0)
            },
            detail: rules.detail,
            bare_gloss: if rules.is_glossy_bare { 1.0 } else { 0.0 },
            is_smoothed: rules.is_smoothed,
            turns_back: match rules.back {
                Back::Kept => false,
                Back::Turned => true,
                Back::Asked => is_double_sided && fields.is_on("cflipbackfacenormal"),
            },
            has_highlights: !is_on("disable_plant_glossiness"),
            reflects: !rules.has_no_sky,
            zero_gloss_fade: shaders.zero_gloss_fade.filter(|_| rules.fades),
            emissive: is_on("glow_enabled")
                .then(|| fields.color("cemissivecolor"))
                .flatten()
                .map(|own| shaders.linear(own)),
            dimmed: false,
            plant_shade: is_on("plant_vertex_ao_enabled").then(|| PlantShade {
                intensity: fields.number("cplantaointensity"),
                on_albedo: fields.number("cplantaoonalbedo"),
            }),
            glass_reflectivity: fields.number("cglassreflectivity"),
            has_camera_alpha: is_on("enable_cam_depend_alpha"),
            mapping: Mapping::of(fields),
            plain_metal: rules.is_plain.then(|| fields.number("cmetalliclowpoly")).flatten(),
            plain_glow: rules.is_plain.then(|| fields.number("cglow")).flatten(),
            takes_dirt: rules.has_dirt && is_on("capplydamagedirt"),
        }
    }
}

impl Mapping {
    fn of(fields: &Fields) -> Option<Self> {
        if !fields.is_on("enable_uv_transform") {
            return None;
        }
        let own = Self {
            tiling: [fields.number("ctextiling.x")?, fields.number("ctextiling.y")?],
            is_flipped: [fields.is_on("ctexflipu"), fields.is_on("ctexflipv")],
            offset: [fields.number("ctexoffset.x")?, fields.number("ctexoffset.y")?],
            rotation: fields.number("ctexrotation")?,
            is_around_centre: fields.is_on("ctexrotateaboutcenter"),
        };
        let still = Self { is_around_centre: own.is_around_centre, ..Self::STILL };
        (own != still).then_some(own)
    }

    const STILL: Self = Self {
        tiling: [1.0; 2],
        is_flipped: [false; 2],
        offset: [0.0; 2],
        rotation: 0.0,
        is_around_centre: false,
    };

    fn flips(&self) -> [f64; 2] {
        self.is_flipped.map(|is_flipped| if is_flipped { -1.0 } else { 1.0 })
    }

    /// The rows a b, c d and the shift u, v of `x' = a x + b y + u`, `y' = c x + d y + v`. The rows alone turn the
    /// directions on the surface (ApplyUVTransformToDirectionTS).
    pub fn matrix(&self) -> [f64; 6] {
        let flips = self.flips();
        let scale = [self.tiling[0] * flips[0], self.tiling[1] * flips[1]];
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        let centre = if self.is_around_centre { 0.5 } else { 0.0 };
        [
            cos * scale[0],
            -sin * scale[0],
            sin * scale[1],
            cos * scale[1],
            (centre - centre * cos + centre * sin) * scale[0] + self.offset[0],
            (centre - centre * sin - centre * cos) * scale[1] + self.offset[1],
        ]
    }

    /// The rows for the x and y of the normals (ApplyUVTransformToNormalTS): flipped and turned back, not tiled.
    pub fn normals(&self) -> [f64; 4] {
        let flips = self.flips();
        let (sin, cos) = (-self.rotation).to_radians().sin_cos();
        [cos * flips[0], -sin * flips[1], sin * flips[0], cos * flips[1]]
    }
}

/// What an effect does with the normal of a face seen from behind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Back {
    #[default]
    Kept,
    Turned,
    /// Turned if the material asks for it.
    Asked,
}

/// What the source of an effect says about the light on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rules {
    pub has_gloss_factor: bool,
    /// How much smaller the steps of its colour texture are taken, which shows it sharper (Anno 117).
    pub detail: Option<f64>,
    pub is_glossy_bare: bool,
    pub is_smoothed: bool,
    pub back: Back,
    pub has_no_sky: bool,
    pub fades: bool,
    /// Its metal and its glow are one number each.
    pub is_plain: bool,
    pub has_dirt: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quarter_turn_around_the_centre_keeps_the_centre() {
        let own = Mapping { rotation: 90.0, is_around_centre: true, ..Mapping::STILL };
        let [a, b, c, d, u, v] = own.matrix();
        assert!(
            (a * 0.5 + b * 0.5 + u - 0.5).abs() < 1e-12
                && (c * 0.5 + d * 0.5 + v - 0.5).abs() < 1e-12
        );
        let [a, b, c, d] = own.normals();
        assert!(
            a.abs() < 1e-12
                && (b - 1.0).abs() < 1e-12
                && (c + 1.0).abs() < 1e-12
                && d.abs() < 1e-12
        );
    }
}
