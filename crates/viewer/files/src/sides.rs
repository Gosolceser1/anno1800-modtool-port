//! Which sides of its faces a material shows. The card leaves out the one that the state of a drawing step names
//! (`CullMode`), and each effect sets such states in its shipped source. Some stand behind conditions: DOUBLE_SIDED of
//! the material, and in Anno 117 ENABLE_SPLINE_RENDERING, which the exe sets for what is laid along a line and no .cfg
//! names. So a source is followed the way a compiler does it. In both games every effect has one answer for all the
//! steps that draw the picture, and one for the map of the sun's shadow; where two differ (the shapes that only cut
//! holes) there is none. For the shadows of its lamps Anno 117 always draws both sides (`sbModelLocalShadow`).
//! A state that names no side leaves out the back: the number that stands for it is that of "CCW". Anno 1800 loads it
//! at 0x141d4c335 (the names get their numbers in 0x141ce2c30), Anno 117 at 0x142384464 (names: 0x1424ef4d0).

use std::collections::{HashMap, HashSet};

use crate::cores::shared;
use crate::game::Which;
use crate::operands::{place, pointed};
use crate::program::Program;
use crate::shaders::{included, word};

/// The side that looks away. In both games the front is the one whose corners run clockwise on the screen.
const BACK: &str = "CCW";
const NEITHER: &str = "NONE";
/// What a step draws into that makes the picture; the second is what Anno 117 works its light out from.
const PICTURE: &[&str] = &["RTT_DEFAULT", "RTT_NORMALS"];
/// The map of the sun's shadow.
const SHADOW: &[&str] = &["RTT_SHADOW"];
/// Anno 117 compiles its effects in two ways. This is the one that it draws with (0x1425da43f).
const DEFERRED: &str = "USING_DEFERRED_SHADING";
/// The switch of a material.
const BOTH: &str = "DOUBLE_SIDED";
/// The words that begin a line which matters here.
const STATE: &str = "renderstateblock";
const STEP: &str = "technique";
const SIDE: &str = "CullMode";
const TARGET: &str = "RenderTarget";
const SETS: &str = "SetStateBlock(";
/// Files that include each other end somewhere; this only stops those that go round.
const DEEPEST: usize = 32;

/// Where an exe loads the number of the usual side, and where it gives "CCW" its number: the instructions, and where in
/// them the distance to it ends and the number stands.
struct Usual {
    load: (u64, &'static str, usize),
    name: (u64, &'static str, usize, usize),
}

const USUAL_1800: Usual = Usual {
    load: (0x1_41D4_C335, "486305????????488d1d????????4d8bd84c8bca8b8483????????8982c8010000", 7),
    name: (
        0x1_41CE_3F8F,
        "488d15????????488d4c2420e8????????90488d542420488bcbe8????????c700????????",
        7,
        33,
    ),
};
const USUAL_117: Usual = Usual {
    load: (0x1_4238_4464, "486305????????c64130008b048289412c", 7),
    name: (
        0x1_424F_07A2,
        "488d15????????488d4dd0e8????????90488d55d0488bcbe8????????c700????????",
        7,
        31,
    ),
};

/// Whether only the front of a material is drawn. None: its source does not tell, or has no such step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fronts {
    pub in_picture: Option<bool>,
    /// In the map of the sun's shadow: then a face that looks away from the sun casts none.
    pub in_shadow: Option<bool>,
}

/// By the path of an effect: without DOUBLE_SIDED, and with it.
pub(crate) type Sides = HashMap<String, [Fronts; 2]>;
/// By the path of an effect: what each of its steps draws into, in their order; "" for one that says nothing.
pub(crate) type Steps = HashMap<String, Vec<String>>;

/// What the sources say. An effect without a step that makes a picture has no sides.
#[derive(Debug, Default)]
pub(crate) struct Followed {
    pub sides: Sides,
    pub steps: Steps,
    /// What could not be read.
    pub not_found: Vec<String>,
}

/// The side that is left out where a state names none.
fn usual(which: Which, program: &Program) -> Option<&'static str> {
    let own = match which {
        Which::Anno1800 => USUAL_1800,
        Which::Anno117 => USUAL_117,
    };
    let (at, code) = program.located(own.load.0, own.load.1)?;
    let number: [u8; 4] = pointed(program, at, &code, own.load.2, own.load.2)?;
    let (address, pattern, end, value) = own.name;
    let (at, code) = program.located(address, pattern)?;
    let is_back = program.text(place(at, &code, end, end)?)? == BACK;
    (is_back && code.get(value..value + 4)? == number.as_slice()).then_some(BACK)
}

