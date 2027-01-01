//! The materials of a MODEL or CLOTH entry: textures as the game ships them, colour, transparency, owner's colour.
//!
//! What a file leaves out has the value that the shaders declare (templates.rs); textures count only where a file names them.
use std::sync::Arc;

use crate::casters::{Casts, limit_of};
use crate::cfg::{Node, resolved};
use crate::game::{Game, Which};
use crate::ground::{Follow, Stone};
use crate::layers::Layers;
use crate::level_materials::{chosen, numbers};
use crate::mesh_levels;
use crate::plants::{AlphaTests, Sway, Tint};
use crate::prop_colors;
use crate::shaders::{Class, Shaders};
use crate::sides::Fronts;
use crate::surface::Surface;
use crate::templates::Fields;
use crate::zeros::Zeros;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Alpha {
    #[default]
    Opaque,
    /// What is less opaque than this is left out.
    Mask(f64),
    Blend,
    /// It draws nothing: it cuts a hole into the ground or the water.
    Cut,
}

/// Anno 117: cSheenColor, cSheenIntensity, cSheenFalloff (model_common.fxh AddSheenToAlbedo).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModelSheen {
    /// Linear.
    pub color: [f64; 3],
    pub share: f64,
    pub power: f64,
    /// The colour of the object does not colour it (model_skin.fx).
    pub comes_last: bool,
}

/// Anno 117: the shine of hair (model_hair.fx, BRDF_HAIR in functions_pbr.fxh): two of them, along the strands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hair {
    /// cSpecAnisotropy; 0 without a normal map, as in the shader.
    pub stretch: f64,
    /// cPrimarySpecGloss, cSecondarySpecGloss.
    pub gloss: [f64; 2],
    /// cSpecularMix: the share of the second.
    pub mix: f64,
    /// cSpecularDistance: how far they lie apart.
    pub distance: f64,
}

/// Anno 117: the skin of a portrait (model_skin.fx).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    /// cTranslucencyColor, linear, and cTranslucency: the light that comes through.
    pub through: [f64; 4],
    /// cSkinBlurColor, linear, and cSkinBlurRadius.
    pub blur: [f64; 4],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Material {
    pub name: String,
    pub shader: Option<u32>,
    /// The path of the effect that draws it; "" if the exe has none.
    pub effect: String,
    /// Names of shipped files. None: the .cfg names no texture, turned it off, or the game does not have it.
    pub diffuse: Option<String>,
    pub normal: Option<String>,
    pub metallic: Option<String>,
    /// Anno 117, what is painted into the ground: the red of this picture is its gloss (terrain_baking.fx:914; the bit
    /// for it is set at 0x1423f8005).
    pub gloss: Option<String>,
    /// Textures that the .cfg names and the game does not have, as they are named.
    pub missing: Vec<String>,
    /// What the diffuse texture is multiplied by, as the shaders get it.
    pub color: [f64; 3],
    /// What it samples of the textures that are not there.
    pub zeros: Zeros,
    /// The diffuse texture is left out, and the colour counts half.
    pub is_plain: bool,
    /// Its effect is mixed with what is behind it, whatever the material says.
    pub is_always_mixed: bool,
    pub alpha: Alpha,
    /// `Alpha::Cut`, and there is no ground inside it (CUT_OUT_TERRAIN).
    pub cuts_ground: bool,
    pub opacity: f64,
    pub is_double_sided: bool,
    /// Which sides its game draws (`is_double_sided` is what an exported file says).
    pub fronts: Fronts,
    /// `Shaders::shadow_push`.
    pub shadow_push: Option<f64>,
    pub casts: Casts,
    pub dye: Dye,
    /// The steady colour of its object (`shaded`); a dye takes its place under the mask. None: white.
    pub shade: Option<[f64; 3]>,
    pub thin: Thin,
    /// `Thin::Holes` is its way.
    pub leaves_holes: bool,
    /// Anno 1800: it shows the logo of its owner, whose colour takes the place of that of its object.
    pub is_logo: bool,
    /// Anno 1800: of a cloth.
    pub logo: Option<Logo>,
    /// cRimColor and cRimIntensity of a cloth: `cloth_sheen`.
    pub rim: Option<[f64; 4]>,
    pub hair: Option<Hair>,
    pub skin: Option<Skin>,
    /// `Shaders::laid_limit`, of one with a limit.
    pub laid_limit: Option<f64>,
    /// What a surface seen along itself fades into.
    pub sheen: Option<ModelSheen>,
    /// Anno 117, plants: they are brighter where they face the sun (cSunLitSpot).
    pub has_sun_spot: bool,
    /// A decal of Anno 117 that leaves the normal, and one that leaves the colour, of what lies below it.
    pub leaves_below: [bool; 2],
    /// A plate of Anno 117 that is pulled further toward the camera (cHigherDepthBias): `nearer`.
    pub is_high: bool,
    /// A flat prop of Anno 1800: so many metres it is pulled toward the camera (cDepthBias, prop_decal.fx:244). None: its
    /// effect has no such number.
    pub own_pull: Option<f64>,
    /// Anno 1800: the box on which the mirrored sky stands, its middle and half a side: `sky_box`.
    pub sky_box: Option<[f64; 4]>,
    /// Anno 1800: the number of its part among those that damage burns holes into (`burnt_1800`), from 1.
    pub burnt: Option<u32>,
    /// The colours of a `Dye::Palette`. None: not known yet, nothing is dyed.
    pub worn: Option<Worn>,
    /// A shade of its own (Anno 1800); its red is multiplied with that of the metal map. It lies on the second places.
    pub occlusion: Option<String>,
    /// The picture of what glows at night. Each object takes one of its three colours by chance.
    pub night_glow: Option<String>,
    /// Which of them, for the object that it is on: `model_number::windows`. None: not known yet, nothing glows.
    pub night_group: Option<u8>,
    pub surface: Surface,
    pub layers: Layers,
    /// The wind or a river moves it.
    pub sway: Option<Sway>,
    pub tint: Option<Tint>,
    /// Props of Anno 1800: how their effect tests the alpha.
    pub alpha_tests: Option<AlphaTests>,
    /// Anno 1800, details of decals: the diffuse texture is multiplied by the colour of the object and this.
    pub object_color: Option<f64>,
    /// How its vertices follow the ground. The ground lies `Part::above_ground` below what it stands on.
    pub follow: Option<Follow>,
    /// Anno 1800, rocks: the stone of the landscape.
    pub stone: Option<Stone>,
    /// Anno 1800, props: each takes one of these instead of `color`, by its number modulo their count
    /// (`PropColors::randoms`). Empty: `color`.
    pub colors: Vec<[f64; 3]>,
    pub origin: Origin,
    pub turn: Turn,
}

