//! Which shader draws a material, and what the shipped shaders say about its transparency, colours and textures.
//!
//! The exe has a function for each class of entries that turns a ShaderID into the path of an effect. Their addresses
//! are written here, their instructions are checked, and the table itself is read from the exe of the installation
//! (app/effect_lookup.py tells how each was found). What cannot be read is told in `not_found` and stays open.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::casters::Casters;
use crate::cfg::Node;
use crate::contact_shadow_117::is_lit_alone;
use crate::game::{Game, Which};
use crate::gbuffer_117::{self, Way};
use crate::layers::Rooms;
use crate::operands::written;
use crate::planet_clouds;
use crate::planet_water::{self, Written};
use crate::plants::{self, Rule, Wind};
use crate::program::Program;
use crate::prop_colors::PropColors;
use crate::sides::{self, Fronts, Sides};
use crate::surface::{Back, Rules};
use crate::templates::Templates;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    Model,
    Decal,
    Cloth,
    Billboard,
}

#[derive(Clone, Copy)]
enum Function {
    /// Looks for the ShaderID in a table. With its whole code.
    Table(u64, &'static str),
    /// Always answers the same path.
    Constant(u64),
}

const TABLE_1800: &str = "83fa?? 7322 4c8d0d???????? 33c9 498bc1 4c8d05???????? 3910 7413 ffc1 4883c0?? 493bc0 7cf1 \
    488d05???????? c3 4863c1 488d0440 498b44c1?? c3";
const MODELS_117: &str = "83fa?? 7322 4c8d0d???????? 31c9 4c89c8 4c8d05???????? 3910 7413 ffc1 4883c0?? 4c39c0 7cf1 \
    488d05???????? c3 4863c1 488d0440 498b44c1?? c3";
const DECALS_117: &str = "b8???????? 2b05???????? 39c2 7322 4c8d0d???????? 31c9 4c89c8 4c8d05???????? 3910 7413 ffc1 \
    4883c0?? 4c39c0 7cf1 488d05???????? c3 4863c1 488d0440 498b44c1?? c3";

fn functions(which: Which) -> &'static [(Class, Function)] {
    match which {
        Which::Anno1800 => &[
            (Class::Model, Function::Table(0x1_41cb_0260, TABLE_1800)),
            (Class::Decal, Function::Table(0x1_41c9_f4a0, TABLE_1800)),
            (Class::Cloth, Function::Constant(0x1_41c3_7150)),
            (Class::Billboard, Function::Constant(0x1_41c3_7130)),
        ],
        Which::Anno117 => &[
            (Class::Model, Function::Table(0x1_4ab4_e9b0, MODELS_117)),
            (Class::Decal, Function::Table(0x1_4a4d_a2a0, DECALS_117)),
            (Class::Cloth, Function::Constant(0x1_422a_bd10)),
        ],
    }
}

// Anno 1800. app/effect_lookup.py, app/decal_details_1800.py and app/model_random.py tell how they were found.
/// Each is a place in the code and the instructions there; the first one loads the address of the list or text.
type Pointer = (u64, &'static str);
const PROP_TYPES: Pointer = (0x1_41f0_52f8, "4c8d35???????? 4c8b6c2468 488b742460");
const PROP_EFFECTS: Pointer = (0x1_41f0_6fa3, "4c8d25???????? 660f1f440000 488b03 498b3c06");
const MOST_PROPS: u64 = 64; // where the search ends if the table does not
const DETAIL_NAME: Pointer = (0x1_41df_f1c2, "488d15???????? 4889542460 48c744246815000000");
const CHANCE: (u64, &str) = (0x1_41cb_cb5e, "b81f85eb51 41f7e1 c1ea05 6bca?? 418bd1 2bd1"); // imul ecx, edx, percent
const CHANCE_DEFAULT: (u64, &str) = (0x1_41cb_e704, "c6436800 c7436c???????? c6437000");

const CLOTH: &str = "data/shaders/fx/cloth.fx";
/// The switch of an effect in which the sky is not mirrored.
const NO_SKY: &str = "BRDF_DISABLE_ENVMAP_REFLECTION";
const EFFECTS: &str = "data/shaders/fx/";
const INCLUDES: &str = "data/shaders/include/";
const PBR: &str = "data/shaders/include/functions_pbr.fxh";

/// What sends a part of a model to the solid ones or the mixed ones (0x141cab7b0): up to ShaderID 15 a number has a
/// bit for each that is always mixed. cmp ecx, 15; ja; mov eax, bits; bt eax, ecx; jb
const MIXED: (u64, &str) = (0x1_41ca_b864, "83f90f 770a b8???????? 0fa3c8 7218");

// app/model_random.py tells how they were found.
const RANDOM_DIVISOR: (u64, &str) =
    (0x1_41ca_b218, "0bc8 b8???????? 41f7e3 03c9 41c1e305 410bca d1ea c1e107");
const RANDOM_MASK: (u64, &str) = (0x1_424b_59c1, "33c8 41c1e104 4103c9 83e1?? 094b14");

// Anno 117. app/window_interior_117.py tells how it was found.
const WALL: u64 = 0x1_4259_5d30;
const WALL_SLOT: usize = 0x73;
const WALL_CODE: &str = "488d05???????? 488945e7 48c745ef40000000 c745f700000000 c745fb00000100 bb01000000 \
    c745ffffff0702 c7450300110000 c6450700 0fb64508 24de 0c5e 884508 c645091e 80650af0 c5f81045e7 c5f97f45e7 4533c9 \
    4c8d45f7 488d55e7 488b0d???????? e8???????? 48898610180000 488d05???????? 488945e7 48c745ef12000000";
const FUNCTIONS: &str = "data/shaders/include/functions.fxh";

#[derive(Debug, Default)]
pub struct Shaders {
    tables: HashMap<(Class, u32), String>,
    constants: HashMap<Class, String>,
    /// The switches of the materials that turn a texture off, by its name in lower case.
    switches: BTreeMap<String, BTreeSet<String>>,
    /// Effects that leave out what is less opaque than `alpha_limit`.
    limited: BTreeSet<String>,
    /// Anno 117: effects that lay their depth before they are lit, and leave out more of it (`laid_limit`).
    first_laid: HashSet<String>,
    /// Between which two alphas that depth goes smoothly from nothing to whole (psBaseDepthOnly in model_common.fxh).
    smoothed: Option<[f64; 2]>,
    /// Anno 117: effects that leave holes in an object of which only a part is seen (ENABLE_USE_ALPHA_DITHERING).
    holed: BTreeSet<String>,
    /// Effects that are always mixed with what is behind them, by their source, for the models of Anno 1800 also by
    /// the exe.
    mixed: HashSet<String>,
    pushes: HashMap<String, f64>,
    /// Anno 117: effects with a sheen (AddSheenToAlbedo), and whether they work it out themselves (skin): then every
    /// material has it, and it comes after the colour of the object.
    sheens: HashMap<String, bool>,
    /// Anno 117: effects that make a plant brighter where it faces the sun.
    sun_spots: HashSet<String>,
    /// Effects of Anno 1800 that damage burns holes into.
    burns: HashSet<String>,
    /// Its shader can lay textures along the ground.
    tiled: HashSet<String>,
    /// Anno 117: effects of decals that can leave the normal or the colour of what lies below.
    leaves_below: HashSet<String>,
    /// Which sides of its faces each effect draws.
    pub(crate) sides: Sides,
    /// What throws a shadow.
    pub(crate) casters: Casters,
    /// Anno 1800: above which level of Shader the mirrored sky stands on a box (`sky_box`).
    pub(crate) sky_box_above: Option<f64>,
    pub alpha_limit: Option<f64>,
    /// Whether cloth too has that limit (Anno 117) and none of its own.
    pub has_one_limit: bool,
    /// Anno 1800: the limit of the effects for a material that says none, by their paths.
    cutoffs: HashMap<String, f64>,
    /// Anno 1800: the effects of the props, by their type in lower case.
    props: HashMap<String, String>,
    /// Anno 1800: how the props are named that grow on the ground decals of a .cfg.
    details: Option<String>,
    /// Anno 1800: by what a random number is divided to tell whether a container shows one of its props, and the chance
    /// of a container that says none.
    pub chance: Option<(u32, u32)>,
    /// What a colour of a file is raised to before a shader gets it.
    pub gamma: Option<f64>,
    /// Up to which gloss the highlights fade out in the effects that ask for it.
    pub zero_gloss_fade: Option<f64>,
    lights: HashMap<String, Rules>,
    corners: HashMap<String, InCorners>,
    traits: HashMap<String, Traits>,
    /// How the two pictures of the ripples on cloth move, for each second and unit of their speed.
    pub ripple_scroll: Option<[f64; 2]>,
    /// Anno 117: `plants::leaf_switches`.
    pub(crate) leaf_switches: Vec<String>,
    /// How many random numbers a model can have, from 0 on. The number picks the column of a palette (number modulo its
    /// columns) and what glows at night (number modulo the three colours of the glow map).
    pub randoms: Option<u32>,
    /// Its picture, until the numbers of the shaders are there.
    wall: Option<String>,
    /// Anno 117: the wall behind windows.
    pub rooms: Option<Rooms>,
    /// Anno 1800.
    pub prop_colors: Option<PropColors>,
    /// Anno 1800: what the shader of the sea on the world map says itself.
    pub planet: Option<Written>,
    /// The same of the sheet of clouds over it.
    pub clouds: Option<planet_clouds::Written>,
    /// How far a vertex that lies on the ground is above it.
    pub ground_lift: Option<f64>,
    pub templates: Templates,
    pub not_found: Vec<String>,
}

/// What the source of an effect says about the shade in corners.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct InCorners {
    /// Its light takes the shade.
    pub takes: bool,
    /// Anno 117.
    pub way: Option<Way>,
    /// The same: it is lit without the shared pictures, and with what those know (`contact_shadow_117`).
    pub is_lit_alone: bool,
}