/// What a condition says. A name that nobody defined is 0, as for every compiler.
struct Condition<'a, 'b> {
    rest: &'a str,
    defined: &'b HashMap<&'a str, &'a str>,
}

impl<'a> Condition<'a, '_> {
    fn goes_on(&mut self, sign: &str) -> bool {
        self.rest = self.rest.trim_start();
        let Some(rest) = self.rest.strip_prefix(sign) else { return false };
        self.rest = rest;
        true
    }

    fn any(&mut self) -> Option<i64> {
        let mut found = self.all()?;
        while self.goes_on("||") {
            found = i64::from((self.all()? != 0) | (found != 0));
        }
        Some(found)
    }

    fn all(&mut self) -> Option<i64> {
        let mut found = self.compared()?;
        while self.goes_on("&&") {
            found = i64::from((self.compared()? != 0) & (found != 0));
        }
        Some(found)
    }

    fn compared(&mut self) -> Option<i64> {
        let first = self.one()?;
        for (sign, holds) in [
            ("==", i64::eq as fn(&i64, &i64) -> bool),
            ("!=", i64::ne),
            (">=", i64::ge),
            ("<=", i64::le),
            (">", i64::gt),
            ("<", i64::lt),
        ] {
            if self.goes_on(sign) {
                return Some(holds(&first, &self.one()?).into());
            }
        }
        Some(first)
    }

    fn one(&mut self) -> Option<i64> {
        if self.goes_on("!") {
            return Some((self.one()? == 0).into());
        }
        if self.goes_on("(") {
            let own = self.any()?;
            return self.goes_on(")").then_some(own);
        }
        let name = self.name()?;
        if name == "defined" {
            let in_brackets = self.goes_on("(");
            let own = self.name()?;
            return (!in_brackets || self.goes_on(")"))
                .then(|| self.defined.contains_key(own).into());
        }
        match named(name, self.defined) {
            "true" => Some(1),
            own if own.starts_with(|own: char| own.is_ascii_digit()) => own.parse().ok(),
            _ => Some(0),
        }
    }

    fn name(&mut self) -> Option<&'a str> {
        self.rest = self.rest.trim_start();
        let own = word(self.rest);
        self.rest = &self.rest[own.len()..];
        (!own.is_empty()).then_some(own)
    }
}

/// What *name* stands for in the end.
fn named<'a>(mut name: &'a str, defined: &HashMap<&'a str, &'a str>) -> &'a str {
    for _ in 0..DEEPEST {
        match defined.get(name).map(|own| word(own)) {
            Some(own) if !own.is_empty() => name = own,
            _ => break,
        }
    }
    name
}

/// The lines of a source that matter here, each in one piece.
fn kept(code: &str) -> String {
    let mut found = String::new();
    let mut goes_on = false;
    for line in code.lines() {
        let line = line.trim();
        let begins = line.starts_with('#')
            || [STATE, STEP, SIDE, TARGET, SETS].iter().any(|own| line.starts_with(own));
        let is_kept = if goes_on { found.ends_with(' ') } else { begins };
        goes_on = line.ends_with('\\');
        if is_kept {
            found.push_str(line.trim_end_matches('\\'));
            found.push(if goes_on { ' ' } else { '\n' });
        }
    }
    found
}

/// What following a source brought up.
#[derive(Default)]
struct Found<'a> {
    defined: HashMap<&'a str, &'a str>,
    /// The state whose lines are read, and the side that each names: "" for none.
    state: Option<&'a str>,
    states: HashMap<&'a str, &'a str>,
    /// What each step draws into, and its states.
    steps: Vec<(Vec<&'a str>, Vec<&'a str>)>,
    /// Conditions that could not be read.
    strange: Vec<&'a str>,
}

impl<'a> Found<'a> {
    fn holds(&mut self, condition: &'a str) -> bool {
        let mut own = Condition { rest: condition, defined: &self.defined };
        let says = own.any().filter(|_| own.rest.trim().is_empty());
        if says.is_none() {
            self.strange.push(condition);
        }
        says.is_some_and(|own| own != 0)
    }