/// What a material belongs to, for the passes that only some take part in (`occlusion::Rule`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Origin {
    /// The type of a prop, in lower case.
    pub prop: Option<String>,
    /// <ForceZPrePass> of a prop.
    pub is_first: bool,
    /// <RenderPropertyFlags> of the .cfg.
    pub flags: u32,
    /// A decal that is the ground.
    pub is_ground: bool,
    pub written: Written,
}

/// Where a material is written, to be told to the user. It says nothing of how a material looks, so two that differ in
/// this alone are the same.
#[derive(Clone, Debug, Default)]
pub struct Written {
    /// None: no file says it.
    pub by: Option<Arc<Said>>,
    /// Which part of its mesh wears it, from 0; None: not known.
    pub group: Option<usize>,
}

impl PartialEq for Written {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Debug)]
pub struct Said {
    /// The .cfg or the .prp.
    pub file: String,
    /// Its place among the materials there, from 0.
    pub number: usize,
    /// All that it sets, names in lower case.
    pub settings: Vec<(String, String)>,
}

impl Written {
    fn of(file: &str, number: usize, node: &Node) -> Self {
        fn into(node: &Node, found: &mut Vec<(String, String)>) {
            for own in &node.children {
                if !own.text.is_empty() {
                    found.push((own.name.clone(), own.text.clone()));
                }
                into(own, found);
            }
        }
        let mut settings = Vec::new();
        into(node, &mut settings);
        Self { by: Some(Arc::new(Said { file: file.into(), number, settings })), group: None }
    }
}

/// When a game draws what lets something through: in one pass after the other, and what stands further down here later.
/// Both draw every picture on the terrain before any plate that is a part of a model, and the plates before water and
/// glass. Anno 1800 (0x141c389b0) registers its decals at 0x141c39590 and 0x141c395b0, the models at 0x141c395e0, the
/// plates at 0x141c39690 and glass at 0x141c39710; Anno 117 (0x1422aca10) has the decals in pass 0x0f, the plates in
/// 0x0e and what is seen through in 0x05.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Turn {
    /// It is painted into the terrain itself (TerrainBakeDecal in terrain_baking.fx of both games).
    Baked,
    /// RENDER_BEFORE_DECALS of Anno 117, of plates and of walls (model_decal.fx:39, model_pbr.fx:56): "Model before decals"
    /// (0x1424b5ec6).
    BeforeDecals,
    /// A picture on the terrain with OnStreets 0: "Decals before Streets".
    Decal,
    /// Anno 117: "Model Streets" (0x1424b5ee0).
    Street,
    /// OnStreets 1: "Decals after Streets". Anno 1800: 0x141cce978, the number of the pass is 1 + OnStreets. Anno 117:
    /// 0x1424dd755; the step that hands OnStreets over to it stands in protected code (0x14a4d3050).
    OverStreets,
    /// Plates on models. Anno 1800: "Transparent Models before Water" (0x141cab8be, 0x141cab907: pass bit 4); Anno 117:
    /// "Model decals" (0x1424b5ec6).
    OnModels,
    /// Type Vehicle of Anno 117: "Vehicle Track Decals" (0x1424dd73a). In Anno 1800 they are with the others.
    Tracks,
    /// Everything else, that is glass and water.
    #[default]
    Last,
}