/// What the source of an effect says about more than the light.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Traits {
    pub has_rooms: bool,
    pub wind: Wind,
    /// Props of Anno 1800.
    pub alpha: Option<Rule>,
    /// The diffuse texture is multiplied by the colour of the object and this.
    pub object_color: Option<f64>,
    /// Props of Anno 1800: the shader never uses the material's own colour, also when a file names one.
    pub is_uncolored: bool,
}

fn relative(code: &[u8], at: usize, function: u64) -> Option<u64> {
    let step = i32::from_le_bytes(code.get(at + 3..at + 7)?.try_into().ok()?);
    (function + at as u64 + 7).checked_add_signed(i64::from(step))
}

/// The address that the first instruction at *own* loads.
fn target(program: &Program, own: Pointer) -> Option<u64> {
    let (at, code) = program.located(own.0, own.1)?;
    relative(&code, 0, at)
}

/// The names of the types of props of Anno 1800, by their numbers.
pub(crate) fn prop_types(program: &Program) -> Option<Vec<String>> {
    let list = target(program, PROP_TYPES)?;
    let name = |index| {
        program
            .text(program.exactly(list + index * 8).map(u64::from_le_bytes).filter(|&at| at != 0)?)
    };
    Some((0..MOST_PROPS).map_while(name).collect())
}

fn effect_path(program: &Program, address: u64) -> Option<String> {
    let path = program.wide_text(address)?.replace('\\', "/").to_lowercase();
    path.ends_with(".fx").then(|| path.trim_start_matches("./").to_string())
}

/// `lea rax, [path]; ret`
fn constant(program: &Program, function: u64) -> Option<String> {
    effect_path(program, target(program, (function, "488d05????????c3"))?)
}

/// A search through records of a number and pointers, told by its instructions.
fn table(program: &Program, function: u64, code: &str) -> Option<Vec<(u32, String)>> {
    let (function, code) = program.located(function, code)?;
    let find = |wanted: &[u8]| code.windows(wanted.len()).position(|part| part == wanted);
    let first = relative(&code, find(&[0x4c, 0x8d, 0x0d])?, function)?; // lea r9, [first]
    let last = relative(&code, find(&[0x4c, 0x8d, 0x05])?, function)?; // lea r8, [end]
    let step = u64::from(*code.get(find(&[0x48, 0x83, 0xc0])? + 3)?); // add rax, step
    let path = u64::from(*code.get(find(&[0x49, 0x8b, 0x44, 0xc1])? + 4)?); // mov rax, [r9 + rax * 8 + path]
    if step == 0 || step % 8 != 0 || last <= first || (last - first) % step != 0 || path + 8 > step
    {
        return None;
    }
    (first..last)
        .step_by(step as usize)
        .map(|record| {
            let number = u32::from_le_bytes(program.exactly(record)?);
            let pointer = u64::from_le_bytes(program.exactly(record + path)?);
            Some((number, effect_path(program, pointer)?))
        })
        .collect()
}

/// A shader's text without its remarks.
pub(crate) fn code_of(text: &str) -> String {
    let (mut found, mut rest) = (String::with_capacity(text.len()), text);
    while let Some(at) = rest.find('/') {
        let (before, after) = rest.split_at(at);
        found.push_str(before);
        if after.starts_with("//") {
            rest = after.find('\n').map_or("", |end| &after[end..]);
        } else if let Some(inside) = after.strip_prefix("/*") {
            let end = inside.find("*/").unwrap_or(inside.len());
            found.extend(inside[..end].matches('\n'));
            rest = inside.get(end + 2..).unwrap_or("");
        } else {
            found.push('/');
            rest = &after[1..];
        }
    }
    found.push_str(rest);
    found
}

/// What `#define name` says; "" for one without a value.
pub(crate) fn defined<'a>(code: &'a str, name: &str) -> Option<&'a str> {
    code.lines().find_map(|line| {
        let line = line.trim_start().strip_prefix('#')?.trim_start().strip_prefix("define")?;
        let rest = line.strip_prefix(char::is_whitespace)?.trim_start().strip_prefix(name)?;
        (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
    })
}

/// Whether an effect is mixed with what is behind it whatever its material says: it asks for that itself, or it has no
/// state to be drawn in that does not mix. One with both, by a number or by a switch, leaves it to the material.
/// Pictures of the surroundings in water (Reflection, ScreenSpaceReflect) are passes of their own.
fn is_always_mixed(code: &str) -> bool {
    if always_defined(code).contains("FORCE_ALPHA_BLEND") {
        return true;
    }
    let mixes = |name: &str| {
        let blocks = code.split("renderstateblock").skip(1);
        let own = blocks.filter_map(|own| own.split_once('{')).find(|own| own.0.trim() == name);
        own.is_some_and(|own| {
            own.1.split('}').next().is_some_and(|own| own.contains("_ALPHA_BLEND_STATES"))
        })
    };
    let mut is_drawn = false;
    for own in code.split("\ntechnique").skip(1) {
        let Some((name, own)) = own.split_once('{') else { continue };
        for state in own.split("SetStateBlock(").skip(1).filter(|_| !name.contains("Reflect")) {
            if own.contains("#if")
                || !state.split([',', ')']).next().is_some_and(|own| mixes(own.trim()))
            {
                return false;
            }
            is_drawn = true;
        }
    }
    is_drawn
}

/// A source without any spaces.
pub(crate) fn squeezed(code: &str) -> String {
    code.chars().filter(|letter| !letter.is_whitespace()).collect()
}

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