    /// Follow the source *name*. *sources*: the lines that matter of all, by their names without a folder.
    fn follow(&mut self, name: &str, sources: &HashMap<&'a str, &'a str>, depth: usize) {
        let Some(code) = sources.get(name).copied().filter(|_| depth < DEEPEST) else { return };
        // Whether the lines around a condition count, and whether one of its branches was taken.
        let mut around: Vec<(bool, bool)> = Vec::new();
        let mut counts = true;
        for line in code.lines() {
            let Some(own) = line.strip_prefix('#').map(str::trim_start) else {
                if counts {
                    self.says(line);
                }
                continue;
            };
            let what = word(own);
            let rest = own[what.len()..].trim_start();
            match what {
                "if" | "ifdef" | "ifndef" => {
                    let holds = counts
                        && match what {
                            "if" => self.holds(rest),
                            own => self.defined.contains_key(word(rest)) == (own == "ifdef"),
                        };
                    around.push((counts, holds));
                    counts = holds;
                }
                "elif" => {
                    let Some(&(outer, taken)) = around.last() else { continue };
                    counts = outer && !taken && self.holds(rest);
                    around.pop();
                    around.push((outer, taken || counts));
                }
                "else" => {
                    let Some((outer, taken)) = around.pop() else { continue };
                    counts = outer && !taken;
                    around.push((outer, true));
                }
                "endif" => counts = around.pop().is_none_or(|own| own.0),
                "define" if counts => {
                    let name = word(rest);
                    let value = &rest[name.len()..];
                    // One with brackets behind it is a function, no name for something.
                    let value = if value.starts_with('(') { "" } else { value.trim() };
                    self.defined.insert(name, value);
                }
                "undef" if counts => drop(self.defined.remove(word(rest))),
                "include" if counts => {
                    let next = included(line).next().map(str::to_lowercase);
                    next.iter().for_each(|next| self.follow(next, sources, depth + 1));
                }
                _ => {}
            }
        }
    }

    /// A *line* that counts and is no condition.
    fn says(&mut self, line: &'a str) {
        let value = || line.split_once('=').map(|(_, own)| word(own.trim_start()));
        if let Some(own) = line.strip_prefix(STATE) {
            let name = word(own.trim_start());
            self.state = Some(name);
            self.states.insert(name, "");
        } else if line.starts_with(STEP) {
            self.state = None;
            self.steps.push(Default::default());
        } else if line.starts_with(SIDE) {
            if let Some((state, side)) = self.state.zip(value()) {
                self.states.insert(state, named(side, &self.defined));
            }
        } else if let Some((targets, states)) = self.steps.last_mut() {
            match line.strip_prefix(SETS) {
                Some(own) => states.push(word(own.trim_start())),
                None => targets.extend(value()),
            }
        }
    }

    /// The states of the steps that draw into one of the *targets*.
    fn states(&self, targets: &[&str]) -> impl Iterator<Item = &&'a str> {
        let own =
            self.steps.iter().filter(move |own| own.0.iter().any(|own| targets.contains(own)));
        own.flat_map(|own| &own.1)
    }

    /// Whether those steps draw only the front; *usual*: the side that a state without one leaves out.
    fn has_only_fronts(&self, targets: &[&str], usual: Option<&str>) -> Option<bool> {
        let states = self.states(targets);
        let sides: HashSet<Option<&str>> = states
            .map(|own| match self.states.get(own).copied() {
                Some("") => usual,
                own => own,
            })
            .collect();
        let mut sides = sides.into_iter();
        match (sides.next()??, sides.next()) {
            (BACK, None) => Some(true),
            (NEITHER, None) => Some(false),
            _ => None,
        }
    }
}