impl Turn {
    /// Whether of the pictures of this turn the first one of the file lies on top. Both games draw a pass of ground
    /// pictures by the rising address of their materials (Anno 1800: 0x141cce910, sorted in 0x141e09790; Anno 117:
    /// 0x1424dd6b0, sorted in 0x1426771b0). New materials are taken from the end of a block of 64 (0x141d72a20 and
    /// 0x141d57740; 0x142692fb0 and 0x14258f7b8), so the one that is made first has the highest address and is drawn
    /// last. INFERRED: that they are made in the order of the file. Who sorts what is baked is not known.
    pub fn first_on_top(self) -> bool {
        matches!(self, Self::Decal | Self::OverStreets | Self::Tracks)
    }

    /// That of a DECAL *entry*.
    fn of_decal(entry: &Node, which: Which) -> Self {
        let is = |kind: &str| entry.value("type").eq_ignore_ascii_case(kind);
        match which {
            _ if is("terrain-baked") => Self::Baked,
            Which::Anno117 if is("vehicle") => Self::Tracks,
            _ if entry.value("onstreets") == "1" => Self::OverStreets,
            _ => Self::Decal,
        }
    }

    /// That of a part of a model that *effect* draws; *is_before*: RENDER_BEFORE_DECALS.
    fn of_part(effect: &str, is_before: bool, which: Which) -> Self {
        let is_plate = effect.ends_with("/model_decal.fx");
        let is_wall = effect.ends_with("/model_pbr.fx");
        match which {
            Which::Anno117 if is_before && (is_plate || is_wall) => Self::BeforeDecals,
            Which::Anno117 if effect.ends_with("/model_street.fx") => Self::Street,
            _ if is_plate => Self::OnModels,
            _ => Self::Last,
        }
    }
}

/// What somebody wears of a palette.
#[derive(Clone, Debug, PartialEq)]
pub struct Worn {
    /// The two colours of each variation, as the shaders multiply with them.
    pub columns: Arc<Vec<[[f32; 3]; 2]>>,
    /// That of the model: `model_number`.
    pub number: u32,
}

impl Worn {
    /// Those of a copy, a number in the list of its places; 0: of a model that is there once.
    pub fn of(&self, copy: usize) -> [[f32; 3]; 2] {
        let wide = self.columns.len().max(1);
        self.columns.get((self.number as usize + copy) % wide).copied().unwrap_or([[1.0; 3]; 2])
    }
}

/// Where the owner's colour or colours of a palette go.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Dye {
    #[default]
    None,
    /// The red of the mask says how much of the owner's colour is taken.
    Owner { mask: Option<String> },
    /// The parts of the mask take colours of the palette: a row for each part, a column for each variation.
    Palette { mask: Option<String>, palette: Option<String>, parts: u8 },
}

/// How much of its whole object is not seen, by its steady colour (`Tone`); 0: nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Thin {
    #[default]
    Whole,
    /// It is mixed with what is behind it, and its shadow has holes. PROVEN, Anno 1800: any alpha below 15 of 15 goes
    /// into the list of the "Transparent Models" (0x141cab849, 0x141ed5c60); model_common.fxh, psBaseOutput.
    Mixed(f64),
    /// It has holes in a pattern: DitheredClip in model_common.fxh of Anno 117.
    Holes(f64),
}

/// The logo of the owner on a flag or a sail: `cloth.fx` of Anno 1800, 591 to 605. Its alpha says how much of the owner's
/// colour is taken, at the second places of the corners on a picture; from behind it is the other way round.
#[derive(Clone, Debug, PartialEq)]
pub struct Logo {
    pub picture: String,
    /// The logo keeps the colour of the cloth, and what is around it takes that of the owner.
    pub is_inverted: bool,
}

pub(crate) const NORMAL: &[&str] = &["cmodelnormaltex", "cclothnormaltex", "cpropnormaltex"];
pub(crate) const METALLIC: &[&str] =
    &["cmodelmetallictex", "cclothmetallictex", "cpropmetallictex"];
pub(crate) const HEIGHT: &[&str] = &["cheightmap"];
pub(crate) const DIFFUSE: &[&str] = &[
    "cmodeldifftex",
    "cmodeldiffusetex",
    "cclothdifftex",
    "cclothdiffusetex",
    "cpropdiffusetex",
    "cdiffusetex",
    "diffusetex",
];

impl Material {
    /// In the steady *colour* of its object (`GetObjectColor`).
    pub fn shaded(&mut self, color: [f64; 3]) {
        self.shade = Some(color).filter(|own| *own != [1.0; 3] && !self.is_logo);
    }

    /// The logo of the owner over the plain grey of what has no picture (`logo_1800`), as in all shipped files.
    fn show_logo(&mut self, game: &Game) {
        if !self.is_plain {
            self.missing.push("a logo over a picture of its own".into());
            return;
        }
        self.is_logo = true;
        match (game.logo(), game.owner_color()) {
            (Ok(logo), Ok(owner)) => {
                self.diffuse = Some(logo.into());
                self.color = [0, 1, 2].map(|at| self.color[at] * owner[at]);
            }
            (Err(why), _) | (_, Err(why)) => {
                self.missing.push(format!("the logo of the owner: {why}"));
                (self.diffuse, self.zeros.diffuse) = (None, true);
            }
        }
    }