pub(crate) fn word(text: &str) -> &str {
    text.split(|letter| !is_word(letter)).next().unwrap_or("")
}

/// `Texture2D name { ... define = SWITCH ... }`
fn declared(code: &str, switches: &mut BTreeMap<String, BTreeSet<String>>) {
    for own in code.split("Texture2D").skip(1) {
        let name = word(own.trim_start());
        let Some(body) = own.trim_start()[name.len()..].trim_start().strip_prefix('{') else {
            continue;
        };
        let Some(end) = body.find(['{', '}']).filter(|&end| body[end..].starts_with('}')) else {
            continue;
        };
        for (at, _) in body[..end].match_indices("define") {
            if body[..at].ends_with(is_word) {
                continue;
            }
            if let Some(value) = body[at + 6..end].trim_start().strip_prefix('=') {
                let switch = word(value.trim_start());
                if !switch.is_empty() {
                    switches.entry(name.to_lowercase()).or_default().insert(switch.to_lowercase());
                }
            }
        }
    }
}

/// The number that a compiled effect has for a define of its own: the first one behind the name.
fn compiled(data: &[u8], name: &str) -> Option<f64> {
    let wanted = [name.as_bytes(), &[0]].concat();
    data.windows(wanted.len()).enumerate().filter(|(_, part)| *part == wanted).find_map(
        |(at, _)| {
            let tail = &data[at + wanted.len()..data.len().min(at + wanted.len() + 79)];
            let first = tail.iter().position(u8::is_ascii_digit)?;
            let number: String = tail[first..]
                .iter()
                .take_while(|byte| byte.is_ascii_digit() || **byte == b'.')
                .map(|&byte| char::from(byte))
                .collect();
            number.trim_end_matches('.').parse().ok()
        },
    )
}

/// The default in `float name { ... default = 0.1 }`.
fn default(code: &str, name: &str) -> Option<f64> {
    code.match_indices(name).find_map(|(at, _)| {
        let body = code[at + name.len()..].trim_start().strip_prefix('{')?;
        let body = &body[..body.find('}')?];
        let value = body[body.rfind("default")? + 7..].trim_start().strip_prefix('=')?;
        value
            .trim_start()
            .split([',', ';', '\n'])
            .next()?
            .trim()
            .trim_end_matches(['f', 'F'])
            .parse()
            .ok()
    })
}

/// The exponent in `GammaToLinear(float x) { return AbsPow(x, 2.2); }`.
fn gamma(code: &str) -> Option<f64> {
    let own = &code[code.find("GammaToLinear(float ")?..];
    let own = &own[own.find('{')? + 1..];
    let value = own.trim_start().strip_prefix("return")?.trim_start().strip_prefix("AbsPow(x,")?;
    value[..value.find(')')?].trim().trim_end_matches(['f', 'F']).parse().ok()
}

/// The names of the sources that *fits*, and of all that include one of those.
fn included_by(codes: &HashMap<String, String>, fits: impl Fn(&str) -> bool) -> HashSet<String> {
    let mut found: HashSet<String> =
        codes.iter().filter(|own| fits(own.1)).map(|own| own.0.clone()).collect();
    loop {
        let file = |name: &str| name.rsplit('/').next().unwrap_or(name).to_owned();
        let known: HashSet<String> = found.iter().map(|own| file(own)).collect();
        let more = codes.iter().filter(|own| included(own.1).any(|name| known.contains(name)));
        let before = found.len();
        found.extend(more.map(|own| own.0.clone()).collect::<Vec<_>>());
        if found.len() == before {
            return found;
        }
    }
}

/// The file names that a source includes.
pub(crate) fn included(code: &str) -> impl Iterator<Item = &str> {
    let lines = code.lines().filter_map(|line| {
        line.trim_start().strip_prefix('#')?.trim_start().strip_prefix("include")
    });
    lines.filter_map(|rest| rest.split('"').nth(1)?.rsplit(['/', '\\']).next())
}

/// The switches that a source sets whatever its conditions say.
fn always_defined(code: &str) -> BTreeSet<&str> {
    let (mut found, mut depth) = (BTreeSet::new(), 0_usize);
    for line in
        code.lines().filter_map(|line| Some(line.trim_start().strip_prefix('#')?.trim_start()))
    {
        match word(line) {
            "if" | "ifdef" | "ifndef" => depth += 1,
            "endif" => depth = depth.saturating_sub(1),
            "define" if depth == 0 => drop(found.insert(word(line["define".len()..].trim_start()))),
            _ => {}
        }
    }
    found
}

/// The same, to keep.
pub(crate) fn set_always(code: &str) -> BTreeSet<String> {
    always_defined(code).into_iter().map(str::to_owned).collect()
}

/// How a source treats the normals of faces seen from behind: `if (!isFrontFace)` turns them, a further condition
/// behind it asks the material.
fn back(code: &str) -> Back {
    let squeezed: String = code.chars().filter(|letter| !letter.is_whitespace()).collect();
    let squeezed = squeezed.to_lowercase();
    let mut found = Back::Kept;
    for (at, _) in squeezed.match_indices("if(!") {
        let rest = squeezed[at + 4..].trim_start_matches("input.");
        match rest.strip_prefix("isfrontface") {
            Some(rest) if rest.starts_with(')') => return Back::Turned,
            Some(rest) if rest.starts_with("&&") => found = Back::Asked,
            _ => {}
        }
    }
    found
}

/// Whether a source has a gloss without a normal map: `gloss = cGlossinessFactor`, or a `float gloss = 1.0` that is
/// multiplied by it further down (the ground pictures of both games, the skin of 117).
fn is_glossy_bare(code: &str) -> bool {
    let squeezed: String = code.chars().filter(|letter| !letter.is_whitespace()).collect();
    let begins_whole = squeezed.contains("floatgloss=1.0;");
    squeezed.match_indices("gloss=").any(|(at, sign)| {
        let own = squeezed[at + sign.len()..].split(';').next().unwrap_or("");
        let is_own = !own.contains('*') || begins_whole && own.starts_with("saturate(gloss*");
        own.contains("cGlossinessFactor") && is_own
    })
}

/// The number in `LinearStep(0.0, 0.25, 1.0 - roughness)`.
fn zero_gloss_fade(code: &str) -> Option<f64> {
    let squeezed: String = code.chars().filter(|letter| !letter.is_whitespace()).collect();
    let (_, rest) = squeezed.split_once("LinearStep(0.0,")?;
    rest.split_once(",1.0-roughness)")?.0.trim_end_matches('f').parse().ok()
}

/// How many random numbers a model can have.
fn randoms(which: Which, program: &Program) -> Option<u32> {
    match which {
        Which::Anno1800 => {
            // mov eax, factor: a division, written as a multiplication that is taken 33 bits down.
            let [factor] =
                written(program, RANDOM_DIVISOR.0, RANDOM_DIVISOR.1, [3])?.map(u32::from_le_bytes);
            (factor > 0).then(|| ((1_u64 << 33) as f64 / f64::from(factor)).round() as u32)
        }
        Which::Anno117 => {
            // and ecx, mask: the bits that are kept
            let (_, code) = program.located(RANDOM_MASK.0, RANDOM_MASK.1)?;
            let mask = u32::from(code[11]);
            (mask > 0).then(|| (mask >> mask.trailing_zeros()) + 1)
        }
    }
}

/// The picture that the exe loads for cWindowInteriorTex: `lea rax, [path]` ... `lea rax, [name of the slot]`.
fn wall(program: &Program) -> Option<String> {
    let (address, code) = program.located(WALL, WALL_CODE)?;
    let pointed = |at: usize| relative(&code, at, address);
    (program.text(pointed(WALL_SLOT)?)? == "cWindowInteriorTex").then_some(())?;
    program.wide_text(pointed(0)?)
}

