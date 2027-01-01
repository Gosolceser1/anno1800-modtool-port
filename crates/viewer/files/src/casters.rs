//! What throws a shadow, and where light comes through it.
//!
//! The engines go by the number of a material (`ShaderID`): a function of theirs tells the passes that a part is drawn
//! in, and one bit of its answer is the pass "Model Shadow". That function is followed here (`followed`) for every
//! number, on a part made up in memory that is seen whole, so no list of kinds stands in this file. What came out is in
//! the tests: grass throws no shadow in Anno 117, icons and what lies on something none in either game, and that a
//! material lets one see through it does not matter.
//!
//! The lamps of Anno 117 go by a list of their own (0x142485740): every part of a model whose effect has the step that
//! draws into their maps (0x1424812b0), so also water and what lies on a wall. No cloth: that list takes files and
//! models only.
//!
//! In both games nothing throws one whose file lacks a bit of `RenderPropertyFlags`, nor what a file below it holds.
use std::collections::{HashMap, HashSet};

use crate::followed::{Memory, Processor, RAX, RCX, RETURNED};
use crate::game::Which;
use crate::operands::written;
use crate::program::Program;

/// The function does with a few hundred instructions; this only stops one that goes round.
const MOST_STEPS: usize = 4096;
/// What the step of an effect for the sun draws into, and that for the lamps.
const SUN: &str = "RTT_SHADOW";
const LAMPS: &str = "RTT_LOCAL_SHADOW";
/// The switch of the effects that give the sun's shadow a limit of its own, and that limit.
const HAS_LIMIT: &str = "ENABLE_SHADOW_ALPHA_REF_MATERIAL_PARAMETERS";
const LIMIT: &str = "cshadowalpharef";
/// The effect of cloth, and what its shadow step says before its limit, in both games.
pub(crate) const CLOTH: &str = "data/shaders/fx/cloth.fx";
const CLOTH_LIMIT: &str = "AlphaTest(alphaSample,";

/// Instructions at an address, and where in them the number stands that is wanted.
type Says = (u64, &'static str, usize);

/// How an engine tells it, and what its function reads: distances in bytes, which the first two *codes* show.
struct Way {
    /// The function begins with the first; the others have to be as they were read, or the numbers below are wrong.
    codes: &'static [(u64, &'static str)],
    /// The bit of the pass "Model Shadow".
    pass: Says,
    /// The bit of a file: a number by whose count of places it is shifted.
    file: Says,
    /// The model, from the part; the list of its materials, from the model.
    model: i64,
    list: u64,
    /// In a material: its number, which of its colours holds the opacity (none: whole), the bit for "one sees through".
    number: u64,
    opacity: u64,
    through: (u64, u8),
    /// What tells of a part that all of it is seen, by everybody.
    seen: &'static [u64],
}

