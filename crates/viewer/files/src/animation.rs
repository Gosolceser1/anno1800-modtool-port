//! Which animations a model has, and what the games' programs say about how they are played.
//!
//! The twin of `animation_entries` in app/cfg_text.py, of app/clip_pose.py and of `step_ms` in
//! app/clip_resample_117.py; they say how the places in the programs were found.
use crate::cfg::{Node, resolved};
use crate::clip::Clip;
use crate::game::{Game, Which};
use crate::material::flags;
use crate::program::Program;
use crate::skeleton::Rule;

/// One of the animations of a model. `sequence::Clip` counts them from 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    /// The shipped file; "" when none is named or shipped. The others keep their numbers.
    pub file: String,
    /// It takes so many times as long. The games do not play one with 0; a negative one runs backwards.
    pub scale: f64,
    /// How often it plays, 0: again and again.
    pub loops: u32,
}

/// Where the program of a game has what is asked here, and the instructions there; ?? is what is read.
struct Places {
    /// What an ANIMATION has that does not say its Scale or its LoopCount.
    scale: (u64, &'static str),
    /// This clears the register that is written as LoopCount.
    loops: (u64, &'static str),
}

const IN_1800: Places =
    Places { scale: (0x1_41c8_ba63, "c7 47 3c ?? ?? ?? ??"), loops: (0x1_41c8_ba3e, "33 db") };
const IN_117: Places =
    Places { scale: (0x1_4f32_1e4a, "c7 47 3c ?? ?? ?? ??"), loops: (0x1_4f32_1df7, "31 f6") };
/// Anno 1800: which bit of RenderPropertyFlags selects `Rule::LIVE_1800`, and which bits its reader keeps.
const LIVE_BIT: (u64, &str) = (0x1_41ca_a3c2, "c1 e8 ??");
const KEPT_BITS: (u64, &str) = (0x1_41cc_5e80, "81 63 38 ?? ?? ?? ??");
/// Anno 1800: the seconds between two poses of `Rule::Baked` lie so many bytes behind the first instruction here.
const POSES: (u64, &str) = (0x1_4239_8940, "f3 0f 10 0d ?? ?? ?? ?? 48 8b cf e8");
/// Anno 117: the milliseconds between two of the keys that it makes, and how often it may double them for a long clip.
const STEP: (u64, &str) = (0x1_422f_c02a, "6b c8 ??");
const DOUBLINGS: (u64, &str) = (0x1_4a5b_4eab, "c6 44 24 38 ??");

/// How a game plays its animations.
#[derive(Debug, Default)]
pub struct Animations {
    which: Option<Which>,
    scale: Option<f64>,
    loops: Option<u32>,
    live: u32,
    step: Option<u32>,
    poses: Option<f64>,
    /// What was not found in the program. Animations that need it are left out.
    pub missing: Vec<&'static str>,
}

/// The bytes at a place, if the instructions there are as known.
fn code(program: &Program, (address, pattern): (u64, &str)) -> Option<Vec<u8>> {
    program.located(address, pattern).map(|(_, code)| code)
}

fn long(code: &[u8]) -> Option<[u8; 4]> {
    code.last_chunk().copied()
}

impl Animations {
    pub fn open(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let mut own = Self { which: Some(game.which), ..Self::default() };
        let places = match game.which {
            Which::Anno1800 => IN_1800,
            Which::Anno117 => IN_117,
        };
        own.scale = code(&program, places.scale)
            .and_then(|code| long(&code))
            .map(|raw| f32::from_le_bytes(raw).into());
        own.loops = code(&program, places.loops).map(|_| 0);
        if own.scale.is_none() {
            own.missing.push("the Scale of an ANIMATION");
        }
        if own.loops.is_none() {
            own.missing.push("the LoopCount of an ANIMATION");
        }
        let last = |place| code(&program, place).and_then(|code| code.last().copied());
        match game.which {
            Which::Anno1800 => {
                let kept =
                    code(&program, KEPT_BITS).and_then(|code| long(&code)).map(u32::from_le_bytes);
                let live = last(LIVE_BIT).and_then(|bit| 1u32.checked_shl(bit.into())).zip(kept);
                let far = program.located(POSES.0, POSES.1);
                let far = far.and_then(|(at, code)| {
                    let (first, _) = code.split_at_checked(8)?;
                    let far = i64::from(i32::from_le_bytes(long(first)?));
                    (at + first.len() as u64).checked_add_signed(far)
                });
                let poses = far.and_then(|at| program.exactly(at)).map(f32::from_le_bytes);
                own.poses = poses.filter(|own| *own > 0.0).map(f64::from);
                if own.poses.is_none() {
                    own.missing.push("the step between the poses of a clip");
                }
                own.live = live.map_or(0, |(bit, kept)| bit & kept);
                if live.is_none() {
                    own.missing.push("the bit of RenderPropertyFlags for live poses");
                }
            }
            Which::Anno117 => {
                // With another limit the step would follow the length by a rule that is not read here.
                let doublings = last(DOUBLINGS);
                own.step = last(STEP).filter(|_| doublings == Some(0)).map(u32::from);
                if own.step.is_none() {
                    own.missing.push("the step between the keys of a clip");
                }
            }
        }
        Ok(own)
    }

    /// The bit of RenderPropertyFlags with which Anno 1800 poses live; None: Anno 117, or not found.
    pub fn live(&self) -> Option<u32> {
        (self.live != 0).then_some(self.live)
    }

    /// What becomes of the joints that a clip does not move, in the models of the .cfg *root*. Anno 117 poses all of
    /// them in one way (animation.fx).
    pub fn rule(&self, root: &Node) -> Rule {
        let flags = flags(root);
        if self.which == Some(Which::Anno117) {
            Rule::LIVE_117
        } else if flags & self.live != 0 {
            Rule::LIVE_1800
        } else {
            Rule::Baked { step: self.poses.unwrap_or(0.0) }
        }
    }

    /// The animations of the MODEL *number* in the .cfg *root*, whose path is *cfg*. None in the place of one that says
    /// too little, as the program does not tell the rest (`missing`).
    pub fn of(&self, game: &Game, cfg: &str, root: &Node, number: usize) -> Vec<Option<Animation>> {
        let Some(list) = list(root, number) else { return Vec::new() };
        let one = |entry: &Node| {
            Some(Animation {
                file: self.file(game, cfg, entry.value("filename")).unwrap_or_default(),
                scale: entry.number("scale").or(self.scale)?,
                loops: entry.value("loopcount").parse().ok().or(self.loops)?,
            })
        };
        list.children.iter().filter(|one| one.is_type("ANIMATION")).map(one).collect()
    }

    /// Anno 117 often names the .fbx of the artist, and folders from which files were moved later. It looks nowhere else
    /// than at that name with .rdm (0x14231731d, 0x142529580; ANNO117-01-CONTAINER.md, point 11).
    fn file(&self, game: &Game, cfg: &str, named: &str) -> Option<String> {
        if named.is_empty() {
            return None;
        }
        let path = resolved(cfg, named);
        let shipped = match path.strip_suffix(".fbx") {
            Some(stem) => format!("{stem}.rdm"),
            None => path,
        };
        if self.which == Some(Which::Anno117) {
            return Some(shipped).filter(|own| own.ends_with(".rdm") && game.has(own));
        }
        // Every clip in the .cfg files of Anno 1800 (37,042) names a .rdm itself.
        game.pick(&shipped).filter(|found| found.ends_with(".rdm"))
    }

    /// The clip in a shipped file, with the keys that the game plays.
    pub fn clip(&self, game: &Game, file: &str) -> Result<Clip, String> {
        Clip::read(&game.bytes(file)?, self.step).map_err(|problem| format!("{file}: {problem:?}"))
    }
}

/// The files that the animations of the MODEL *number* name, as the .cfg *root* writes them.
pub fn named(root: &Node, number: usize) -> Vec<&str> {
    let all = list(root, number).into_iter().flat_map(|own| &own.children);
    all.filter(|one| one.is_type("ANIMATION")).map(|one| one.value("filename")).collect()
}

/// The animations of a model. The old files have one list for all of their models.
pub(crate) fn list(root: &Node, number: usize) -> Option<&Node> {
    let models: Vec<Option<&Node>> =
        root.entries("models", "MODEL").map(|model| model.child("animations")).collect();
    let is_shared = models.iter().all(Option::is_none);
    if is_shared { root.find("animations") } else { models.get(number).copied().flatten() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_has_its_own_animations_or_those_of_all() {
        let entry = |name: &str| {
            format!(
                "<Config><ConfigType>ANIMATION</ConfigType><FileName>{name}</FileName></Config>"
            )
        };
        let model =
            |inside: &str| format!("<Config><ConfigType>MODEL</ConfigType>{inside}</Config>");
        let of = |text: &str, number| {
            let root = Node::read(text);
            list(&root, number).map(|list| list.find("filename").unwrap().text.clone())
        };
        let shared = format!(
            "<A><Models>{0}{0}</Models><Animations>{1}</Animations></A>",
            model(""),
            entry("all")
        );
        assert_eq!(of(&shared, 1).as_deref(), Some("all"));
        let own = model(&format!("<Animations>{}</Animations>", entry("own")));
        let own = format!("<A><Models>{}{own}</Models></A>", model(""));
        assert_eq!((of(&own, 0), of(&own, 1).as_deref()), (None, Some("own")));
    }

    #[test]
    fn a_bit_of_the_file_selects_the_rule() {
        let own = Animations { which: Some(Which::Anno1800), live: 4, ..Animations::default() };
        let rule = |own: &Animations, flags: i32| {
            own.rule(&Node::read(&format!(
                "<A><RenderPropertyFlags>{flags}</RenderPropertyFlags></A>"
            )))
        };
        assert_eq!(
            [rule(&own, 3), rule(&own, 6), rule(&own, -1)],
            [Rule::Baked { step: 0.0 }, Rule::LIVE_1800, Rule::LIVE_1800]
        );
        assert_eq!(rule(&Animations { which: Some(Which::Anno117), ..own }, 0), Rule::LIVE_117);
    }

    /// ANNO_GAMES: the folders of both games. The animations that only `Game::pick` finds, somewhere else.
    #[test]
    #[ignore = "needs the games"]
    fn animations_that_lie_somewhere_else() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let (mut all, mut others) = (0, std::collections::BTreeMap::new());
            for cfg in game.names().filter(|own| own.ends_with(".cfg")) {
                let Ok(bytes) = game.bytes(cfg) else { continue };
                let root = Node::read(&String::from_utf8_lossy(&bytes));
                let models = root.entries("models", "MODEL").count();
                for file in (0..models).flat_map(|number| named(&root, number)) {
                    let path = resolved(cfg, file);
                    let path = path
                        .strip_suffix(".fbx")
                        .map_or(path.clone(), |own| own.to_string() + ".rdm");
                    all += 1;
                    if !game.has(&path)
                        && let Some(found) = game.pick(&path).filter(|own| own.ends_with(".rdm"))
                    {
                        let own: &mut Vec<_> = others.entry((path, found)).or_default();
                        own.push(cfg.to_string());
                    }
                }
            }
            println!("{:?}: {all} named, {} lie elsewhere", game.which, others.len());
            for ((path, found), cfgs) in others {
                println!("  {path} -> {found}: {} files, {}", cfgs.len(), cfgs[0]);
            }
        }
    }
}