/// The two numbers in `RippleCoord.xy = ... cRippleSpeed) * 0.05;`.
fn ripple_scroll(code: &str) -> Option<[f64; 2]> {
    let tight = squeezed(code);
    let number = |pair: &str| {
        let own = tight.split_once(&format!("RippleCoord.{pair}="))?.1.split(';').next()?;
        own.rsplit_once('*')?.1.parse().ok()
    };
    Some([number("xy")?, number("zw")?])
}

/// Whether a source calls what the models of a game share to sample their colour texture.
fn takes_diffuse(code: &str) -> bool {
    ["GetDiffuseColor", "psBaseDiffuse"].iter().any(|name| {
        code.match_indices(name).any(|(at, _)| {
            let is_whole = !code[..at].ends_with(is_word);
            is_whole && code[at + name.len()..].trim_start().starts_with('(')
        })
    })
}

/// Of the passes that buildings and decals are drawn in: model_common.fxh, GetDiffuseColor.
fn deferred_detail(common: &str) -> Option<f64> {
    common.split("USING_DEFERRED_SHADING").skip(1).find_map(|own| {
        let own =
            own.trim_start().strip_prefix("float")?.trim_start().strip_prefix("mipBiasFactor")?;
        let own = own.trim_start().strip_prefix('=')?.split(';').next()?;
        own.trim().trim_end_matches('f').parse().ok()
    })
}

/// The number in `const float NAME = 0.6;`.
fn constant_number(code: &str, name: &str) -> Option<f64> {
    code.match_indices(name).find_map(|(at, _)| {
        let value = code[at + name.len()..].trim_start().strip_prefix('=')?;
        value.split(';').next()?.trim().trim_end_matches('f').parse().ok()
    })
}

/// The number behind *words* in a source without spaces.
fn number_after(source: &str, words: &str) -> Option<f64> {
    let (_, after) = source.split_once(words)?;
    let end =
        after.find(|letter: char| !letter.is_ascii_digit() && letter != '.').unwrap_or(after.len());
    after[..end].parse().ok()
}

/// Whether a source calculates with cDiffuseColor and does not only declare it (`float3 cDiffuseColor;`).
fn uses_color(code: &str) -> bool {
    let mut before = code.split("cDiffuseColor").collect::<Vec<_>>();
    before.pop();
    let is_word = |own: char| own.is_alphanumeric() || own == '_';
    before.iter().any(|own| own.trim_end().ends_with(|own: char| !is_word(own)))
}

/// The number in `diffuseMap.rgb * input.ObjectColor.rgb * 2.0`.
fn object_color(code: &str) -> Option<f64> {
    let tight = squeezed(code);
    let own = tight.split_once("diffuseMap.rgb*input.ObjectColor.rgb*")?.1;
    own.split(')').next()?.trim_end_matches('f').parse().ok()
}

impl Shaders {
    /// Read them from the installation of *game*.
    pub fn read(game: &Game) -> Self {
        let mut own = Self { has_one_limit: game.which == Which::Anno117, ..Self::default() };
        let program = Program::open(&game.exe());
        match &program {
            Ok(program) => own.effects(game.which, program),
            Err(problem) => own.not_found.push(problem.clone()),
        }
        let is_source = |name: &str| {
            name.starts_with("data/shaders/")
                && [".fx", ".fxh", ".fxm"].iter().any(|ending| name.ends_with(ending))
        };
        let (mut limits, mut codes) = (HashMap::new(), HashMap::new());
        for (name, bytes) in game.all(is_source) {
            let Ok(bytes) = bytes else {
                own.not_found.push(name);
                continue;
            };
            let code = code_of(&String::from_utf8_lossy(&bytes));
            declared(&code, &mut own.switches);
            if defined(&code, "USE_ALPHA_REF").is_some() {
                own.limited.insert(name.clone());
            }
            if game.which == Which::Anno117
                && defined(&code, "ENABLE_USE_ALPHA_DITHERING").is_some()
            {
                own.holed.insert(name.clone());
            }
            // Its own text asks for it (model_lowpoly.fx). cloth.fx clips only its mirror picture and its shadow.
            if game.which == Which::Anno117
                && name.ends_with(".fx")
                && code.contains("DitheredClip(input.Position.xy, input.Color.a")
            {
                own.holed.insert(name.clone());
            }
            if name.ends_with(".fx") && is_always_mixed(&code) {
                own.mixed.insert(name.clone());
            }
            if name.ends_with(".fx") && code.contains("ENABLE_SUN_LIT_SPOT_MATERIAL_PARAMETERS") {
                own.sun_spots.insert(name.clone());
            }
            if name.ends_with(".fx") && code.contains("cDontRenderNormal)") {
                own.leaves_below.insert(name.clone());
            }
            if name.ends_with(".fx") && code.contains("ENABLE_WORLD_SPACE_TILING_PARAMETERS") {
                own.tiled.insert(name.clone());
            }
            if game.which == Which::Anno117 && name.ends_with(".fx") && defines(&code, FIRST_LAID) {
                own.first_laid.insert(name.clone());
            }
            if name.ends_with(".fx") && code.contains("ENABLE_SHEEN_MATERIAL_PARAMETERS") {
                own.sheens.insert(name.clone(), code.contains("AddSheenToAlbedo("));
            }
            if let Some(value) = defined(&code, "ALPHA_REF") {
                limits.insert(name.clone(), value.trim_end_matches(['f', 'F']).parse().ok());
            }
            if name == FUNCTIONS {
                own.gamma = gamma(&code);
            }
            if game.which == Which::Anno1800
                && let Some(limit) = default(&code, "cAlphaRef")
            {
                own.cutoffs.insert(name.clone(), limit);
            }
            codes.insert(name, code);
        }
        if game.which == Which::Anno1800 {
            // Anno1800.exe switches it on for every model; model_lowpoly.fx takes it back.
            let lit =
                included_by(&codes, |code| code.contains("ApplyModelDamage(psBase.LitResult"));
            let stays = |own: &String| {
                own.ends_with(".fx") && !codes[own].contains("#undef VOLUME_DAMAGE_EFFECT")
            };
            own.burns = lit.into_iter().filter(stays).collect();
        }
        own.lights(game.which, &codes);
        own.effects_beyond_light(game.which, &codes);
        own.pushes = crate::shadow_push::of_all(&codes);
        let mut followed = sides::read(game.which, program.as_ref().ok(), &codes);
        own.sides = followed.sides;
        own.not_found.append(&mut followed.not_found);
        let models = own.tables.keys().filter(|own| own.0 == Class::Model);
        let numbers: Vec<u32> = models.map(|own| own.1).collect();
        let (casters, mut missing) =
            Casters::read(game.which, program.as_ref().ok(), &numbers, &followed.steps);
        own.casters = casters;
        codes.iter().for_each(|(name, code)| own.casters.notes(name, code));
        own.not_found.append(&mut missing);
        let source = |name: &str| {
            codes.get(&format!("{INCLUDES}{name}")).map_or(String::new(), |code| squeezed(code))
        };
        own.ground_lift = match game.which {
            Which::Anno1800 => {
                number_after(&source("model_base.fxh"), "SampleTerrainHeightMap(vertexPosWS)+")
            }
            Which::Anno117 => number_after(
                &source("functions_terrain.fxh"),
                "newY=SampleTerrainHeightMap(posWS,respectCoarseDispl)+",
            ),
        };
        if own.ground_lift.is_none() {
            own.not_found.push("the height of vertices on the ground".into());
        }
        if game.which == Which::Anno1800 {
            if let Ok(program) = &program {
                let code = |name: String| codes.get(&name).map_or("", String::as_str);
                let effect = code(format!("{EFFECTS}{}", planet_water::EFFECT));
                let found = Written::read(program, effect, code(format!("{INCLUDES}defines.fxh")));
                let there = found.and_then(|own| {
                    // The exe names what the artists worked on, like the files do.
                    let noise = game.pick(&own.noise).ok_or(own.noise)?;
                    Ok(Written { noise, ..own })
                });
                match there {
                    Ok(found) => own.planet = Some(found),
                    Err(place) => own.not_found.push(format!("the sea of the world map: {place}")),
                }
            }
            let effect = codes.get(&format!("{EFFECTS}{}", planet_clouds::EFFECT));
            match planet_clouds::Written::read(effect.map_or("", String::as_str)) {
                Ok(found) => own.clouds = Some(found),
                Err(place) => {
                    own.not_found.push(format!("the clouds of the world map: {place}"));
                }
            }
            own.prop_colors =
                program.ok().and_then(|own| PropColors::read(&own, &source("functions_prop.fxh")));
            if own.prop_colors.is_none() {
                own.not_found.push("the colours of the props".into());
            }
        }
        if game.which == Which::Anno1800 {
            let code = codes.get(&format!("{INCLUDES}functions_pbr_lighting.fxh"));
            own.sky_box_above = code.and_then(|code| crate::sky_box::above(code));
            if own.sky_box_above.is_none() {
                own.not_found.push("the box on which the sky is mirrored".into());
            }
        }
        if game.which == Which::Anno117 {
            own.smoothed = smoothed(&source("model_common.fxh"));
            if own.smoothed.is_none() {
                own.not_found.push("how sharp the holes of leaves are".into());
            }
        }
        own.templates = Templates::read(game);
        own.not_found.append(&mut own.templates.not_found);
        own.alpha_limit = match game.which {
            Which::Anno1800 => limits.remove("data/shaders/include/model_materials.fxh").flatten(),
            // Its header leaves the number to the compiler, which wrote it into what it made.
            Which::Anno117 => {
                limits.remove("data/shaders/include/defines.fxh").flatten().or_else(|| {
                    let mut names: Vec<&str> =
                        game.names().filter(|name| name.ends_with(".fxo")).collect();
                    names.sort_unstable();
                    names
                        .iter()
                        .find_map(|name| compiled(&game.bytes(name).ok()?, "MATERIAL_ALPHA_REF"))
                })
            }
        };
        for (what, is_there) in [
            ("the exponent of GammaToLinear", own.gamma.is_some()),
            ("the alpha limit of the shaders", own.alpha_limit.is_some()),
            ("the alpha limit of cloth", own.has_one_limit || own.cutoffs.contains_key(CLOTH)),
            ("the fade of highlights without gloss", own.zero_gloss_fade.is_some()),
            ("switches of the textures", !own.switches.is_empty()),
        ] {
            if !is_there {
                own.not_found.push(what.into());
            }
        }
        own
    }

