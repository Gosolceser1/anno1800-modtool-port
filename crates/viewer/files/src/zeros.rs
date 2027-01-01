//! Textures that a material samples and that are not there: the game then samples zeros, of alpha too.
//!
//! Anno 117 does so for every texture that is switched on. A name that is not shipped has the size 0 (0x1426041ef), and
//! nothing is read for it (0x14239295a). A material that names none has none: what its file says, an empty name too, takes
//! the place of the picture that the shaders declare (0x142618250). A place without a picture gets one dot of zeros
//! (0x142401cea to 0x142401d24, made at 0x142388520). Its shaders then calculate with that: a slope of (-1, -1, 0)
//! without gloss and glow, no metal and no light that comes from all sides (model_common.fxh, functions_pbr.fxh).
//!
//! Anno 1800 does so for every map that is switched on and that the file names; for one that it leaves out the shaders
//! declare a picture. The open fails (0x141f78dc2) and the request is marked done all the same (0x141f78f95), nothing is
//! uploaded for its empty list (0x141d5ad90), so the texture has no view (0x141d68934), and the binder does not ask which
//! map it is: it takes the view of nothing (0x141d42fb6, 0x141d54590). That such a view reads zeros is a rule of
//! Direct3D 12 (CreateShaderResourceView without a resource), not of the exe. ANNO1800-MGR-TextureManager.md, 9.1.
use crate::game::{Game, Which};
use crate::layers::Layers;
use crate::material::{DIFFUSE, HEIGHT, METALLIC, NORMAL};
use crate::program::Program;
use crate::templates::Fields;

/// `xor edx, edx` and the call that fills 0x180 bytes with that number: what the stand-in is made of.
const FILLED: (u64, &str) = (0x1_4238_852C, "33d2488d4c246041b880010000e8????????");
/// Its form 5 (four bytes for each dot, `r8b`), those bytes, one dot, and where the binder takes it from.
const MADE: (u64, &str) = (
    0x1_4238_8698,
    "41b00589442450ba01000000488d4424604889442440c744243801000000c744243001000000c744242804000000\
     e8????????48898398020000",
);

/// Anno 1800 has no picture for it but a view of nothing, which Direct3D reads as zeros: `xor edx, edx` (no resource)
/// of the view for a flat picture (4), kept at +148h, where the binder takes it (0x141d42eb0).
const VIEWED: (u64, &str) =
    (0x1_41D5_4661, "4c8d8f48010000c745bb040000004c8d45b733d2488bcbe8????????");

/// The one dot that the *game* samples in place of a texture that is not there. An error, where its exe does not say so
/// any more: then nobody knows what it draws, and what needs it is not drawn.
pub fn picture(game: &Game) -> Result<[u8; 4], String> {
    let program = Program::open(&game.exe())?;
    let is_there = |(at, code): (u64, &str)| program.located(at, code).is_some();
    let is_zero = match game.which {
        Which::Anno117 => is_there(FILLED) && is_there(MADE),
        Which::Anno1800 => is_there(VIEWED),
    };
    is_zero.then_some([0; 4]).ok_or_else(|| "what is drawn for a texture that is not there".into())
}

/// Which of them a material samples. `Material::missing` has the names of those that are named.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Zeros {
    pub diffuse: bool,
    pub normal: bool,
    pub metallic: bool,
    pub height: bool,
    /// Where water flows to.
    pub flow: bool,
    /// The ripples that the wind draws. Cloth without a picture for them has zeros in both games.
    pub ripples: bool,
}

