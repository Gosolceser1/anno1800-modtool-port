//! Anno 117: how many of the largest sizes of a picture stay out at the lower levels of Texture.
//!
//! PROVEN (Anno117.exe): 0x1422aa857 turns the level into the number that is wanted (+0x1e8: 0 at
//! the best, 2 at the lowest). 0x142608070 takes the smaller of that and of the last size that may
//! be the first one, which stands for each file in imageinfos.dat (0x142285a30) or follows from its
//! measures (0x142285290, 0x142285da0). Pictures of materials come with kind 4 and no least number
//! of their own (0x1426045e0); of those, 0x142608139 keeps the ones with "_lod4_" in their name
//! whole. The seven pictures of an effect (0x142632400) are kind 0x11, for which only the number
//! and the last size count; no shipped one of them has that name part.
//!
//! Left out: the size less that flag 0x40000000 of a record asks for (no shipped record has it),
//! and the limit for stacks of pictures, which materials do not have.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::game::{Game, Which};
use crate::operands::{place, written};
use crate::program::Program;
use crate::quality;

/// `mov dword ptr [rbx+1E8h], number` of the levels 0 and 1, with what follows. From 2 on nothing
/// stays out.
const WANTED: [(u64, &str); 2] = [
    (0x1_422A_A889, "c783e8010000????????be????????488bcf"),
    (0x1_422A_A878, "c783e8010000????????be????????eb0f"),
];
/// `lea r8, [name part]`, after its length and before the search for it.
const KEPT: (u64, &str) = (0x1_4260_8155, "41b906000000488bd34c8d05????????498bce");
const SIZES: &str = "data/base/config/engine/imageinfos.dat";
const RECORD: usize = 32;
/// In a record: the last size that may be the first one.
const LAST: usize = 17;

/// What the head of a .dds says, after the format's own description.
const HEAD: usize = 128;
const FURTHER_HEAD: usize = 20;
const DOWN: usize = 12;
const ACROSS: usize = 16;
const BYTES: usize = 20;
const SIZES_THERE: usize = 28;
const NAME: usize = 84;

/// An exe and a level.
type ReadFor = (PathBuf, usize);

/// What was read last, for which exe and level: the table is large and each effect asks for it.
static KNOWN: Mutex<Option<(ReadFor, Arc<FewerSizes>)>> = Mutex::new(None);

pub struct FewerSizes {
    wanted: usize,
    kept: String,
    last: HashMap<u64, u8>,
}