    /// What the sources of the effects say about the light. *codes*: all sources without their remarks.
    fn lights(&mut self, which: Which, codes: &HashMap<String, String>) {
        let by_name: HashMap<&str, &str> = codes
            .iter()
            .map(|(path, code)| (path.rsplit('/').next().unwrap_or(path), code.as_str()))
            .collect();
        let lighting = by_name.get("functions_pbr_lighting.fxh").copied().unwrap_or("");
        self.zero_gloss_fade = zero_gloss_fade(lighting);
        let honours_sky = lighting.lines().any(|line| {
            let line = line.trim_start().strip_prefix('#').map(str::trim_start);
            line.and_then(|line| line.strip_prefix("ifndef"))
                .is_some_and(|rest| word(rest.trim_start()) == NO_SKY)
        });
        let common = by_name.get("model_common.fxh").copied().unwrap_or("");
        for (path, code) in codes.iter().filter(|(path, _)| path.ends_with(".fx")) {
            let set = always_defined(code);
            let (mut seen, mut open) = (BTreeSet::new(), vec![code.as_str()]);
            let (mut backs, mut is_common, mut samples) = (Vec::new(), false, false);
            while let Some(code) = open.pop() {
                samples |= !std::ptr::eq(code, common) && takes_diffuse(code);
                backs.push(back(code));
                for name in included(code).map(str::to_lowercase) {
                    is_common |= name == "model_common.fxh";
                    if let Some(code) = by_name.get(name.as_str())
                        && seen.insert(name)
                    {
                        open.push(code);
                    }
                }
            }
            // model_common.fxh multiplies the gloss, in 1800 unless an effect forbids it, in 117 if it asks for it.
            let is_multiplied = match which {
                Which::Anno1800 => is_common && defined(code, "DISABLE_GLOSS_FACTOR").is_none(),
                Which::Anno117 => {
                    is_common && code.contains("ENABLE_GLOSS_FACTOR_MATERIAL_PARAMETERS")
                }
            };
            let detail = || {
                let own = defined(code, "OVERRIDE_ALBEDO_MIP_BIAS_FACTOR");
                let own = own.and_then(|own| own.trim_end_matches(['f', 'F']).parse().ok());
                let shared = || samples.then(|| deferred_detail(common)).flatten();
                own.or_else(|| constant_number(code, "mipBiasFactor")).or_else(shared)
            };
            let rules = Rules {
                detail: if which == Which::Anno117 { detail() } else { None },
                has_gloss_factor: is_multiplied
                    || code.contains("cGlossinessFactor")
                        && defined(code, "DISABLE_GLOSS_FACTOR").is_none(),
                is_glossy_bare: is_glossy_bare(code),
                is_smoothed: set.contains("ENABLE_SHADER_AA"),
                back: [Back::Turned, Back::Asked]
                    .into_iter()
                    .find(|own| backs.contains(own))
                    .unwrap_or_default(),
                has_no_sky: honours_sky && set.contains(NO_SKY),
                // What is painted into the ground is lit by the shader of the ground.
                fades: set.contains("BRDF_DISABLE_SPEC_ON_ZERO_GLOSS")
                    || path.ends_with("/decal_terrain.fx")
                        && by_name
                            .get("terrain.fxh")
                            .is_some_and(|own| own.contains("DISABLE_SPEC_ON_ZERO_GLOSS")),
                is_plain: code.contains("cMetallicLowPoly"),
                has_dirt: set.contains("DAMAGE_DIRT"),
            };
            self.lights.insert(path.clone(), rules);
            let name = path.rsplit('/').next().unwrap_or(path);
            let way = if which == Which::Anno117 { gbuffer_117::way(name, &by_name) } else { None };
            // model_water.fx and model_glass.fx of Anno 117 say so for all that they light.
            let is_without = which == Which::Anno117
                && code.split("brdfInput.Flags").skip(1).any(|own| {
                    let own =
                        own.trim_start().strip_prefix('=').and_then(|own| own.split(';').next());
                    own.is_some_and(|own| own.contains("BRDF_FLAG_DISABLE_AO"))
                });
            let takes = !set.contains("DISABLE_SSAO_SAMPLING") && !is_without;
            let is_lit_alone = which == Which::Anno117 && is_lit_alone(code);
            self.corners.insert(path.clone(), InCorners { takes, way, is_lit_alone });
        }
    }