/// The *codes* of all sources without their remarks, by their paths.
pub(crate) fn read(
    which: Which,
    program: Option<&Program>,
    codes: &HashMap<String, String>,
) -> Followed {
    let usual = program.and_then(|own| usual(which, own));
    let mut all = Followed::default();
    if usual.is_none() {
        all.not_found.push("the side that is usually left out".into());
    }
    let name = |path: &String| path.rsplit('/').next().unwrap_or(path).to_owned();
    let files: Vec<(&String, &String)> = codes.iter().collect();
    let kept = shared(files.len(), |at| (name(files[at].0), kept(files[at].1)));
    let sources: HashMap<&str, &str> =
        kept.iter().map(|(name, code)| (name.as_str(), code.as_str())).collect();
    let mut effects: Vec<&String> = codes.keys().filter(|path| path.ends_with(".fx")).collect();
    effects.sort();
    let found = shared(effects.len(), |at| {
        let name = name(effects[at]);
        let follow = |is_both: bool| {
            let mut own = Found::default();
            let given = [(which == Which::Anno117, DEFERRED), (is_both, BOTH)];
            own.defined.extend(given.iter().filter(|own| own.0).map(|own| (own.1, "1")));
            own.follow(&name, &sources, 0);
            own
        };
        let own = [false, true].map(follow);
        let strange = own[0].strange.iter().map(|own| format!("a condition of {name}: {own}"));
        let strange: Vec<String> = strange.collect();
        let is_drawn = own[0].states(PICTURE).next().is_some();
        let first = |step: &(Vec<&str>, _)| step.0.first().copied().unwrap_or("").to_owned();
        let steps: Vec<String> = own[0].steps.iter().map(first).collect();
        let fronts = |own: Found| Fronts {
            in_picture: own.has_only_fronts(PICTURE, usual),
            in_shadow: own.has_only_fronts(SHADOW, usual),
        };
        (is_drawn.then(|| own.map(fronts)), steps, strange)
    });
    for (path, (sides, steps, strange)) in effects.into_iter().zip(found) {
        all.sides.extend(sides.map(|own| (path.clone(), own)));
        all.steps.insert(path.clone(), steps);
        all.not_found.extend(strange);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_condition_is_read_like_a_compiler_reads_it() {
        let defined = HashMap::from([("A", ""), ("FOUR", "4"), ("SAME", "FOUR"), ("NOTHING", "0")]);
        let says = |text: &'static str| {
            let mut own = Condition { rest: text, defined: &defined };
            own.any().filter(|_| own.rest.trim().is_empty())
        };
        for (text, wanted) in [
            ("defined(A) && !defined(B)", 1),
            ("defined A && (SAME > 4)", 0),
            ("B || SAME >= 4 && NOTHING == 0", 1),
            ("!(B || NOTHING)", 1),
            ("false", 0),
            ("B", 0),
        ] {
            assert_eq!(says(text), Some(wanted), "{text}");
        }
        assert_eq!(says("(A"), None);
        assert_eq!(says("FOUR ? 1 : 0"), None);
    }

    fn of(files: &[(&str, &str)], which: Which) -> Followed {
        let all = files
            .iter()
            .map(|(name, code)| (format!("data/shaders/fx/{name}"), (*code).to_owned()))
            .collect();
        let own = read(which, None, &all);
        // Without an exe nobody knows the usual side; nothing else may be missing.
        assert_eq!(own.not_found.len(), 1, "{:?}", own.not_found);
        own
    }

    #[test]
    fn a_source_is_followed_through_its_conditions() {
        let shared = "#ifndef SIDE\n#define SIDE CCW\n#endif\n#define PASS(own) \\\n technique Own##own \\\n\
            SetStateBlock(sbOther);\n\
            renderstateblock sbModel\n{\n#ifdef ALONG_A_LINE\n CullMode = NONE;\n#else\n\
            \tCullMode\t = SIDE;\n#endif\n}\nrenderstateblock sbMirror {\n CullMode = CW;\n}\n\
            technique Solid\n{\n#if defined(USING_DEFERRED_SHADING)\n RenderTarget = RTT_NORMALS;\n pass p0 {\n\
            SetStateBlock(sbModel);\n }\n#endif\n}\ntechnique Mirror\n{\n RenderTarget[0] = RTT_REFLECTION;\n\
            SetStateBlock(sbMirror, 0);\n}\ntechnique Shadow\n{\n RenderTarget = RTT_SHADOW;\n\
            SetStateBlock(sbModel);\n}\n";
        let both =
            "#ifdef DOUBLE_SIDED\n#define SIDE NONE\n#endif\n#include \"../include/Shared.fxh\"\n";
        let files =
            [("shared.fxh", shared), ("both.fx", both), ("one.fx", "#include \"shared.fxh\"\n")];
        let own = of(&files, Which::Anno117);
        let same = |own: bool| Fronts { in_picture: Some(own), in_shadow: Some(own) };
        assert_eq!(own.sides["data/shaders/fx/both.fx"], [same(true), same(false)]);
        assert_eq!(own.sides["data/shaders/fx/one.fx"], [same(true); 2]);
        assert_eq!(
            own.steps["data/shaders/fx/one.fx"],
            ["RTT_NORMALS", "RTT_REFLECTION", "RTT_SHADOW"]
        );
        // Anno 1800 does not draw that way: here is no step that makes the picture.
        let own = of(&files, Which::Anno1800);
        assert!(own.sides.is_empty());
        assert_eq!(own.steps["data/shaders/fx/one.fx"], ["", "RTT_REFLECTION", "RTT_SHADOW"]);
    }

    #[test]
    fn steps_that_differ_or_say_nothing_have_no_answer() {
        let of = |states: &str| {
            let step = "technique Default\n RenderTarget = RTT_DEFAULT;\n SetStateBlock(sbA, 0);\n SetStateBlock(sbB, 1);";
            let own = of(&[("own.fx", &format!("{states}\n{step}\n"))], Which::Anno1800);
            let own = own.sides["data/shaders/fx/own.fx"][0];
            assert_eq!(own.in_shadow, None);
            own.in_picture
        };
        assert_eq!(
            of("renderstateblock sbA\nCullMode = NONE;\nrenderstateblock sbB\nCullMode = NONE;"),
            Some(false)
        );
        assert_eq!(
            of("renderstateblock sbA\nCullMode = NONE;\nrenderstateblock sbB\nCullMode = CCW;"),
            None
        );
        assert_eq!(
            of("renderstateblock sbA\nCullMode = CCW;\nrenderstateblock sbB\nZEnable = TRUE;"),
            None
        );
        assert_eq!(
            of("renderstateblock sbA\nCullMode = CW;\nrenderstateblock sbB\nCullMode = CW;"),
            None
        );
    }

    /// ANNO_1800 and ANNO_117: the folders of the games.
    #[test]
    #[ignore = "reads the installed games"]
    fn the_games_say_it() {
        use crate::game::Game;
        // Each game by its own list: the effects that know the switch, those without one answer, and where the switch
        // counts in the sun's shadow (the grass of Anno 1800 casts none; in Anno 117 it counts for all models).
        for (variable, by_switch, never_agree, with_shadow) in [
            (
                "ANNO_1800",
                vec!["model_vertex_anim", "prop_grass", "prop_pebble", "prop_plant"],
                vec!["model_volume_cutout"],
                vec!["model_vertex_anim", "prop_pebble", "prop_plant"],
            ),
            (
                "ANNO_117",
                [
                    "model_grass",
                    "model_hair",
                    "model_pbr",
                    "model_plant",
                    "model_tree",
                    "model_tree_experimental",
                    "model_vat2",
                    "model_vat3",
                ]
                .to_vec(),
                vec!["model_cutout", "model_volume_cutout"],
                vec!["model_glass", "model_lowpoly", "model_pbr", "model_tree", "model_water"],
            ),
        ] {
            let game = Game::open(std::env::var(variable).unwrap().as_ref()).unwrap();
            let start = std::time::Instant::now();
            let shaders = game.shaders();
            println!(
                "{variable}: the sources read in {:.0} ms",
                start.elapsed().as_secs_f64() * 1000.0
            );
            assert_eq!(shaders.not_found, [""; 0]);
            let named = |wanted: [Option<bool>; 2], which: fn(&Fronts) -> Option<bool>| {
                let all =
                    shaders.sides.iter().filter(|(_, own)| own.each_ref().map(which) == wanted);
                let name = |path: &str| {
                    path.rsplit('/').next().unwrap().trim_end_matches(".fx").to_owned()
                };
                let mut own: Vec<String> = all.map(|(path, _)| name(path)).collect();
                own.retain(|own| {
                    ["model_", "prop_", "decal_", "cloth"].iter().any(|kind| own.starts_with(kind))
                });
                own.sort();
                own
            };
            let of = |wanted| named(wanted, |own| own.in_picture);
            let front = of([Some(true); 2]);
            println!("{variable}: only the front of {} effects: {front:?}", front.len());
            for own in [
                "model_glass",
                "model_water",
                "model_decal",
                "model_frame_cycle",
                "decal_pbr",
                "decal_terrain",
            ] {
                assert!(front.iter().any(|name| name == own), "{own}");
            }
            assert_eq!(of([Some(false); 2]), ["cloth"]);
            assert_eq!(of([Some(true), Some(false)]), by_switch);
            assert_eq!(of([None; 2]), never_agree);
            assert!(of([Some(false), Some(true)]).is_empty());
            let in_shadow = |wanted| named(wanted, |own| own.in_shadow);
            let switched = in_shadow([Some(true), Some(false)]);
            println!(
                "{variable}: in the sun's shadow the switch counts for {} effects: {switched:?}",
                switched.len()
            );
            println!("{variable}: no shadow of its own: {:?}", in_shadow([None; 2]));
            assert_eq!(in_shadow([Some(false); 2]), ["cloth"]);
            assert!(
                with_shadow.iter().all(|own| switched.iter().any(|name| name == own)),
                "{switched:?}"
            );
        }
    }
}