const WAY_1800: Way = Way {
    codes: &[
        (
            0x1_41CA_B7B0,
            "4c8b41c84c8bc9498b4860493b48687422410fb6411448d1e883e007488d0440488d04c14885c0740a488b004863ca0fb61401498b\
             4848498b4050482bc148c1f8033bd073088bc2488b14c1eb0233d20fbe42788b4a40",
        ),
        (0x1_41CA_B852, "3d00f0000075320f2fc1722df6427d017527"),
    ],
    pass: (0x1_41ED_6F77, "ba????????48894424204c8bcb448d420ee8", 1),
    file: (0x1_41CA_6294, "8b7e6033d28bc7c1e8??a801745d488b4ec0", 9),
    model: -0x38,
    list: 0x48,
    number: 0x40,
    opacity: 0x78,
    through: (0x7d, 1),
    seen: &[0x48, 0x54],
};
const WAY_117: Way = Way {
    codes: &[
        (
            0x1_424B_5CB0,
            "40534883ec504c8b4910488bd94d85c9750833c04883c4505bc34d8b595848b8abaaaaaaaaaaaa2a498b4960",
        ),
        (
            0x1_424B_5D33,
            "498b71404533d2498b4148482bc648c1f803443bc07309418bc0488b34c6eb03498bf2488b05????????41bd08000000440fbe7675\
             b980100000448b7e68",
        ),
        (0x1_424B_5DED, "41f6c6207504b201eb0232d2440fb64e76"),
        // The switch for the shadow of grass is off from the start (0x142594710), and nothing turns it on.
        (0x1_424B_5E6D, "80b8a40d000000440f44d2"),
        (0x1_4259_4B2C, "33c08986a00d0000668986a40d0000"),
    ],
    pass: (0x1_422A_E720, "40534883ec20ba????????c6812001000001488bd9c7811c010000", 7),
    file: (0x1_424A_DDEE, "898ffc000000c1e8??8bd1a801740ef6c302740983ca01", 8),
    model: 0x10,
    list: 0x40,
    number: 0x68,
    opacity: 0x6d,
    through: (0x75, 0x20),
    seen: &[0x48, 0x54, 0x84],
};
/// Which step of an effect draws into the maps of the lamps, from 0 (0x1424812b0).
const STEP: Says =
    (0x1_4248_148D, "ba????????488bcfe8????????33ed8944244089ac24????????85c00f84", 1);

/// How a material throws shadows. What no file describes is whole and throws one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Casts {
    pub sun: bool,
    /// Into the maps of the lamps, which only Anno 117 has.
    pub lamps: bool,
    /// Where its texture has less alpha than that, light comes through: for the sun, for a lamp. 0: nowhere.
    pub limits: [f64; 2],
}

impl Default for Casts {
    fn default() -> Self {
        Self { sun: true, lamps: true, limits: [0.0; 2] }
    }
}

/// What the exe and the shaders of a game say of that.
#[derive(Debug, Default)]
pub(crate) struct Casters {
    /// By the number of a material: whether it is in the pass, whole and when one sees through it.
    sun: HashMap<u32, [bool; 2]>,
    file: u32,
    /// The effects with a step for the sun.
    drawn: HashSet<String>,
    /// Anno 117: the effects with the step for the lamps, and those with a limit of their own for the sun.
    lamps: HashSet<String>,
    limited: HashSet<String>,
    /// The limit of cloth, which stands in its source.
    cloth: Option<f64>,
}

impl Casters {
    /// *numbers*: those that materials can have; *targets*: what the steps of each effect draw into (`sides`).
    /// The second: what could not be read. Then nothing throws a shadow that way.
    pub(crate) fn read(
        which: Which,
        program: Option<&Program>,
        numbers: &[u32],
        targets: &HashMap<String, Vec<String>>,
    ) -> (Self, Vec<String>) {
        let mut own = Self::default();
        let mut missing = Vec::new();
        let way = match which {
            Which::Anno1800 => &WAY_1800,
            Which::Anno117 => &WAY_117,
        };
        match program
            .ok_or_else(|| "the exe".to_owned())
            .and_then(|program| sun(program, way, numbers))
        {
            Ok((sun, file)) => (own.sun, own.file) = (sun, file),
            Err(why) => missing.push(format!("which materials throw a shadow: {why}")),
        }
        let has = |own: &&String| targets[*own].iter().any(|own| own == SUN);
        own.drawn = targets.keys().filter(has).cloned().collect();
        if which == Which::Anno117 {
            let step = program.and_then(|program| written(program, STEP.0, STEP.1, [STEP.2]));
            match step.map(|[own]| u32::from_le_bytes(own) as usize) {
                Some(step) => {
                    let has =
                        |own: &&String| targets[*own].get(step).is_some_and(|own| own == LAMPS);
                    own.lamps = targets.keys().filter(has).cloned().collect();
                }
                None => missing.push("which materials throw a shadow of a lamp".into()),
            }
        }
        (own, missing)
    }