    fn of(node: &Node, class: Class, cfg: &str, game: &Game) -> Self {
        let shader = node.value("shaderid").parse().ok();
        let effect = game.shaders().effect(class, shader).to_string();
        Self::drawn_by(effect, shader, node, class, cfg, game)
    }

    fn drawn_by(
        effect: String,
        shader: Option<u32>,
        node: &Node,
        class: Class,
        cfg: &str,
        game: &Game,
    ) -> Self {
        let shaders = game.shaders();
        let fields = shaders.templates.fields(node, &effect);
        let is_on = |name: &str| fields.is_on(name);
        let mut missing = Vec::new();
        let mut shipped = |names: &[&str]| {
            let is_off =
                |name: &str| shaders.switches(name).any(|switch| fields.value(switch) == "0");
            let name = names
                .iter()
                .find(|&&name| fields.counts(name) && !node.value(name).is_empty())
                .filter(|&&name| !is_off(name))?;
            let named = node.value(name);
            let found = game.pick(&resolved(cfg, named));
            if found.is_none() {
                missing.push(named.to_string());
            }
            found
        };
        let diffuse = shipped(DIFFUSE);
        let normal = shipped(NORMAL);
        let metallic = shipped(METALLIC);
        let has_gloss = game.which == Which::Anno117 && effect.ends_with("/decal_terrain.fx");
        let gloss = Some(()).filter(|()| has_gloss && is_on("gloss_tex_enabled"));
        let gloss = gloss.and_then(|()| shipped(&["cglosstex"]));
        let mut mask = || shipped(&["cdyemask", "cclothdyemask", "cmodeldyemask"]);
        let dye = match (is_on("dye_mask_enabled"), is_on("multi_dye_enabled")) {
            (false, _) => Dye::None,
            (true, false) => Dye::Owner { mask: mask() },
            (true, true) => Dye::Palette {
                mask: mask(),
                palette: shipped(&["cmultidyecolorvariationtex"]),
                // The shaders know one part or two.
                parts: node
                    .number("multi_dye_channel_count")
                    .map_or(1, |count| count.clamp(1.0, 2.0) as u8),
            },
        };
        let occlusion = shipped(&["cseparateaotex"]).filter(|_| is_on("separate_ao_texture"));
        let night_glow = Some(())
            .filter(|()| is_on("night_glow_enabled"))
            .and_then(|()| shipped(&["cnightglowmap"]));
        // Some of these have a picture of their own in the shaders; one named default_ is a plain one, as good as none.
        // In Anno 117 what a file leaves out is no picture at all (`zeros`).
        let mut named = |name: &str| {
            let own = shipped(&[name]);
            let declared = fields.value(name);
            let file = declared.rsplit(['/', '\\']).next().unwrap_or("");
            let is_plain =
                game.which == Which::Anno117 || file.is_empty() || file.starts_with("default_");
            if is_plain || (fields.counts(name) && !node.value(name).is_empty()) {
                own
            } else {
                game.pick(&resolved(cfg, declared))
            }
        };
        let layers = Layers::of(&fields, &effect, game.which, shaders, &mut named);
        let zeros = Zeros::of(&fields, game.which, [&diffuse, &normal, &metallic], &layers);
        let traits = shaders.traits(&effect);
        let tint = Tint::of(&fields, &mut named);
        let alpha_tests = traits.alpha.map(|rule| AlphaTests::of(&fields, rule));
        let sway = Sway::of(&fields, traits.wind, &shaders.leaf_switches);
        let color =
            fields.color("cdiffusecolor").filter(|_| !traits.is_uncolored).unwrap_or([1.0; 3]);
        let is_plain = fields.value("diffuse_enabled") == "0";
        let opacity =
            fields.number("copacity").filter(|own| (0.0..1.0).contains(own)).unwrap_or(1.0);
        let is_always_mixed = shaders.is_always_mixed(&effect);
        let alpha = alpha(&fields, class, &effect, (is_plain, is_always_mixed), opacity, shaders);
        let surface = Surface::of(&fields, &effect, is_on("double_sided"), shaders);
        let fronts = shaders.fronts(&effect, is_on("double_sided"));
        let is_double_sided = fronts.in_picture == Some(false);
        let casts = casts(&fields, class, (shader, &effect), alpha, opacity, shaders);
        if fronts.in_picture.is_none() && alpha != Alpha::Cut && !effect.is_empty() {
            missing.push(format!("which sides {effect} draws"));
        }
        let has_logo = game.which == Which::Anno1800
            && effect.ends_with("/model_decal.fx")
            && is_on("texture_atlas_enabled");
        let leaves_holes = shaders.leaves_holes(&effect);
        let shadow_push = shaders.shadow_push(&effect);
        let laid_limit = shaders.laid_limit(&effect).filter(|_| matches!(alpha, Alpha::Mask(_)));
        let turn = Turn::of_part(&effect, is_on("render_before_decals"), game.which);
        let has_pull = effect.ends_with(FLAT_PROP);
        let own_pull = has_pull.then(|| fields.number("cdepthbias")).flatten();
        let mut own = Self {
            name: node.value("name").into(),
            shader,
            effect,
            diffuse: diffuse.filter(|_| !is_plain),
            zeros,
            normal,
            metallic,
            gloss,
            missing,
            color: shaders.linear(color),
            is_plain,
            is_always_mixed,
            alpha,
            cuts_ground: fields.is_on("cut_out_terrain"),
            opacity,
            is_double_sided,
            fronts,
            shadow_push,
            casts,
            dye,
            shade: None,
            thin: Thin::Whole,
            leaves_holes,
            is_logo: false,
            logo: None,
            occlusion,
            night_glow,
            night_group: None,
            rim: None,
            hair: None,
            skin: None,
            laid_limit,
            sheen: None,
            has_sun_spot: false,
            leaves_below: [false; 2],
            is_high: is_on("chigherdepthbias"),
            own_pull,
            sky_box: crate::sky_box::of(&fields, shaders.sky_box_above),
            burnt: None,
            worn: None,
            surface,
            layers,
            sway,
            tint,
            alpha_tests,
            object_color: traits.object_color,
            follow: Follow::of(&fields),
            stone: None,
            colors: Vec::new(),
            origin: Origin::default(),
            turn,
        };
        if has_logo {
            own.show_logo(game);
        }
        if let Some(comes_last) =
            shaders.sheen(&own.effect).filter(|&own| own || fields.is_on("sheen_enabled"))
        {
            let numbers = [fields.number("csheenintensity"), fields.number("csheenfalloff")];
            match (fields.color("csheencolor"), numbers) {
                (Some(color), [Some(share), Some(power)]) => {
                    let color = shaders.linear(color).map(|own| own.clamp(0.0, 1.0));
                    own.sheen = Some(ModelSheen { color, share, power, comes_last });
                }
                _ => own.missing.push("the sheen".into()),
            }
        }
        own.has_sun_spot = shaders.has_sun_spot(&own.effect) && fields.is_on("csunlitspot");
        if shaders.leaves_below(&own.effect) {
            own.leaves_below =
                ["cdontrendernormal", "cdontrenderdiffuse"].map(|name| fields.is_on(name));
        }
        if game.which == Which::Anno117 && own.effect.ends_with("/model_skin.fx") {
            let of = |color: &str, share: &str| {
                let [r, g, b] = shaders.linear(fields.color(color)?);
                Some([r, g, b, fields.number(share)?])
            };
            let both = of("ctranslucencycolor", "ctranslucency")
                .zip(of("cskinblurcolor", "cskinblurradius"));
            own.skin = both.map(|(through, blur)| Skin { through, blur });
            own.missing.extend(own.skin.is_none().then(|| "the skin".into()));
        }
        if game.which == Which::Anno117 && own.effect.ends_with("/model_hair.fx") {
            own.hair = hair(|name| fields.number(name), own.normal.is_some());
            own.missing.extend(own.hair.is_none().then(|| "the shine of hair".into()));
        }
        if own.effect.ends_with("/cloth.fx") {
            match fields.color("crimcolor").zip(fields.number("crimintensity")) {
                Some((color, intensity)) => {
                    let [r, g, b] = shaders.linear(color);
                    own.rim = Some([r, g, b, intensity]);
                }
                None => own.missing.push("the sheen of a cloth".into()),
            }
        }
        // The game gives them the same logo as the airships (`logo_1800`). Without an owner Anno 117 has none: its record
        // of them (0x14746fcc8, read at 0x1437623f7) is empty.
        if game.which == Which::Anno1800
            && own.effect.ends_with("/cloth.fx")
            && fields.is_on("logo_atlas_enabled")
        {
            match game.logo() {
                Ok(picture) => {
                    let is_inverted = fields.is_on("inverse_logo_coloring");
                    own.logo = Some(Logo { picture: picture.into(), is_inverted });
                    if own.dye == Dye::None {
                        own.dye = Dye::Owner { mask: None };
                    }
                }
                Err(why) => own.missing.push(format!("the logo of the owner: {why}")),
            }
        }
        own
    }
}

