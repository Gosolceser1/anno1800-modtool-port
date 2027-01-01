//! Anno 1800: a prop of a .cfg counts as farther away than the object it stands on, so that it gets
//! simpler earlier and is gone earlier.
//!
//! PROVEN (Anno1800.exe): 0x141cbcdb7 gives each prop of a PROPCONTAINER the squared distance of
//! its object. 0x141d82d40 multiplies that by `PropFadeDistanceMultiplier` (settings +0xbc,
//! 0x141d82e20) before 0x141e50380 finds the level. Not for one with bit 0x10 in the `Flags` of its
//! PROP entry (0x141cbc900, 0x141d82e0f) nor for trees and rocks, which are known by the words in
//! their path (0x141f06470, 0x141d82e15); a `Decal Detail` has a number of its own (0x141d82e37).
//! Beyond the last distance the prop is not drawn, but for one that says `AlwaysVisible`
//! (0x141f05464, 0x141d82e3f).
//!
//! Its size on the screen goes by the distance of the object as it is, and by the scale of the
//! container: the prop's own is not asked (0x141cbce30 to 0x141cbceca). One that says
//! `AlwaysVisible` is never too small (0x141cbf014, 0x141e5047b). So is one of the kind quay
//! (0x141d82e28), and all 472 of these that are shipped say `AlwaysVisible` as well.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use crate::cfg::Node;
use crate::game::{Game, Which};
use crate::operands::place;
use crate::parts::{Kind, Part};
use crate::program::Program;
use crate::quality::Reach;

/// cmp [rbx+18h], detail; je; test [rdi+78h], bit; jne; mov edx, [rbx+1Ch]; lea eax, [rdx-first];
/// cmp eax, more; jbe; mulss xmm6, [rcx+0BCh]
const CHOOSES: (u64, &str) = (
    0x1_41D8_2DFF,
    "837b18??f30f105f24f30f1077207428f64778??752a8b531c8d42??83f8??761ff30f59b1bc000000",
);
/// mulss xmm6, [of details]; movzx edx, [rbx+21h]
const DETAILS: (u64, &str) = (0x1_41D8_2E37, "f30f5935????????0fb65321");
/// mov [r15+18h], 9; mov r15d, esi; lea r14, [names of the types]
const TYPES: (u64, &str) = (0x1_41F0_52ED, "41c7471809000000448bfe4c8d35????????4c8b6c2468");
/// mov [rbp+1Ch], 6; xor edi, edi; lea r14, [words of the kinds]
const KINDS: (u64, &str) = (0x1_41F0_64AC, "c7451c0600000033ff4c8d35????????");
/// inc edi; add r14, 8; cmp edi, count
const COUNT: (u64, &str) = (0x1_41F0_652B, "ffc74983c60883ff??728a");

/// What a prop does by its distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Farther {
    /// The squared distance of its object is multiplied by it.
    pub by: f64,
    /// Beyond that squared distance, already multiplied, it is not drawn.
    pub ends: f64,
    /// So many times as large as it is drawn it counts, where it is asked whether it is too small.
    pub larger: f64,
}

pub struct PropDistance {
    usual: f64,
    details: (String, f64),
    bit: u32,
    /// The words of the kinds, and which of these are not multiplied.
    words: Vec<(String, bool)>,
    ends: f64,
    /// Of each .prp: its type and whether it is always seen.
    props: Mutex<HashMap<String, (String, bool)>>,
    files: Mutex<HashMap<String, Arc<Node>>>,
}

/// What *all* have for that *name*, read once.
fn known<T: Clone>(all: &Mutex<HashMap<String, T>>, name: &str, read: impl FnOnce() -> T) -> T {
    let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
    all.entry(name.into()).or_insert_with(read).clone()
}

impl PropDistance {
    /// None: Anno 117.
    pub fn read(game: &Game) -> Option<Result<Self, String>> {
        if game.which != Which::Anno1800 {
            return None;
        }
        let reach = Reach::of(game);
        let own =
            reach.as_ref().and_then(|own| own.now(game.which)).map(|own| (own.fade, own.details));
        let read = |program: &Program| Self::of_program(program, own?);
        let told = || {
            "NOT FOUND, how far away the props of Anno 1800 count: they go with their object".into()
        };
        Some(Program::open(&game.exe()).and_then(|own| read(&own).ok_or_else(told)))
    }

    fn of_program(program: &Program, (usual, limits): (f64, [f64; 5])) -> Option<Self> {
        let (_, code) = program.located(CHOOSES.0, CHOOSES.1)?;
        let [detail, bit, first, more] = [3, 19, 27, 30].map(|at| code[at]);
        let first = usize::from(first.wrapping_neg());
        let is_free = |kind: usize| (first..=first + usize::from(more)).contains(&kind);

        let (at, code) = program.located(DETAILS.0, DETAILS.1)?;
        let of_details = f32::from_le_bytes(program.exactly(place(at, &code, 8, 8)?)?);
        let entry = |table: u64, number: usize| {
            program.exactly(table + 8 * number as u64).map(u64::from_le_bytes)
        };
        let (at, code) = program.located(TYPES.0, TYPES.1)?;
        let name = program.text(entry(place(at, &code, 18, 18)?, detail.into())?)?;
        let (at, code) = program.located(KINDS.0, KINDS.1)?;
        let table = place(at, &code, 16, 16)?;
        let (_, code) = program.located(COUNT.0, COUNT.1)?;
        let word = |kind: usize| {
            Some((program.wide_text(entry(table, kind)?)?.to_lowercase(), is_free(kind)))
        };
        Some(Self {
            usual,
            details: (name.to_lowercase(), of_details.into()),
            bit: bit.into(),
            words: (0..code[8].into()).map(word).collect::<Option<_>>()?,
            ends: limits[4] * limits[4],
            props: Mutex::default(),
            files: Mutex::default(),
        })
    }