    /// Whether the *code* of the source *path* gives the sun's shadow a limit of its own.
    pub(crate) fn notes(&mut self, path: &str, code: &str) {
        if path.ends_with(".fx") && code.contains(HAS_LIMIT) {
            self.limited.insert(path.to_owned());
        }
        if path == CLOTH {
            let tight: String = code.split_whitespace().collect();
            let own = tight.split_once(CLOTH_LIMIT).and_then(|own| own.1.split(')').next());
            self.cloth = own.and_then(|own| own.trim_end_matches('f').parse().ok());
        }
    }

    /// Of a part of a model: *number* and *effect* of its material, whether one sees *through* it, the limit that its
    /// field `LIMIT` says, and the one that all shaders of the game have.
    pub(crate) fn model(
        &self,
        number: u32,
        effect: &str,
        through: bool,
        own: Option<f64>,
        usual: f64,
    ) -> Casts {
        let own = own.filter(|_| self.limited.contains(effect)).unwrap_or(usual);
        let is_asked = self.sun.get(&number).is_some_and(|own| own[usize::from(through)]);
        let sun = is_asked && self.drawn.contains(effect);
        Casts { sun, lamps: self.lamps.contains(effect), limits: [own, usual] }
    }

    /// Of a cloth that has no see-through material. The list for the lamps takes none (0x1424857ec).
    pub(crate) fn cloth(&self, through: bool) -> Casts {
        Casts {
            sun: !through && self.cloth.is_some(),
            lamps: false,
            limits: [self.cloth.unwrap_or(0.0), 0.0],
        }
    }

    /// Whether a file with those *flags* lets anything in it throw one.
    pub(crate) fn allows(&self, flags: u32) -> bool {
        flags & self.file != 0
    }
}

/// The field with a material's own limit.
pub(crate) fn limit_of(number: impl Fn(&str) -> Option<f64>) -> Option<f64> {
    number(LIMIT)
}

type Sun = (HashMap<u32, [bool; 2]>, u32);

fn sun(program: &Program, way: &Way, numbers: &[u32]) -> Result<Sun, String> {
    let missing = |at: u64| format!("other code at {at:#x}");
    let mut function = None;
    for &(address, code) in way.codes {
        let (at, _) = program.located(address, code).ok_or_else(|| missing(address))?;
        function = function.or(Some(at));
    }
    let function = function.ok_or("no function")?;
    let of =
        |(at, code, place): Says| written(program, at, code, [place]).ok_or_else(|| missing(at));
    let pass = u32::from_le_bytes(of(way.pass)?[0]);
    let file = 1_u32.checked_shl(of(way.file)?[0][0].into()).ok_or_else(|| missing(way.file.0))?;
    if pass.count_ones() != 1 {
        return Err(missing(way.pass.0));
    }
    let of = |number, through| {
        passes(program, function, way, number, through).map(|own| own & pass != 0)
    };
    let found = numbers.iter().map(|&own| Ok((own, [of(own, false)?, of(own, true)?])));
    Ok((found.collect::<Result<_, String>>()?, file))
}