    /// What the sources say about ripples, rooms, wind and the alpha of props.
    fn effects_beyond_light(&mut self, which: Which, codes: &HashMap<String, String>) {
        self.ripple_scroll = codes.get(CLOTH).and_then(|code| ripple_scroll(code));
        if which == Which::Anno117 {
            let code = codes.get(&format!("{INCLUDES}model_base.fxh"));
            self.leaf_switches = code.map(|own| plants::leaf_switches(own)).unwrap_or_default();
            if self.leaf_switches.is_empty() {
                self.not_found
                    .push("which plants have leaves of their own: those do not sway".into());
            }
        }
        for (path, code) in
            codes.iter().filter(|(path, _)| path.starts_with(EFFECTS) && path.ends_with(".fx"))
        {
            let is_prop = which == Which::Anno1800 && path[EFFECTS.len()..].starts_with("prop_");
            // Grass and pebbles are one shared file with switches.
            let mut code = code.clone();
            let shared = included(&code).filter(|name| is_prop && name.starts_with("prop_"));
            let shared: Vec<&String> =
                shared.filter_map(|name| codes.get(&format!("{INCLUDES}{name}"))).collect();
            let is_uncolored = is_prop
                && !uses_color(&code)
                && !included(&code)
                    .filter_map(|name| codes.get(&format!("{INCLUDES}{name}")))
                    .any(|own| uses_color(own));
            shared.into_iter().for_each(|shared| code.push_str(shared));
            let own = Traits {
                has_rooms: code.contains("ENABLE_WINDOW_INTERIOR_PARAMETERS"),
                wind: Wind::read(&code, &self.leaf_switches),
                alpha: if is_prop { Rule::read(&code) } else { None },
                object_color: if is_prop { object_color(&code) } else { None },
                is_uncolored,
            };
            if is_prop && own.alpha.is_none() {
                self.not_found.push(format!("the alpha tests of {path}"));
            }
            self.traits.insert(path.clone(), own);
        }
        if which == Which::Anno117 {
            self.rooms = codes.get(PBR).zip(self.wall.take()).and_then(|(code, wall)| {
                let number = |name| constant_number(code, name);
                Some(Rooms {
                    wall,
                    mip: number("DARKENING_MASK_MIP")?,
                    boost: number("DARKENING_MASK_BOOST")?,
                    darkest: number("MIN_DARKENING_BRIGHTNESS")?,
                    top_down: number("TOPDOWN_WINDOW_SPOT_BRIGHTNESS")?,
                })
            });
            if self.rooms.is_none() {
                self.not_found.push("the rooms behind windows".into());
            }
        }
        for (what, is_there) in [
            ("the ripples of cloth", self.ripple_scroll.is_some()),
            ("how many random numbers models have", self.randoms.is_some()),
        ] {
            if !is_there {
                self.not_found.push(what.into());
            }
        }
    }

    pub(crate) fn corners(&self, effect: &str) -> InCorners {
        self.corners.get(effect).copied().unwrap_or_default()
    }

    pub(crate) fn traits(&self, effect: &str) -> Traits {
        self.traits.get(effect).copied().unwrap_or_default()
    }

    /// Whether the shader of this file name, without its folder, multiplies the gloss by
    /// `cGlossinessFactor`. The usual one of the buildings does not, in neither game.
    pub fn scales_gloss(&self, name: &str) -> bool {
        let is_it = |effect: &str| effect.rsplit('/').next() == Some(name);
        self.lights.iter().any(|own| is_it(own.0) && own.1.has_gloss_factor)
    }

    pub(crate) fn light(&self, effect: &str) -> Rules {
        self.lights.get(effect).copied().unwrap_or_default()
    }

    fn effects(&mut self, which: Which, program: &Program) {
        self.randoms = randoms(which, program);
        if which == Which::Anno1800 {
            self.props(program);
        } else {
            self.wall = wall(program);
        }
        for &(class, function) in functions(which) {
            let is_read = match function {
                Function::Constant(at) => {
                    constant(program, at).map(|path| self.constants.insert(class, path)).is_some()
                }
                Function::Table(at, code) => table(program, at, code)
                    .map(|rows| {
                        self.tables.extend(rows.into_iter().map(|(id, path)| ((class, id), path)))
                    })
                    .is_some(),
            };
            if !is_read {
                self.not_found
                    .push(format!("the effects of {class:?}: another code than expected"));
            }
        }
        if which == Which::Anno1800 {
            self.mixed_models(program);
        }
    }

    fn mixed_models(&mut self, program: &Program) {
        let Some([bits]) = written(program, MIXED.0, MIXED.1, [6]) else {
            return self.not_found.push("which models are always mixed".into());
        };
        let bits = u32::from_le_bytes(bits);
        let is_set = |id: u32| id < u32::BITS && bits >> id & 1 == 1;
        let own =
            self.tables.iter().filter(|((class, id), _)| *class == Class::Model && is_set(*id));
        self.mixed.extend(own.map(|(_, path)| path.clone()));
    }

    fn props(&mut self, program: &Program) {
        let details = target(program, DETAIL_NAME).and_then(|at| program.wide_text(at));
        self.details = details.filter(|name| name.contains("{}"));
        let percent = program.located(CHANCE.0, CHANCE.1).map(|(_, code)| u32::from(code[13]));
        let without = written(program, CHANCE_DEFAULT.0, CHANCE_DEFAULT.1, [7]);
        self.chance = percent.zip(without.map(|[own]| u32::from_le_bytes(own)));
        let effects = target(program, PROP_EFFECTS);
        for (index, name) in prop_types(program).unwrap_or_default().into_iter().enumerate() {
            let pointer = effects
                .and_then(|list| program.exactly(list + index as u64 * 8))
                .map(u64::from_le_bytes);
            match pointer.and_then(|at| effect_path(program, at)) {
                Some(effect) => drop(self.props.insert(name.to_lowercase(), effect)),
                None => self.not_found.push(format!("the effect of {name}")),
            }
        }
        for (what, is_there) in [
            ("the effects of the props", !self.props.is_empty()),
            ("the name of the props on decals", self.details.is_some()),
            ("the chance of a container's props", self.chance.is_some()),
        ] {
            if !is_there {
                self.not_found.push(what.into());
            }
        }
    }

    /// The path of the effect that draws a prop of that type; "" where the exe has none.
    pub fn prop_effect(&self, kind: &str) -> &str {
        self.props.get(&kind.to_lowercase()).map_or("", String::as_str)
    }

    /// The limit that an effect has for a material that says none.
    pub fn cutoff(&self, effect: &str) -> Option<f64> {
        self.cutoffs.get(effect).copied()
    }

    /// The .prp of what grows on the decal with that number, from 0 on, of the file *cfg*.
    pub fn detail(&self, cfg: &str, decal: usize) -> Option<String> {
        let stem = cfg.rsplit_once('.').map_or(cfg, |(stem, _)| stem);
        let name = self.details.as_ref()?.replacen("{}", stem, 1);
        Some(format!("{}.prp", name.replace("{:0>2}", &format!("{:0>2}", decal + 1))))
    }

    /// What grows on the decals of the file *cfg*, by the same rule as `parts` draws it: the game makes
    /// these names itself, they stand in no file. Anno 1800 alone has it.
    pub fn details_of(&self, cfg: &str, root: &Node) -> Vec<String> {
        let is_on = |own: &Node, name: &str| !matches!(own.value(name), "" | "0");
        let grows = |own: &Node| {
            let kind = own.value("type");
            let is_flat = kind.is_empty() || kind.eq_ignore_ascii_case("terrain");
            is_flat && is_on(own, "hasdetails") && !is_on(own, "detailmeshempty")
        };
        let all = root.entries("decals", "DECAL").enumerate().filter(|own| grows(own.1));
        all.filter_map(|(at, _)| self.detail(cfg, at)).collect()
    }

    /// The path of the effect that draws a material; "" where the exe has none.
    pub fn effect(&self, class: Class, shader: Option<u32>) -> &str {
        let found = self.constants.get(&class).or_else(|| self.tables.get(&(class, shader?)));
        found.map_or("", String::as_str)
    }