/// How it throws shadows. What has no number (props, a mesh that no file describes) does unless one sees through it.
fn casts(
    fields: &Fields,
    class: Class,
    (shader, effect): (Option<u32>, &str),
    alpha: Alpha,
    opacity: f64,
    shaders: &Shaders,
) -> Casts {
    let through = alpha == Alpha::Blend || opacity < 1.0;
    let usual = shaders.alpha_limit.unwrap_or(0.0);
    let mut own = match (class, shader) {
        (Class::Model, Some(number)) => shaders.casters.model(
            number,
            effect,
            through,
            limit_of(|own| fields.number(own)),
            usual,
        ),
        (Class::Cloth, _) => shaders.casters.cloth(alpha == Alpha::Blend),
        (Class::Model, None) => {
            let limit = if let Alpha::Mask(own) = alpha { own } else { 0.0 };
            let is_whole = alpha != Alpha::Blend;
            Casts { sun: is_whole, lamps: is_whole, limits: [limit; 2] }
        }
        _ => Casts { sun: false, lamps: false, limits: [0.0; 2] },
    };
    // Only what takes a diffuse texture asks its alpha.
    if fields.value("diffuse_enabled") == "0" {
        own.limits = [0.0; 2];
    }
    own
}

/// How it is seen through. The pair: whether it has no picture, and
/// whether its effect is always mixed.
fn alpha(
    fields: &Fields,
    class: Class,
    effect: &str,
    (plain, is_always_mixed): (bool, bool),
    opacity: f64,
    shaders: &Shaders,
) -> Alpha {
    if fields.is_on("cut_out_terrain") || fields.is_on("cut_out_water") {
        return Alpha::Cut;
    }
    let limit = shaders.alpha_limit;
    let mut own = match effect.rsplit('/').next().unwrap_or("") {
        "model_volume_cutout.fx" | "model_cutout.fx" => return Alpha::Cut,
        _ if is_always_mixed => Alpha::Blend,
        "model_grass.fx" | "model_plant.fx" | "model_tree.fx" | "model_tree_experimental.fx" => {
            limit.map_or(Alpha::Opaque, Alpha::Mask)
        }
        _ => Alpha::Opaque,
    };
    if class == Class::Cloth {
        // cloth.fx of Anno 1800 always asks cAlphaRef; that of Anno 117 has the limit of all its shaders.
        let limit = match fields.number("calpharef") {
            _ if shaders.has_one_limit => limit,
            own => own.or_else(|| shaders.cutoff(effect)).filter(|&own| own > 0.0),
        };
        own = limit.map_or(Alpha::Opaque, Alpha::Mask);
    }
    if fields.is_on("alpha_blend_enabled") || fields.is_on("force_alpha_blend") {
        own = Alpha::Blend;
    } else if !plain
        && shaders.has_alpha_limit(effect)
        && let Some(limit) = limit
    {
        own = Alpha::Mask(limit);
    }
    if own == Alpha::Opaque && opacity < 1.0 {
        own = Alpha::Blend;
    }
    own
}