impl Zeros {
    /// *maps*: the shipped files of colour, normal and metal.
    pub(crate) fn of(
        fields: &Fields,
        which: Which,
        [diffuse, normal, metallic]: [&Option<String>; 3],
        layers: &Layers,
    ) -> Self {
        let is_117 = which == Which::Anno117;
        let is_there = |names: &[&str]| {
            is_117
                || names.iter().any(|own| fields.counts(own) && !fields.node.value(own).is_empty())
        };
        let lacks = |map: &Option<String>, switch, names: &[&str]| {
            map.is_none() && fields.is_on(switch) && is_there(names)
        };
        let water = layers.water.as_ref().filter(|own| own.film.is_none());
        Self {
            diffuse: lacks(diffuse, "diffuse_enabled", DIFFUSE),
            normal: lacks(normal, "normal_enabled", NORMAL),
            metallic: lacks(metallic, "metallic_tex_enabled", METALLIC),
            height: lacks(&layers.height, "height_map_enabled", HEIGHT),
            flow: water.is_some_and(|own| lacks(&own.flow, "flow_map_enabled", &["cwaterflowtex"])),
            ripples: is_there(&["cclothrippletex", "cwindrippletex"])
                && layers.ripples.as_ref().is_some_and(|own| own.texture.is_none()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfg::Node;
    use crate::templates::Asked;

    #[test]
    fn both_installed_games_draw_zeros_for_what_is_not_there() {
        for name in ["Anno 1800", "Anno 117 - Pax Romana"] {
            let folder = format!("C:/Program Files (x86)/Steam/steamapps/common/{name}");
            let Ok(game) = Game::open(folder.as_ref()) else { continue };
            assert_eq!(picture(&game), Ok([0; 4]), "{name}");
        }
    }

    #[test]
    #[ignore = "reads all .cfg of the installed Anno 1800"]
    fn what_anno_1800_names_and_does_not_ship() {
        let folder = "C:/Program Files (x86)/Steam/steamapps/common/Anno 1800";
        let game = Game::open(folder.as_ref()).unwrap();
        let (mut count, mut all) = (0, 0);
        for (cfg, bytes) in game.all(|name| name.ends_with(".cfg")) {
            let Ok(bytes) = bytes else { continue };
            let root = Node::read(&String::from_utf8_lossy(&bytes));
            let main = root.find("config");
            let models = main.and_then(|own| own.child("models"));
            for own in models.into_iter().flat_map(|own| &own.children) {
                for own in
                    crate::material::listed(&root, own, crate::shaders::Class::Model, &cfg, &game)
                {
                    all += 1;
                    if own.zeros != Zeros::default() {
                        count += 1;
                        eprintln!("ZEROS {cfg} {:?} {:?}", own.zeros, own.missing);
                    }
                }
            }
        }
        eprintln!("ZEROS {count} of {all}");
        assert!(count > 0 && count < all);
    }

    #[test]
    fn anno_1800_samples_zeros_for_each_map_that_is_named() {
        let of = |named: &str| {
            let field = |(name, text): (&str, &str)| Node {
                name: name.into(),
                text: text.into(),
                ..Node::default()
            };
            let all = [("normal_enabled", "1"), ("metallic_tex_enabled", "1"), (named, "a.psd")];
            let node = Node { children: all.map(field).to_vec(), ..Node::default() };
            let fields = Fields { node: &node, templates: Vec::new(), asked: Asked::All };
            Zeros::of(&fields, Which::Anno1800, [&None; 3], &Layers::default())
        };
        let none = Zeros::default();
        assert_eq!(of("cmodelmetallictex"), Zeros { metallic: true, ..none });
        assert_eq!(of("cmodelnormaltex"), Zeros { normal: true, ..none });
        assert_eq!(of("cmodeldifftex"), none, "its switch is not on");
    }

    #[test]
    fn only_anno_117_samples_every_map_that_is_not_there() {
        let field = |(name, text): (&str, &str)| Node {
            name: name.into(),
            text: text.into(),
            ..Node::default()
        };
        let of = |which, named: &str, metal: Option<&str>| {
            let on =
                ["diffuse_enabled", "normal_enabled", "metallic_tex_enabled"].map(|own| (own, "1"));
            let all = on.into_iter().chain([("height_map_enabled", "0"), ("cmodeldifftex", named)]);
            let node = Node { children: all.map(field).collect(), ..Node::default() };
            let fields = Fields { node: &node, templates: Vec::new(), asked: Asked::All };
            let metal = metal.map(str::to_owned);
            Zeros::of(&fields, which, [&None, &None, &metal], &Layers::default())
        };
        let (none, slope) =
            (Zeros::default(), Zeros { diffuse: true, normal: true, ..Zeros::default() });
        assert_eq!(of(Which::Anno117, "", Some("metal_0.dds")), slope);
        assert_eq!(of(Which::Anno117, "", None), Zeros { metallic: true, ..slope });
        assert_eq!(of(Which::Anno1800, "", None), none);
        assert_eq!(of(Which::Anno1800, "a.psd", None), Zeros { diffuse: true, ..none });
    }
}