    /// The ShaderIDs of the materials of models that leave out pixels, each with the limit, as JSON for the add-on of
    /// Blender.
    pub fn limits_by_number(&self) -> String {
        let is_limited = |own: &(&(Class, u32), &String)| {
            own.0.0 == Class::Model && self.limited.contains(own.1)
        };
        let mut own: Vec<u32> = self.tables.iter().filter(is_limited).map(|own| own.0.1).collect();
        own.sort_unstable();
        let rows = self
            .alpha_limit
            .into_iter()
            .flat_map(|limit| own.iter().map(move |id| format!("\"{id}\":{limit}")));
        format!("{{{}}}", rows.collect::<Vec<_>>().join(","))
    }

    pub fn burns(&self, effect: &str) -> bool {
        self.burns.contains(effect)
    }

    pub fn has_sun_spot(&self, effect: &str) -> bool {
        self.sun_spots.contains(effect)
    }

    /// Whether an effect is mixed with what is behind it whatever its material says. The icons of Anno 1800 are too,
    /// but one with an alpha limit writes full opacity (psBasePrepareLighting): it looks like a solid one with holes.
    pub fn is_always_mixed(&self, effect: &str) -> bool {
        self.mixed.contains(effect) && !self.has_alpha_limit(effect)
    }

    pub fn leaves_below(&self, effect: &str) -> bool {
        self.leaves_below.contains(effect)
    }

    /// Which sides a material with that *effect* shows; *is_double_sided*: its DOUBLE_SIDED.
    pub fn fronts(&self, effect: &str, is_double_sided: bool) -> Fronts {
        self.sides.get(effect).map_or(Fronts::default(), |own| own[usize::from(is_double_sided)])
    }

    /// Whether that *effect* has a sheen, and whether after the colour of the object.
    pub fn is_tiled(&self, effect: &str) -> bool {
        self.tiled.contains(effect)
    }

    pub fn sheen(&self, effect: &str) -> Option<bool> {
        self.sheens.get(effect).copied()
    }

    pub fn leaves_holes(&self, effect: &str) -> bool {
        self.holed.contains(effect)
    }

    /// How far that *effect* pushes grazing faces along the light when it casts a shadow; None: it says nothing of it.
    pub fn shadow_push(&self, effect: &str) -> Option<f64> {
        self.pushes.get(effect).copied()
    }

    pub fn has_alpha_limit(&self, effect: &str) -> bool {
        self.limited.contains(effect)
    }

    /// The limit of the alpha for what the camera sees, where it is another than `alpha_limit`.
    pub fn laid_limit(&self, effect: &str) -> Option<f64> {
        let limit = self.alpha_limit.filter(|_| self.first_laid.contains(effect))?;
        Some(unsmoothed(limit, self.smoothed?))
    }

    /// The switches that turn off the texture of that name in lower case.
    pub fn switches(&self, texture: &str) -> impl Iterator<Item = &str> {
        self.switches.get(texture).into_iter().flatten().map(String::as_str)
    }

    /// A colour of a file as the shaders get it.
    pub fn linear(&self, color: [f64; 3]) -> [f64; 3] {
        self.gamma.map_or(color, |gamma| color.map(|one| one.max(0.0).powf(gamma)))
    }
}

const FIRST_LAID: &str = "ENABLE_DEFERRED_DEPTH_PREPASS";

/// Whether a source has `#define` *name*.
fn defines(code: &str, name: &str) -> bool {
    let is_it = |line: &str| line.split_whitespace().take(2).eq(["#define", name]);
    code.lines().any(is_it)
}

/// *code*: without blanks.
fn smoothed(code: &str) -> Option<[f64; 2]> {
    let rest = code.split_once("AlphaTest(smoothstep(")?.1;
    let own = rest.split_once(",diffuseAlpha),MATERIAL_ALPHA_REF)")?.0;
    let (low, high) = own.split_once(',')?;
    let [low, high] = [low, high].map(|own| own.trim_end_matches('f').parse::<f64>().ok());
    Some([low?, high?]).filter(|own| own[0] < own[1])
}