/// <RenderPropertyFlags> of a .cfg.
pub(crate) fn flags(root: &Node) -> u32 {
    root.find("renderpropertyflags").and_then(|own| own.text.parse::<i64>().ok()).unwrap_or(0)
        as u32
}

/// The materials of the parts of the mesh file *mesh* of *entry*, by the level in its name.
pub fn materials(
    root: &Node,
    entry: &Node,
    class: Class,
    cfg: &str,
    mesh: &str,
    game: &Game,
) -> Vec<Material> {
    let all = listed(root, entry, class, cfg, game);
    let level = mesh_levels::level(&resolved(cfg, entry.value("filename")), mesh);
    chosen(&numbers(entry, level, all.len()), &all)
}

/// All materials that an *entry* names; `level_materials` tells which of them a mesh has. *root* is
/// the whole .cfg: some keep one list there for all of their entries.
pub fn listed(root: &Node, entry: &Node, class: Class, cfg: &str, game: &Game) -> Vec<Material> {
    let list = entry.child("materials").or_else(|| root.find("materials"));
    let flags = flags(root);
    let of = |(number, one): (usize, &Node)| Material {
        origin: Origin { flags, written: Written::of(cfg, number, one), ..Origin::default() },
        ..Material::of(one, class, cfg, game)
    };
    let all = list.into_iter().flat_map(|own| &own.children);
    all.filter(|one| one.name == "config").enumerate().map(of).collect()
}

/// A material that says at most its *texture*, a shipped file, for a mesh that nothing names (`lone`).
pub(crate) fn plain_of(name: &str, texture: &str, mesh: &str, game: &Game) -> Material {
    let field = |name: &str, text: &str| Node {
        name: name.into(),
        text: text.into(),
        children: Vec::new(),
    };
    let children =
        if texture.is_empty() { Vec::new() } else { vec![field("cmodeldifftex", texture)] };
    let node = Node { children, ..Node::default() };
    Material { name: name.into(), ..Material::of(&node, Class::Model, mesh, game) }
}

