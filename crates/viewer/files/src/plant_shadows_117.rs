//! Anno 117: the shadow of a plant is made with a coarser mesh than its picture.
//!
//! PROVEN (Anno117.exe): 0x14abb0b80 gives each .cfg and .prp a kind when it is made (0x142557d40): the first of the words
//! at 0x14556deb0 that its path has, and trees with one of eight more words are of a kind of their own. 0x142628ee0
//! enters an object of the kinds of plants twice, for its shadow with a level that is higher by the step of the level of
//! Shadow (settings +0x164, 0x14a1ebad0). All others have the step of 0x14746f5e0 +0x220: its constructor sets that to 0
//! (0x14af2f5d4).
//! PROVEN too: 0x142628f20 climbs from the drawn part to the first object whose slot +8 gives 0 or 9: that of the
//! innermost file, which FILE makes for itself (0x14232c7a0). So a tree in a building goes by its own path.
use crate::game::{Game, Which};
use crate::operands::{place, written};
use crate::program::Program;
use crate::quality;

/// `mov edx, step` of Shadow 0 and 1, of 2, and of 3 and 4, with what follows each.
const STEPS: [(u64, &str); 3] = [
    (0x1_4A1E_BC0C, "ba????????c781880100000000000089917c010000"),
    (0x1_4A1E_BB8E, "ba????????c7817c010000????????440fb6ca"),
    (0x1_4A1E_BB45, "ba????????c78188010000????????899164010000"),
];
/// Where the levels part: `test edx, edx; je`, `sub edx, 1; je` with a long and with a short way, each with what follows and
/// how many bytes the first two have. The way of level 0, that of 1 and that of 2; all above go on behind the last one.
const PARTS: [(u64, &str, usize); 3] = [
    (0x1_4A1E_BB12, "85d20f84????????c6819401000001", 8),
    (0x1_4A1E_BB21, "83ea010f84????????66c781680100000101", 9),
    (0x1_4A1E_BB33, "83ea0174??83fa01c7817c010000", 5),
];

/// Where each of PARTS leads to, and what is behind the last one.
fn ways(program: &Program) -> Option<[u64; 4]> {
    let mut found = [0; 4];
    for (number, (at, code, ends)) in PARTS.into_iter().enumerate() {
        let (at, own) = program.located(at, code)?;
        let way = match own[..ends] {
            [_, _, _, 0x74, way] => i64::from(way as i8),
            [.., a, b, c, d] => i64::from(i32::from_le_bytes([a, b, c, d])),
            _ => return None,
        };
        let next = at + ends as u64;
        found[number] = next.checked_add_signed(way)?;
        found[number + 1] = next;
    }
    Some(found)
}

/// The step of a *level*: the first of STEPS from its way on, where this build has them. None of the ways jumps back or
/// over one of them.
fn step_of(program: &Program, level: usize) -> Option<(u64, &'static str)> {
    let ways = ways(program)?;
    let from = ways[level.min(ways.len() - 1)];
    let mut found = None;
    for own in STEPS {
        let (at, _) = program.located(own.0, own.1)?;
        if at >= from && found.is_none_or(|(least, _)| at < least) {
            found = Some((at, own));
        }
    }
    found.map(|own| own.1)
}

pub struct PlantShadows {
    /// The words of the kinds and whether the kind is one of plants.
    words: Vec<(String, bool)>,
    /// The number of trees in *words*, the words of the special ones, and whether those are plants.
    trees: (usize, Vec<String>, bool),
    step: usize,
}

impl PlantShadows {
    /// None: Anno 1800, which has one level for all (0x141cab718).
    pub fn read(game: &Game) -> Option<Result<Self, String>> {
        if game.which != Which::Anno117 {
            return None;
        }
        let own = Program::open(&game.exe());
        Some(own.and_then(|own| {
            Self::of(&own).ok_or("NOT FOUND, the shadows of plants of Anno 117".into())
        }))
    }