/// What smoothstep makes *found* of.
fn unsmoothed(found: f64, [low, high]: [f64; 2]) -> f64 {
    let share = 0.5 - ((1.0 - 2.0 * found.clamp(0.0, 1.0)).asin() / 3.0).sin();
    low + (high - low) * share
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_that_are_laid_first_have_larger_holes() {
        let code = "AlphaTest(smoothstep(0.0,0.9,diffuseAlpha),MATERIAL_ALPHA_REF);";
        assert_eq!(smoothed(code), Some([0.0, 0.9]));
        assert_eq!(smoothed("AlphaTest(psBase.Diffuse.a,MATERIAL_ALPHA_REF);"), None);
        for (found, wanted) in [(0.0, 0.0), (0.5, 0.45), (1.0, 0.9)] {
            assert!((unsmoothed(found, [0.0, 0.9]) - wanted).abs() < 1e-9);
        }
        let share = unsmoothed(0.3, [0.0, 0.9]) / 0.9;
        assert!((share * share * (3.0 - 2.0 * share) - 0.3).abs() < 1e-9);
        assert!(defines("a\n#define ONE\n", "ONE"));
        assert!(!defines("//#define ONE\n#define ONES", "ONE"));
    }

    #[test]
    fn shader_texts_are_read_without_their_remarks() {
        let code = code_of("a /* #define X 1\n */\n  # define X 0.3f // no\n// #define Y\nb / c");
        assert_eq!(defined(&code, "X"), Some("0.3f"));
        assert_eq!(defined(&code, "Y"), None);
        assert!(code.ends_with("b / c"));
        assert_eq!(default("f(cA); float cA\n{ min = 0.0,\n default\t= 0.1\n};", "cA"), Some(0.1));
        assert_eq!(gamma("float GammaToLinear(float x)\n{ return AbsPow(x, 2.2); }"), Some(2.2));
    }

    #[test]
    fn a_colour_is_used_or_only_declared() {
        assert!(uses_color("float3 cDiffuseColor;\n a = b.rgb * cDiffuseColor;"));
        assert!(!uses_color("color cDiffuseColor\n<\n>; float3 cDiffuseColor;"));
    }

    #[test]
    fn an_effect_is_always_mixed_or_leaves_it_to_the_material() {
        let blocks = "renderstateblock sA\n{ ZWriteEnable = TRUE;\n PREMULT_ALPHA_BLEND_STATES; }\nrenderstateblock sB\n{ }";
        let with = |own: &str| is_always_mixed(&format!("{blocks}\n{own}\n"));
        assert!(with("technique Default\n{ SetStateBlock(sA); }"));
        assert!(with(
            "technique Default\n{ SetStateBlock(sA, 0); }\ntechnique Reflection\n{ SetStateBlock(sB); }"
        ));
        assert!(!with("technique Default\n{ SetStateBlock(sB, 0); SetStateBlock(sA, 1); }"));
        assert!(!with("technique Default\n{\n#ifdef X\n SetStateBlock(sA);\n#endif\n}"));
        assert!(!with("technique Default\n{ // Nothing\n}"));
        assert!(
            is_always_mixed("#define FORCE_ALPHA_BLEND\n")
                && !is_always_mixed("#ifdef A\n#define FORCE_ALPHA_BLEND\n#endif")
        );
    }

    /// Only where the games are installed.
    #[test]
    fn both_games_say_what_is_always_mixed() {
        for (name, wanted, not) in [
            (
                "Anno 1800",
                "decal_pbr decal_terrain model_decal model_glass model_water prop_decal",
                "cloth model_frame_cycle model_icon model_lowpoly model_pbr prop_plant",
            ),
            (
                "Anno 117 - Pax Romana",
                "decal_pbr decal_terrain model_decal model_frame_cycle model_glass model_ocean_decal model_street model_water",
                "cloth model_hair model_icon model_lowpoly model_pbr model_skin",
            ),
        ] {
            let folder = format!("C:/Program Files (x86)/Steam/steamapps/common/{name}");
            let Ok(game) = Game::open(folder.as_ref()) else { continue };
            let says = |own: &&str| game.shaders().is_always_mixed(&format!("{EFFECTS}{own}.fx"));
            assert_eq!(
                wanted.split(' ').filter(|own| !says(own)).collect::<Vec<_>>(),
                [""; 0],
                "{name}"
            );
            assert_eq!(not.split(' ').filter(says).collect::<Vec<_>>(), [""; 0], "{name}");
        }
    }

    #[test]
    #[ignore = "reads the installed game"]
    fn the_leaf_switches_are_those_of_the_game() {
        let folder = "C:/Program Files (x86)/Steam/steamapps/common/Anno 117 - Pax Romana";
        let game = Game::open(folder.as_ref()).unwrap();
        let own = &game.shaders().leaf_switches;
        assert_eq!(own.len(), 8, "{own:?}");
        assert!(game.shaders().traits(&format!("{EFFECTS}model_tree.fx")).wind.has_leaf_mask);
        assert!(!game.shaders().traits(&format!("{EFFECTS}model_pbr.fx")).wind.has_leaf_mask);
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn one_metal_and_dirt_are_told_by_the_shaders() {
        for name in ["Anno 1800", "Anno 117 - Pax Romana"] {
            let folder = format!("C:/Program Files (x86)/Steam/steamapps/common/{name}");
            let game = Game::open(folder.as_ref()).unwrap();
            let is_plain = |own: &str| game.shaders().light(&format!("{EFFECTS}{own}.fx")).is_plain;
            assert!(is_plain("model_lowpoly") && !is_plain("model_pbr") && !is_plain("cloth"));
            let has_dirt = |own: &str| game.shaders().light(&format!("{EFFECTS}{own}.fx")).has_dirt;
            let is_117 = game.which == Which::Anno117;
            assert_eq!(["model_pbr", "model_decal", "decal_pbr"].map(has_dirt), [is_117; 3]);
            assert!(!has_dirt("cloth") && !has_dirt("model_lowpoly"));
        }
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn water_and_glass_of_anno_117_take_no_shade_of_corners() {
        // The glass of Anno 1800 says so by DISABLE_SSAO_SAMPLING.
        for (name, wanted) in [("Anno 1800", [true, false]), ("Anno 117 - Pax Romana", [false; 2])]
        {
            let folder = format!("C:/Program Files (x86)/Steam/steamapps/common/{name}");
            let game = Game::open(folder.as_ref()).unwrap();
            let own = game.shaders();
            let takes = |own_name: &str| own.corners(&format!("{EFFECTS}{own_name}.fx")).takes;
            assert_eq!(["model_water", "model_glass"].map(takes), wanted, "{name}");
            assert!(takes("model_pbr"), "{name}");
            let mut without: Vec<_> =
                own.corners.iter().filter(|own| !own.1.takes).map(|own| own.0).collect();
            without.sort();
            println!("{name}: {} of {} take none: {without:?}", without.len(), own.corners.len());
        }
    }

    #[test]
    #[ignore = "reads the installed game"]
    fn grass_and_rocks_have_no_colour_of_their_own() {
        let folder = "C:/Program Files (x86)/Steam/steamapps/common/Anno 1800";
        let game = Game::open(folder.as_ref()).unwrap();
        let without =
            |name: &str| game.shaders().traits(&format!("{EFFECTS}prop_{name}.fx")).is_uncolored;
        for name in ["grass", "pebble", "terrain", "decal_detail"] {
            assert!(without(name), "{name}");
        }
        for name in ["plant", "decal", "simple_pbr"] {
            assert!(!without(name), "{name}");
        }
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn water_is_not_laid_along_the_ground() {
        // model_water.fx has no such parameters; three buildings of Anno 117 name them for their water all the same.
        for (name, wanted) in [("Anno 1800", false), ("Anno 117 - Pax Romana", true)] {
            let folder = format!("C:/Program Files (x86)/Steam/steamapps/common/{name}");
            let game = Game::open(folder.as_ref()).unwrap();
            let of = |own: &str| game.shaders().is_tiled(&format!("{EFFECTS}{own}.fx"));
            assert_eq!((of("model_pbr"), of("model_water")), (wanted, false), "{name}");
        }
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn ground_pictures_shine_without_a_gloss_picture() {
        for (name, skin) in [("Anno 1800", None), ("Anno 117 - Pax Romana", Some(true))] {
            let folder = format!("C:/Program Files (x86)/Steam/steamapps/common/{name}");
            let game = Game::open(folder.as_ref()).unwrap();
            let of = |own: &str| game.shaders().light(&format!("{EFFECTS}{own}.fx")).is_glossy_bare;
            assert!(of("decal_terrain") && of("model_glass") && of("cloth"), "{name}");
            assert!(!of("model_pbr") && !of("model_water"), "{name}");
            assert!(skin.is_none_or(|wanted| of("model_skin") == wanted), "{name}");
        }
    }

    #[test]
    fn a_source_tells_about_its_light() {
        assert_eq!(back("if ( !input.IsFrontFace && flip ) {}"), Back::Asked);
        assert_eq!(back("if (!isFrontFace)\n n = -n;"), Back::Turned);
        assert_eq!(back("in bool isFrontFace : SV"), Back::Kept);
        assert!(is_glossy_bare("gloss\t = saturate(cGlossinessFactor);"));
        assert!(!is_glossy_bare("gloss = saturate(a.a * cGlossinessFactor);"));
        let multiplied =
            "gloss = saturate(gloss * MATERIAL_CONSTANT(TerrainDecal, cGlossinessFactor));";
        assert!(is_glossy_bare(&format!("float  gloss    = 1.0;\n{multiplied}")));
        assert!(!is_glossy_bare(&format!("float gloss = 0;\n{multiplied}")));
        assert_eq!(zero_gloss_fade("x = LinearStep(0.0, 0.25, 1.0 - roughness);"), Some(0.25));
        assert!(!always_defined("#ifdef A\n#define B\n#endif\n#define C 1").contains("B"));
        assert_eq!(included("#include \"../include/a.fxh\"").collect::<Vec<_>>(), ["a.fxh"]);
    }

    #[test]
    fn a_texture_names_its_switch() {
        let mut found = BTreeMap::new();
        declared(
            "Texture2D cA { x = 1; define = A_ON; }; Texture2D cB; Texture2D cC { undefine = Z }",
            &mut found,
        );
        assert_eq!(found.len(), 1);
        assert!(found["ca"].contains("a_on"));
        assert_eq!(compiled(b"xREF\0\x03\0\0\x000.3\0", "REF"), Some(0.3));
    }

    /// The names that the game makes itself are there in its own files.
    #[test]
    #[ignore = "needs the games"]
    fn what_grows_on_decals_is_shipped() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let (mut there, mut missing) = (0, Vec::new());
            for (name, bytes) in game.all(|own| own.ends_with(".cfg")) {
                let root = Node::read(&String::from_utf8_lossy(&bytes.unwrap()));
                for own in game.shaders().details_of(&name, &root) {
                    if game.has(&own) { there += 1 } else { missing.push(own) }
                }
            }
            println!(
                "{:?}: {there} there, {} not: {:?}",
                game.which,
                missing.len(),
                missing.iter().take(9).collect::<Vec<_>>()
            );
            assert_eq!(there > 0, game.which == Which::Anno1800);
            assert!(missing.len() * 10 <= there);
        }
    }
}