/// The material of a DECAL entry; None for one that paints nothing: it is there for what grows on it, or for the shape
/// of the ground, or the game does not have its picture.
pub fn of_decal(entry: &Node, cfg: &str, game: &Game) -> Option<Material> {
    let node = entry
        .find("materials")
        .and_then(|list| list.children.iter().find(|one| one.name == "config"));
    let node = node.unwrap_or(entry);
    let mut own = Material::of(node, Class::Decal, cfg, game);
    own.origin.written = Written::of(cfg, 0, node);
    own.turn = Turn::of_decal(entry, game.which);
    let shaders = game.shaders();
    let fields = shaders.templates.fields(node, &own.effect);
    let share = |name| fields.number(name).unwrap_or(1.0); // an effect without it does not multiply
    own.opacity = (share("cdiffuseopacity") * share("copacity")).clamp(0.0, 1.0);
    let named =
        DIFFUSE.iter().map(|name| node.value(name)).find(|named| !named.is_empty()).unwrap_or("");
    let is_clear =
        resolved(cfg, named).rsplit('/').next().is_some_and(|name| name.starts_with(TRANSPARENT));
    let is_there = own.is_plain || named.is_empty() || own.diffuse.is_some();
    (share("copacity") > 0.0 && is_there && (own.is_plain || !is_clear)).then_some(own)
}

/// The engine's own picture for a decal that is not to be seen.
const TRANSPARENT: &str = "default_model_transparent";

/// The one effect of a prop that is pulled; Anno 117 has none for props.
const FLAT_PROP: &str = "/prop_decal.fx";

/// The materials of a `<Prop>` of the file *prp*.
pub fn of_prop(prop: &Node, prp: &str, game: &Game) -> Vec<Material> {
    let kind = prop.value("type").to_lowercase();
    let is_first = !matches!(
        prop.value("forcezprepass").trim().to_lowercase().as_str(),
        "" | "0" | "false" | "no"
    );
    let shaders = game.shaders();
    // Old files have one material and no list.
    let list = prop.child("materials").unwrap_or(prop);
    let is_list = !std::ptr::eq(list, prop);
    let nodes = list.children.iter().filter(|one| is_list || one.name == "material");
    let listed = prop_colors::listed(prop);
    let colors: Vec<[f64; 3]> = shaders
        .prop_colors
        .iter()
        .flat_map(|rule| listed.iter().map(|&color| shaders.linear(rule.unpacked(color))))
        .collect();
    nodes
        .enumerate()
        .map(|(number, node)| {
            let effect = shaders.prop_effect(&kind).to_string();
            let mut own = Material::drawn_by(effect, None, node, Class::Model, prp, game);
            let written = Written::of(prp, number, node);
            own.origin =
                Origin { prop: Some(kind.clone()), is_first, written, ..Origin::default() };
            let counts = shaders.templates.fields(node, &own.effect).counts("calpharef");
            let said = node.number("calpharef").filter(|_| counts);
            let cutoff = said.or_else(|| shaders.cutoff(&own.effect));
            if own.alpha != Alpha::Blend && !shaders.has_alpha_limit(&own.effect) {
                own.alpha = cutoff.map_or(own.alpha, Alpha::Mask);
            }
            if shaders.prop_colors.is_some() {
                own.colors = colors
                    .iter()
                    .map(|one| std::array::from_fn(|axis| own.color[axis] * one[axis]))
                    .collect();
                let fields = shaders.templates.fields(node, &own.effect);
                let find = |named: &str| {
                    let path = resolved(prp, named);
                    (!named.is_empty()).then(|| game.pick(&path).unwrap_or(path))
                };
                own.stone = Stone::of(&fields, prop, find, &mut own.missing);
            }
            own
        })
        .collect()
}