    fn of(program: &Program) -> Option<Self> {
        let byte = |address: u64, code: &str, at: usize| {
            program.located(address, code).and_then(|own| own.1.get(at).copied())
        };
        let level = quality::level(Which::Anno117, "Shadow").unwrap_or(usize::MAX);
        let (at, code) = step_of(program, level)?;
        let [step] = written(program, at, code, [1])?;

        // cmp ecx, 1; lea eax, [rcx-2]; cmp eax, 3; cmp ecx, 8
        let (_, kinds) =
            program.located(0x1_4262_8F62, "83f9??74??8d41??83f8??76??83f9??74??488b05")?;
        let [one, from, more, last] = [2, 7, 10, 15].map(|at| kinds[at]);
        let from = from.wrapping_neg();
        let is_plant = |own: usize| {
            [one, last].map(usize::from).contains(&own)
                || (usize::from(from)..=usize::from(from) + usize::from(more)).contains(&own)
        };

        let first = "4c8d35????????896f3889eb660f1f44000083fb??74??89d8498b8cc6????????";
        let (at, code) = program.located(0x1_4ABB_0BBE, first)?;
        let base = place(at, &code, 7, 7)?;
        let skipped = usize::from(code[20]);
        let count = usize::from(byte(0x1_4ABB_0C1A, "ffc383fb??72??eb??895f38", 4)?);
        let texts = |code: &[u8], at: usize, count: usize, skipped: usize| -> Option<Vec<String>> {
            let table =
                base + u64::from(u32::from_le_bytes(code.get(at..at + 4)?.try_into().ok()?));
            let one = |at: usize| {
                if at == skipped {
                    return Some(String::new()); // looked for by nobody
                }
                let own = program.exactly(table + 8 * at as u64)?;
                program.wide_text(u64::from_le_bytes(own)).map(|own| own.to_lowercase())
            };
            (0..count).map(one).collect()
        };
        let words: Vec<(String, bool)> = texts(&code, 29, count, skipped)?
            .into_iter()
            .enumerate()
            .map(|(at, own)| (own, is_plant(at)))
            .collect();

        let (_, code) = program.located(0x1_4ABB_0C26, "837f38??75??4889eb4a8b8c33????????")?;
        let bytes = byte(0x1_4ABB_0C64, "4883c3084883fb??72??eb??c74738", 7)?;
        let special = byte(0x1_4ABB_0C70, "c74738????0000488d05", 3)?;
        let trees = (
            usize::from(code[3]),
            texts(&code, 13, usize::from(bytes) / 8, usize::MAX)?,
            is_plant(special.into()),
        );
        Some(Self { words, trees, step: u32::from_le_bytes(step) as usize })
    }

    /// How many levels coarser the shadow of what the file at *path* describes is.
    pub fn step(&self, path: &str) -> usize {
        let path = path.to_lowercase();
        let kind = self.words.iter().position(|own| !own.0.is_empty() && path.contains(&own.0));
        let is_plant = kind.is_some_and(|kind| {
            let (trees, words, special) = &self.trees;
            let is_special = kind == *trees && words.iter().any(|own| path.contains(own));
            if is_special { *special } else { self.words[kind].1 }
        });
        if is_plant { self.step } else { 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the games"]
    fn plants_have_a_step_and_buildings_none() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = PlantShadows::read(&game);
            assert_eq!(own.is_some(), game.which == Which::Anno117);
            let Some(own) = own.map(Result::unwrap) else { continue };
            let words: Vec<_> = own.words.iter().map(|own| (&own.0[..], own.1)).collect();
            assert_eq!(
                words[..4],
                [("default", false), ("marshveg", true), ("grass", true), ("bushes", true)]
            );
            assert_eq!((words[4], words[8], words.len()), (("trees", true), ("plants", true), 15));
            assert_eq!((own.trees.0, own.trees.1.len(), own.trees.2), (4, 8, true));
            let steps = [0, 1, 2, 3, 4].map(|level| {
                quality::takes(game.which, vec![("Shadow".into(), level)]);
                PlantShadows::read(&game).unwrap().unwrap().step("data/x/Trees/oak_01.cfg")
            });
            quality::takes(game.which, Vec::new());
            assert_eq!(steps, [2, 2, 1, 1, 1]);
            assert_eq!(own.step("data/graphics/buildings/house.cfg"), 0);
        }
    }
}