/// The passes of a part with the material *number*, as the *function* of the engine gives them.
fn passes(
    program: &Program,
    function: u64,
    way: &Way,
    number: u32,
    through: bool,
) -> Result<u32, String> {
    let mut memory = Memory::new(program);
    // Each lies in the middle of its room: the function also looks before a part.
    let [part, model, list, material] = [(); 4].map(|()| memory.block() + 0x1000);
    memory.keep(part.wrapping_add_signed(way.model), model, 8);
    way.seen.iter().for_each(|at| memory.keep(part + at, u32::MAX.into(), 4));
    memory.keep(model + way.list, list, 8);
    memory.keep(model + way.list + 8, list + 8, 8);
    memory.keep(list, material, 8);
    memory.keep(material + way.number, number.into(), 4);
    memory.keep(material + way.opacity, u8::MAX.into(), 1);
    memory.keep(material + way.through.0, if through { way.through.1 } else { 0 }.into(), 1);
    let mut processor = Processor::new(&mut memory, function);
    processor.registers[RCX] = part;
    while processor.address != RETURNED {
        if processor.steps > MOST_STEPS {
            return Err(format!("{function:#x} does not return"));
        }
        processor.step()?;
    }
    Ok(processor.registers[RAX] as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_of_its_own_is_only_the_suns() {
        let mut own = Casters {
            sun: HashMap::from([(8, [true; 2]), (2, [true, false])]),
            file: 0x80,
            ..Casters::default()
        };
        own.lamps.insert("tree.fx".into());
        own.drawn = HashSet::from(["tree.fx".into(), "wall.fx".into()]);
        own.notes("tree.fx", "ENABLE_SHADOW_ALPHA_REF_MATERIAL_PARAMETERS,");
        own.notes("common.fxh", "ENABLE_SHADOW_ALPHA_REF_MATERIAL_PARAMETERS,");
        let tree = own.model(8, "tree.fx", false, Some(0.3), 0.5);
        assert_eq!(tree, Casts { sun: true, lamps: true, limits: [0.3, 0.5] });
        assert_eq!(own.model(8, "wall.fx", true, Some(0.3), 0.5).limits, [0.5; 2]);
        assert!(
            own.model(2, "wall.fx", false, None, 0.5).sun
                && !own.model(2, "wall.fx", true, None, 0.5).sun
        );
        // An effect without a step for it, and a number that the game does not know.
        assert!(!own.model(8, "film.fx", false, None, 0.5).sun);
        assert_eq!(
            own.model(99, "", false, None, 0.5),
            Casts { sun: false, lamps: false, limits: [0.5; 2] }
        );
        assert!(own.allows(0x80f0) && !own.allows(0x20400));
    }

    /// ANNO_1800 and ANNO_117: the folders of the games.
    #[test]
    #[ignore = "reads the installed games"]
    fn the_games_say_who_casts() {
        use crate::game::Game;
        // The numbers that throw none in the sun, as the functions read.
        let wanted: [(&str, &[u32]); 2] = [
            ("ANNO_117", &[0, 1, 2, 3, 4, 5, 6, 7, 9, 10, 13, 14, 15, 16, 17, 19, 21, 26]),
            ("ANNO_1800", &[2, 4, 5, 6, 7, 9, 14, 15, 16]),
        ];
        for (name, none) in wanted {
            let Ok(folder) = std::env::var(name) else { continue };
            let game = Game::open(std::path::Path::new(&folder)).unwrap();
            let casters = &game.shaders().casters;
            let mut own: Vec<(&u32, &[bool; 2])> = casters.sun.iter().collect();
            own.sort_unstable();
            println!("{name}: {own:?}, a file needs {:#x}", casters.file);
            let mut lamps: Vec<&String> = casters.lamps.iter().collect();
            lamps.sort_unstable();
            println!("  for lamps {lamps:?}\n  own limits {:?}", casters.limited);
            println!("  cloth {:?}", casters.cloth);
            for own in own.iter().filter(|own| own.1[0]) {
                let effect = game.shaders().effect(crate::shaders::Class::Model, Some(*own.0));
                println!("  {} {effect}: step {}", own.0, casters.drawn.contains(effect));
            }
            for (number, casts) in own {
                assert_eq!(*casts, [!none.contains(number); 2], "{number}");
            }
            assert_eq!((casters.file, casters.cloth), (0x80, Some(0.1)));
            let is_117 = game.which == Which::Anno117;
            assert_eq!(
                (casters.limited.len(), casters.lamps.is_empty()),
                (if is_117 { 3 } else { 0 }, !is_117)
            );
            for (name, casts) in
                [("water", true), ("decal", true), ("frame_cycle", false), ("volume_cutout", false)]
            {
                let own = casters.lamps.contains(&format!("data/shaders/fx/model_{name}.fx"));
                assert_eq!(own, casts && is_117, "{name}");
            }
        }
    }
}