fn hair(number: impl Fn(&str) -> Option<f64>, has_normal: bool) -> Option<Hair> {
    let stretch = number("cspecanisotropy")?;
    Some(Hair {
        stretch: if has_normal { stretch } else { 0.0 },
        gloss: [number("cprimaryspecgloss")?, number("csecondaryspecgloss")?],
        mix: number("cspecularmix")?,
        distance: number("cspeculardistance")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Which maps the materials of the MODEL entries of an installed game lack: how many each.
    fn lacks(game: &str, cfg: &str) -> Option<[usize; 5]> {
        let steam = "C:/Program Files (x86)/Steam/steamapps/common/";
        let game = Game::open(&std::path::Path::new(steam).join(game)).ok()?;
        let root = Node::read(&String::from_utf8_lossy(&game.bytes(cfg).unwrap()));
        let all: Vec<Material> = root
            .entries("models", "MODEL")
            .flat_map(|own| materials(&root, own, Class::Model, cfg, "", &game))
            .collect();
        let count = |is_so: fn(&Zeros) -> bool| all.iter().filter(|own| is_so(&own.zeros)).count();
        let missing = all.iter().map(|own| own.missing.len()).sum();
        Some([
            count(|own| own.diffuse),
            count(|own| own.normal),
            count(|own| own.metallic),
            count(|own| own.height),
            missing,
        ])
    }

    #[test]
    fn what_a_forum_of_anno_117_lacks_is_zeros_and_told() {
        let cfg = "shared/base/graphics/roman_celtic/buildings/public/forum/forum_01.cfg";
        let Some([diffuse, normal, metallic, height, missing]) =
            lacks("Anno 117 - Pax Romana", cfg)
        else {
            return;
        };
        assert!([diffuse, normal, metallic, height].iter().all(|own| *own > 0));
        assert_eq!(diffuse + normal + metallic + height, missing);
    }

    #[test]
    fn a_pond_of_anno_1800_reads_zeros_for_its_metal_map() {
        let cfg =
            "data/cdlc12/graphics/buildings/ornamental/lake_system/irrigation_channel_ground.cfg";
        let Some(own) = lacks("Anno 1800", cfg) else { return };
        assert_eq!((own[1], own[2], own[3]), (0, 1, 0));
        assert!(own[4] > 0);
    }

    /// A DECAL entry of this type.
    fn decal(kind: &str, on_streets: &str) -> Node {
        let field = |name: &str, text: &str| Node {
            name: name.into(),
            text: text.into(),
            ..Node::default()
        };
        Node {
            children: vec![field("type", kind), field("onstreets", on_streets)],
            ..Node::default()
        }
    }

    #[test]
    fn hair_without_a_normal_map_has_no_direction() {
        let of = |name: &str| match name {
            "cspecanisotropy" => Some(0.5),
            "cspeculardistance" => Some(0.2),
            "cprimaryspecgloss" | "csecondaryspecgloss" | "cspecularmix" => Some(1.0),
            _ => None,
        };
        let own = Hair { stretch: 0.5, gloss: [1.0; 2], mix: 1.0, distance: 0.2 };
        assert_eq!(hair(of, true), Some(own));
        assert_eq!(hair(of, false), Some(Hair { stretch: 0.0, ..own }));
        assert_eq!(hair(|name| of(name).filter(|_| name != "cspecularmix"), true), None);
    }

    #[test]
    fn what_a_file_sets_is_kept_and_makes_no_other_material() {
        let list = Node { children: vec![decal("Terrain", "")], ..Node::default() };
        let own = Written::of("a/b.cfg", 2, &list);
        let said = own.by.as_ref().unwrap();
        assert_eq!((said.file.as_str(), said.number), ("a/b.cfg", 2));
        assert_eq!(said.settings, [("type".to_string(), "Terrain".to_string())]); // the empty one is left out
        assert_eq!(own, Written::default());
    }

    #[test]
    #[ignore = "needs the games"]
    fn the_flat_props_of_anno_1800_say_how_far_they_are_pulled() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let mut metres = Vec::new();
            for (name, bytes) in game.all(|own| own.ends_with(".prp")) {
                let text = String::from_utf8_lossy(&bytes.unwrap()).to_lowercase();
                if !text.contains("decal") {
                    continue;
                }
                let (root, mut props) = (Node::read(&text), Vec::new());
                crate::parts::gather(&root, "prop", &mut props);
                let all = props.iter().flat_map(|own| of_prop(own, &name, &game));
                let all: Vec<Material> = all.collect();
                // It is that effect alone, and each of them says its number or takes the usual one.
                let is_flat = |own: &&Material| own.effect.ends_with(FLAT_PROP);
                let pulled = all.iter().filter(|own| own.own_pull.is_some()).count();
                assert_eq!(all.iter().filter(is_flat).count(), pulled);
                metres.extend(all.iter().filter_map(|own| own.own_pull));
            }
            eprintln!("{:?}: {} flat props, {metres:?}", game.which, metres.len());
            assert_eq!(metres.is_empty(), game.which == Which::Anno117);
            assert!(metres.iter().all(|own| (0.0..=1.0).contains(own))); // min and max of the shader
        }
    }

    #[test]
    fn streets_part_the_pictures_on_the_ground_of_anno_1800() {
        let of = |kind, on_streets| Turn::of_decal(&decal(kind, on_streets), Which::Anno1800);
        assert_eq!([of("Terrain", "0"), of("Terrain", "1")], [Turn::Decal, Turn::OverStreets]);
        assert_eq!(
            [of("Vehicle", "1"), of("Terrain-Baked", "1")],
            [Turn::OverStreets, Turn::Baked]
        );
        let part =
            |name| Turn::of_part(&format!("data/shaders/fx/{name}.fx"), true, Which::Anno1800);
        assert_eq!([part("model_decal"), part("model_glass")], [Turn::OnModels, Turn::Last]);
    }

    #[test]
    fn a_plate_of_anno_117_can_lie_below_them() {
        let of = |kind, on_streets| Turn::of_decal(&decal(kind, on_streets), Which::Anno117);
        let part = |effect: &str, is_before| Turn::of_part(effect, is_before, Which::Anno117);
        let plate = "data/shaders/fx/model_decal.fx";
        let all = [
            of("Terrain-Baked", "1"),
            part(plate, true),
            of("Terrain", "0"),
            part("data/shaders/fx/model_street.fx", false),
            of("Terrain", "1"),
            part(plate, false),
            of("Vehicle", "1"),
            part("data/shaders/fx/model_glass.fx", true),
        ];
        assert!(all.is_sorted_by(|own, next| own < next), "{all:?}");
        assert_eq!(part("data/shaders/fx/model_pbr.fx", true), Turn::BeforeDecals);
    }
}