    /// None: the *part* is no prop.
    pub fn of(&self, game: &Game, part: &Part) -> Option<Farther> {
        if part.kind != Kind::Prop || part.prop.is_empty() {
            return None;
        }
        let read = || {
            let root =
                Node::read(&String::from_utf8_lossy(&game.bytes(&part.prop).unwrap_or_default()));
            let own = if root.name == "prop" { Some(&root) } else { root.find("prop") };
            own.map_or_else(Default::default, |own| {
                (
                    own.value("type").to_lowercase(),
                    own.number("alwaysvisible").is_some_and(|own| own != 0.0),
                )
            })
        };
        let (kind, stays) = known(&self.props, &part.prop, read);
        let (flags, scale) = self.entry(game, part);
        let by = self.by(&kind, &part.prop, flags);
        let (ends, larger) =
            if stays { (f64::INFINITY, f64::INFINITY) } else { (self.ends, 1.0 / scale) };
        Some(Farther { by, ends, larger })
    }

    fn by(&self, kind: &str, path: &str, flags: u32) -> f64 {
        let path = path.to_lowercase();
        let word = || self.words.iter().find(|own| path.contains(&own.0));
        match kind == self.details.0 {
            true => self.details.1,
            false if flags & self.bit != 0 || word().is_some_and(|own| own.1) => 1.0,
            false => self.usual,
        }
    }

    /// The `Flags` and the scale of its PROP entry; one that a FILE names has none.
    fn entry(&self, game: &Game, part: &Part) -> (u32, f64) {
        let Some(container) = part.container else { return (0, 1.0) };
        let read = || {
            Arc::new(Node::read(&String::from_utf8_lossy(
                &game.bytes(&part.cfg).unwrap_or_default(),
            )))
        };
        let root = known(&self.files, &part.cfg, read);
        let container = root.entries("propcontainers", "PROPCONTAINER").nth(container);
        let own = container.and_then(|own| own.entries("props", "PROP").nth(part.entry));
        own.map_or((0, 1.0), |own| (own.bits("flags"), scale(own)))
    }
}

/// The largest scale that an entry has; 1: it has none, or nothing would be left of it.
fn scale(entry: &Node) -> f64 {
    let own = entry.place(0).0.scale.into_iter().fold(0.0, f64::max);
    if own > 0.0 { own } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::{Wish, parts};
    use crate::sequence::Play;

    #[test]
    fn the_scale_of_an_entry_is_its_largest() {
        let own = |text: &str| scale(&Node::read(text).children[0]);
        assert_eq!(own("<Config><Scale.x>0.5</Scale.x><Scale.y>2</Scale.y></Config>"), 2.0);
        assert_eq!(
            own("<Config><Scale.x>0</Scale.x><Scale.y>0</Scale.y><Scale.z>0</Scale.z></Config>"),
            1.0
        );
        assert_eq!(own("<Config/>"), 1.0);
    }

    #[test]
    #[ignore = "needs the games"]
    fn trees_keep_their_distance_and_barrels_do_not() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = PropDistance::read(&game);
            assert_eq!(own.is_some(), game.which == Which::Anno1800);
            let Some(own) = own.map(Result::unwrap) else { continue };
            let words: Vec<_> = own.words.iter().map(|own| (&own.0[..], own.1)).collect();
            let known = [
                ("grass", false),
                ("bushes", false),
                ("trees", true),
                ("rocks", true),
                ("quay", false),
            ];
            assert_eq!((&words[..5], words[5].0, words.len()), (&known[..], "water", 6));
            assert_eq!((own.details.clone(), own.bit), (("decal detail".into(), 240.0), 16));
            let usual = own.usual;
            assert!(usual >= 20.0, "{usual}"); // 20 to 120 by the level of ViewDistance
            assert_eq!(own.by("simplepbr", "data/graphics/props/barrel.prp", 1), usual);
            assert_eq!(own.by("simplepbr", "data/graphics/props/barrel.prp", 17), 1.0);
            assert_eq!(own.by("plant", "data/graphics/props/Trees/oak.prp", 0), 1.0);
            assert_eq!(own.by("decal detail", "data/graphics/props/trees/leaves.prp", 16), 240.0);
        }
    }

    /// In a container that is as large as it is drawn, nothing is left of a prop's own scale.
    #[test]
    #[ignore = "needs the games"]
    fn a_prop_counts_without_its_own_scale() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let Some(own) = PropDistance::read(&game).map(Result::unwrap) else { continue };
            let wish = Wish { play: Play::default(), variant: 0, ground: 0.0, random: &|| 1 };
            let all =
                parts("data/graphics/buildings/production/heavy_02/heavy_02.cfg", &wish, &game);
            let props = all.all.iter().filter(|own| own.container.is_some() && own.hung.is_empty());
            let props = props.filter_map(|part| Some((part, own.of(&game, part)?)));
            let (stay, all): (Vec<_>, Vec<_>) = props.partition(|own| own.1.larger.is_infinite());
            let largest = |own: &Part| own.place.scale.into_iter().fold(0.0, f64::max);
            let scaled = all.iter().filter(|own| (largest(own.0) - 1.0).abs() > 0.01).count();
            println!("{} props, {scaled} with a scale, {} stay", all.len(), stay.len());
            assert!(scaled > 0);
            for (part, own) in all {
                let left = largest(part) * own.larger;
                assert!((left - 1.0).abs() < 1e-9, "{left}: {} {}", part.prop, part.entry);
            }
        }
    }
}