fn hash(name: &str) -> u64 {
    let mix = |own: u64, byte: u8| (own ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
    name.bytes().fold(0xcbf2_9ce4_8422_2325, mix)
}

fn number(file: &[u8], at: usize) -> Option<usize> {
    let own = file.get(at..at + 4)?.try_into().ok()?;
    usize::try_from(u32::from_le_bytes(own)).ok()
}

/// How often the measures can be halved and still are whole blocks.
fn halves(across: usize, down: usize, sizes: usize) -> usize {
    let fits = |half: &usize| (across >> half) % 4 == 0 && (down >> half) % 4 == 0;
    (1..sizes).take_while(fits).last().unwrap_or(0)
}

impl FewerSizes {
    /// None: every picture stays whole at the level that was chosen.
    pub fn read(game: &Game) -> Result<Option<Arc<Self>>, String> {
        let level = quality::level(game.which, "Texture").filter(|_| game.which == Which::Anno117);
        let Some(level) = level.filter(|level| *level < WANTED.len()) else { return Ok(None) };
        let own = (game.exe(), level);
        let mut known = KNOWN.lock().unwrap_or_else(|own| own.into_inner());
        if let Some((_, found)) = known.as_ref().filter(|known| known.0 == own) {
            return Ok(Some(found.clone()));
        }
        let found = Arc::new(Self::at(game, level)?);
        *known = Some((own, found.clone()));
        Ok(Some(found))
    }

    fn at(game: &Game, level: usize) -> Result<Self, String> {
        let (at, code) = WANTED[level];
        let program = Program::open(&game.exe())?;
        let lacks = |what: &str| format!("{what} of the level of Texture of Anno 117");
        let [wanted] = written(&program, at, code, [6]).ok_or_else(|| lacks("the number"))?;
        let kept = || {
            let (start, code) = program.located(KEPT.0, KEPT.1)?;
            program.wide_text(place(start, &code, 16, 16)?)
        };
        let kept = kept().filter(|own| !own.is_empty()).ok_or_else(|| lacks("the name part"))?;
        let table = game.bytes(SIZES)?;
        let one = |own: &[u8; RECORD]| {
            Some((u64::from_le_bytes(own.get(..8)?.try_into().ok()?), own[LAST]))
        };
        let last = table.as_chunks::<RECORD>().0.iter().filter_map(one).collect();
        Ok(Self { wanted: u32::from_le_bytes(wanted) as usize, kept, last })
    }

    /// How many sizes of the picture *name* stay out.
    fn out(&self, name: &str, across: usize, down: usize, sizes: usize) -> usize {
        if name.contains(&self.kept) {
            return 0;
        }
        let own = || if name.ends_with("_0.dds") { halves(across, down, sizes) } else { 0 };
        let last = self.last.get(&hash(name)).map_or_else(own, |own| usize::from(*own));
        self.wanted.min(last).min(sizes.saturating_sub(1))
    }

    /// The *file* of the picture *name*, in lower case, without the sizes that stay out. What is in
    /// no block format, or not as long as its sizes say, stays whole.
    pub fn cut(&self, name: &str, file: Vec<u8>) -> Vec<u8> {
        self.shorter(name, &file).unwrap_or(file)
    }

    fn shorter(&self, name: &str, file: &[u8]) -> Option<Vec<u8>> {
        if !file.starts_with(b"DDS ") {
            return None;
        }
        let [down, across, sizes] =
            [number(file, DOWN)?, number(file, ACROSS)?, number(file, SIZES_THERE)?];
        let out = self.out(name, across, down, sizes);
        if out == 0 {
            return None;
        }
        let head = match file.get(NAME..NAME + 4)? {
            b"DX10" if (70..=84).contains(&number(file, HEAD)?) => HEAD + FURTHER_HEAD,
            b"DX10" if (94..=99).contains(&number(file, HEAD)?) => HEAD + FURTHER_HEAD,
            b"DX10" | [0, 0, 0, 0] => return None,
            _ => HEAD,
        };
        let blocks = |size: usize| {
            let side = |own: usize| (own >> size).max(1).div_ceil(4);
            side(across) * side(down)
        };
        let all: usize = (0..sizes).map(blocks).sum();
        let bytes = file.len() - head;
        let block = bytes / all;
        if !matches!(block, 8 | 16) || block * all != bytes {
            return None;
        }
        let start = head + block * (0..out).map(blocks).sum::<usize>();
        let mut own = [&file[..head], &file[start..]].concat();
        for (at, value) in [
            (DOWN, down >> out),
            (ACROSS, across >> out),
            (BYTES, block * blocks(out)),
            (SIZES_THERE, sizes - out),
        ] {
            own[at..at + 4].copy_from_slice(&u32::try_from(value).ok()?.to_le_bytes());
        }
        Some(own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(wanted: usize) -> FewerSizes {
        FewerSizes { wanted, kept: "_lod4_".into(), last: [(hash("b_0.dds"), 1)].into() }
    }

    fn picture() -> Vec<u8> {
        let mut own = vec![0; HEAD];
        own[..4].copy_from_slice(b"DDS ");
        own[NAME..NAME + 4].copy_from_slice(b"DXT1");
        for (at, value) in [(DOWN, 16_u32), (ACROSS, 32), (SIZES_THERE, 6)] {
            own[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        // 8 x 4, 4 x 2, 2 x 1, 1, 1 and 1 blocks, each size with bytes of its own.
        for (size, blocks) in [32, 8, 2, 1, 1, 1].into_iter().enumerate() {
            own.extend(std::iter::repeat_n(size as u8, blocks * 8));
        }
        own
    }

    #[test]
    fn the_largest_sizes_go_as_far_as_the_blocks_stay_whole() {
        let sizes = |wanted, name| {
            let own = rule(wanted).cut(name, picture());
            let all = [ACROSS, DOWN, BYTES, SIZES_THERE].map(|at| number(&own, at).unwrap());
            (all, own[HEAD], own.len() - HEAD)
        };
        assert_eq!(sizes(1, "a_0.dds"), ([16, 8, 64, 5], 1, 13 * 8));
        assert_eq!(sizes(2, "a_0.dds"), ([8, 4, 16, 4], 2, 5 * 8));
        assert_eq!(sizes(9, "a_0.dds").0[3], 4);
        assert_eq!(sizes(2, "b_0.dds").0[3], 5);
        for whole in ["a_lod4_0.dds", "a.dds"] {
            assert_eq!(rule(2).cut(whole, picture()), picture());
        }
    }

    #[test]
    fn what_is_too_short_stays_whole() {
        let mut own = picture();
        own.pop();
        assert_eq!(rule(1).cut("a_0.dds", own.clone()), own);
    }

    /// The last size of the shipped table against the measures of the files themselves.
    #[test]
    #[ignore = "needs the games"]
    fn the_levels_of_the_games() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let read = |level| {
                quality::takes(game.which, vec![("Texture".into(), level)]);
                FewerSizes::read(&game).unwrap()
            };
            let all = [0, 1, 2].map(read);
            quality::takes(game.which, Vec::new());
            let wanted = all.each_ref().map(|own| own.as_ref().map(|own| own.wanted));
            if game.which == Which::Anno1800 {
                assert_eq!(wanted, [None; 3]);
                continue;
            }
            assert_eq!(wanted, [Some(2), Some(1), None]);
            let low = all[0].as_ref().unwrap();
            assert_eq!(low.kept, "_lod4_");
            let is_own = |name: &str| {
                name.starts_with("data/base/graphics/library/props/") && name.ends_with("_0.dds")
            };
            let (mut cut, mut whole, mut other) = (0, 0, 0);
            for (name, file) in game.all(is_own) {
                let file = file.unwrap();
                let [down, across, sizes] =
                    [DOWN, ACROSS, SIZES_THERE].map(|at| number(&file, at).unwrap());
                let own = low.last.get(&hash(&name)).map(|own| usize::from(*own));
                other += usize::from(own != Some(halves(across, down, sizes)));
                let out = low.out(&name, across, down, sizes);
                let is_cut = number(&low.cut(&name, file), SIZES_THERE) == Some(sizes - out);
                assert!(is_cut, "{name}: {out} of {sizes}");
                *(if out > 0 { &mut cut } else { &mut whole }) += 1;
            }
            println!(
                "{cut} cut, {whole} whole, {other} with another last size than their measures say"
            );
            assert!(cut > 0);
        }
    }
}
